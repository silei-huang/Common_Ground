use super::*;
use crate::{
    battle::{Command, LoadoutCard},
    geometry::Point,
};
fn config() -> NetworkConfig {
    NetworkConfig {
        per_player_queue: 8,
        total_queue: 16,
        snapshot_window: 8,
        ack_timeout_ms: 15000,
    }
}
fn loadout() -> PlayerLoadout {
    PlayerLoadout {
        cards: [
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ]
        .into_iter()
        .map(|kind| LoadoutCard {
            kind: kind.into(),
            level: 18,
        })
        .collect(),
        companions: vec![],
        echo: None,
    }
}
#[tokio::test]
async fn duo_rescue_survives_rescuer_disconnect_and_rotates_resume() {
    let manager = BattleManager::new(1, config()).unwrap();
    let mut cfg = BattleConfig::default();
    cfg.battle_seed = Some(7);
    cfg.player_max_health = 100.;
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    cfg.duo.rescue_seconds = 2.;
    let (_, instance) = manager
        .create_duo(cfg, std::array::from_fn(|_| loadout()))
        .unwrap();
    let tickets = instance.issue_duo_tickets(Duration::from_secs(20)).unwrap();
    for (slot, ticket) in tickets.iter().enumerate() {
        instance
            .redeem_ticket(slot, ticket.as_ref().unwrap())
            .unwrap();
    }
    let snapshot = instance.subscribe().borrow().clone();
    let mut selection = None;
    for caster in [1, 3] {
        let view = serde_json::to_value(snapshot.for_player(caster)).unwrap();
        if let Some(card) = view["private"]["hand"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["kind"] == "disarming" || c["kind"] == "exploding_sand")
        {
            selection = Some((
                caster,
                card["id"].as_u64().unwrap(),
                card["kind"].as_str().unwrap().to_owned(),
            ));
            break;
        }
    }
    let (caster, card_id, kind) = selection.expect("fixture must expose a damaging card");
    let target = if caster == 1 { 2 } else { 4 };
    let rescuer = if target == 2 { 4 } else { 2 };
    let y = if target == 2 { 50. } else { 120. };
    instance
        .enqueue(
            caster - 1,
            Input::Cast {
                player: caster,
                card_id,
                target: Point { x: 210., y },
            },
        )
        .unwrap();
    let mut down = false;
    for _ in 0..250 {
        let view = serde_json::to_value(instance.subscribe().borrow().for_player(rescuer)).unwrap();
        if view["players"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == target && p["downed"] == true)
        {
            down = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(down, "{kind} did not knock down target");
    let target_token = instance.issue_resume(target - 1).unwrap();
    instance.disconnect(target - 1);
    let token = instance.issue_resume(rescuer - 1).unwrap();
    instance
        .enqueue(
            rescuer - 1,
            Input::Rescue {
                player: rescuer,
                target_player: target,
            },
        )
        .unwrap();
    tokio::time::sleep(Duration::from_millis(250)).await;
    instance.disconnect(rescuer - 1);
    let rotated = instance.redeem_resume(rescuer - 1, &token).unwrap();
    assert_ne!(token, rotated);
    let mut revived = false;
    for _ in 0..180 {
        let view = serde_json::to_value(instance.subscribe().borrow().for_player(rescuer)).unwrap();
        if view["players"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == target && p["downed"] == false && p["knockdowns"] == 1)
        {
            revived = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(revived, "rescue did not resume after disconnect");
    assert!(instance.redeem_resume(target - 1, &target_token).is_ok());
    let restored = serde_json::to_value(instance.subscribe().borrow().for_player(target)).unwrap();
    assert!(restored["private"].is_object());
    assert!(restored["players"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == target && p["downed"] == false));
    instance.disconnect(rescuer - 1);
    assert!(instance.redeem_resume(rescuer - 1, &token).is_err());
    assert!(instance.redeem_resume(rescuer - 1, &rotated).is_ok());
}
#[tokio::test]
async fn two_battles_wait_run_isolate_and_recover_capacity() {
    let manager = BattleManager::new(2, config()).unwrap();
    let (id, a) = manager
        .create(BattleConfig::default(), [loadout(), loadout()])
        .unwrap();
    let (_, b) = manager
        .create(BattleConfig::default(), [loadout(), loadout()])
        .unwrap();
    assert!(matches!(
        manager.create(BattleConfig::default(), [loadout(), loadout()]),
        Err("capacity_full")
    ));
    a.attach_authorized_slot(0).unwrap();
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(a.subscribe().borrow().tick, 0);
    assert_eq!(b.subscribe().borrow().tick, 0);
    a.attach_authorized_slot(1).unwrap();
    assert!(a.attach_authorized_slot(1).is_err());
    b.attach_authorized_slot(0).unwrap();
    b.attach_authorized_slot(1).unwrap();
    a.enqueue(
        0,
        Input::Move(Command {
            player: 1,
            target: Point { x: 70., y: 60. },
        }),
    )
    .unwrap();
    assert!(a
        .enqueue(
            1,
            Input::Move(Command {
                player: 1,
                target: Point { x: 70., y: 60. }
            })
        )
        .is_err());
    tokio::time::sleep(Duration::from_millis(120)).await;
    let av = serde_json::to_value(a.subscribe().borrow().for_player(1)).unwrap();
    let bv = serde_json::to_value(b.subscribe().borrow().for_player(1)).unwrap();
    let ticks = av["tick"].as_u64().unwrap();
    assert!((5..=15).contains(&ticks), "unexpected tick count {ticks}");
    assert!(bv["tick"].as_u64().unwrap() > 0);
    assert_ne!(av["players"][0]["target"], bv["players"][0]["target"]);
    assert!(manager.release(&id));
    assert_eq!(a.phase(), Phase::Released);
    assert_eq!(b.phase(), Phase::Running);
    assert!(manager
        .create(BattleConfig::default(), [loadout(), loadout()])
        .is_ok());
}
#[tokio::test]
async fn duo_tickets_queue_and_snapshots_are_isolated_per_slot() {
    let manager = BattleManager::new(2, config()).unwrap();
    let (_, duo) = manager
        .create_duo(BattleConfig::default(), std::array::from_fn(|_| loadout()))
        .unwrap();
    let (_, other) = manager
        .create(BattleConfig::default(), [loadout(), loadout()])
        .unwrap();
    assert!(duo.issue_tickets(Duration::from_secs(30)).is_err());
    let tickets = duo.issue_duo_tickets(Duration::from_secs(30)).unwrap();
    assert!(other
        .redeem_ticket(0, tickets[0].as_ref().unwrap())
        .is_err());
    other.attach_authorized_slot(0).unwrap();
    other.attach_authorized_slot(1).unwrap();
    assert!(duo.redeem_ticket(1, tickets[0].as_ref().unwrap()).is_err());
    for slot in 0..4 {
        duo.redeem_ticket(slot, tickets[slot].as_ref().unwrap())
            .unwrap();
        if slot < 3 {
            assert_eq!(duo.phase(), Phase::Waiting);
        }
    }
    assert_eq!(duo.phase(), Phase::Running);
    assert!(duo.redeem_ticket(0, tickets[0].as_ref().unwrap()).is_err());
    assert_eq!(duo.network.per_player_queue, 4);
    for _ in 0..4 {
        duo.enqueue(
            0,
            Input::Move(Command {
                player: 1,
                target: Point { x: 40., y: 50. },
            }),
        )
        .unwrap();
    }
    assert!(duo
        .enqueue(
            0,
            Input::Move(Command {
                player: 1,
                target: Point { x: 40., y: 50. }
            })
        )
        .is_err());
    assert!(duo
        .enqueue(
            2,
            Input::Move(Command {
                player: 3,
                target: Point { x: 40., y: 120. }
            })
        )
        .is_ok());
    assert!(duo
        .enqueue(
            2,
            Input::Move(Command {
                player: 1,
                target: Point { x: 40., y: 120. }
            })
        )
        .is_err());
    let snapshot = duo.subscribe().borrow().clone();
    for slot in 1..=4 {
        let private = snapshot.for_player(slot).private.unwrap();
        assert_eq!(private.hand.len(), 4);
    }
    let token = duo.issue_resume(0).unwrap();
    duo.disconnect(0);
    assert_eq!(duo.connection_status(), vec![false, true, true, true]);
    assert!(duo.redeem_resume(2, &token).is_err());
    let rotated = duo.redeem_resume(0, &token).unwrap();
    assert_eq!(duo.connection_status(), vec![true, true, true, true]);
    assert_ne!(rotated, token);
    assert!(duo.redeem_resume(0, &token).is_err());
    assert_eq!(other.phase(), Phase::Running);
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert!(other.subscribe().borrow().tick > 0);
    assert!(duo.subscribe().borrow().tick > 0);
}
#[tokio::test]
async fn waiting_timeout_releases_resources() {
    let manager = BattleManager::new(1, config()).unwrap();
    let (id, b) = manager
        .create(BattleConfig::default(), [loadout(), loadout()])
        .unwrap();
    assert_eq!(manager.expire_waiting(Duration::ZERO), 1);
    assert!(manager.get(&id).is_none());
    assert_eq!(b.phase(), Phase::Released);
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn simultaneous_creation_never_exceeds_capacity() {
    let manager = Arc::new(BattleManager::new(2, config()).unwrap());
    let mut tasks = Vec::new();
    for _ in 0..12 {
        let m = manager.clone();
        tasks.push(tokio::spawn(async move {
            m.create(BattleConfig::default(), [loadout(), loadout()])
                .is_ok()
        }));
    }
    let mut accepted = 0;
    for task in tasks {
        accepted += usize::from(task.await.unwrap());
    }
    assert_eq!(accepted, 2);
}
#[tokio::test]
async fn tickets_bind_battle_slot_and_single_use() {
    let manager = BattleManager::new(3, config()).unwrap();
    let (_, a) = manager
        .create(BattleConfig::default(), [loadout(), loadout()])
        .unwrap();
    let (_, b) = manager
        .create(BattleConfig::default(), [loadout(), loadout()])
        .unwrap();
    let tickets = a.issue_tickets(Duration::from_secs(10)).unwrap();
    let tokens = [tickets[0].as_ref().unwrap(), tickets[1].as_ref().unwrap()];
    b.issue_tickets(Duration::from_secs(10)).unwrap();
    assert!(b.redeem_ticket(0, tokens[0]).is_err());
    assert!(a.redeem_ticket(1, tokens[0]).is_err());
    a.redeem_ticket(0, tokens[0]).unwrap();
    assert!(a.redeem_ticket(0, tokens[0]).is_err());
    assert_eq!(a.phase(), Phase::Waiting);
    a.redeem_ticket(1, tokens[1]).unwrap();
    assert_eq!(a.phase(), Phase::Running);
    assert!(a.redeem_ticket(1, tokens[1]).is_err());
    let expiring = b.issue_tickets(Duration::from_nanos(1)).unwrap();
    // Existing tickets keep their original expiry; issuance cannot extend them.
    assert!(expiring[0].is_some());
    let (_, c) = manager
        .create(BattleConfig::default(), [loadout(), loadout()])
        .unwrap();
    let short = c.issue_tickets(Duration::from_nanos(1)).unwrap();
    tokio::time::sleep(Duration::from_millis(1)).await;
    assert!(c.redeem_ticket(0, short[0].as_ref().unwrap()).is_err());
}
#[tokio::test]
async fn completed_battles_are_retained_then_released() {
    let manager = BattleManager::new(1, config()).unwrap();
    let mut battle = BattleConfig::default();
    battle.player_max_health = 1.;
    battle.sudden_death_start = 0.;
    battle.sudden_death_first = 0.1;
    battle.sudden_death_interval = 1.;
    battle.sudden_death_initial_ratio = 1.;
    let (id, instance) = manager.create(battle, [loadout(), loadout()]).unwrap();
    instance.attach_authorized_slot(0).unwrap();
    instance.attach_authorized_slot(1).unwrap();
    for _ in 0..100 {
        if instance.phase() == Phase::Finished {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(instance.phase(), Phase::Finished);
    assert!(instance.subscribe().borrow().result().is_some());
    let final_tick = instance.subscribe().borrow().tick;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(instance.subscribe().borrow().tick, final_tick);
    assert_eq!(manager.expire_finished(Duration::from_secs(60)), 0);
    instance.leave(0);
    assert_eq!(manager.expire_finished(Duration::from_secs(60)), 0);
    instance.leave(1);
    assert_eq!(manager.expire_finished(Duration::from_secs(60)), 1);
    assert!(manager.get(&id).is_none());
}
#[tokio::test]
async fn resume_is_scoped_rotated_and_cannot_take_over_connected_slot() {
    let manager = BattleManager::new(1, config()).unwrap();
    let (_, instance) = manager
        .create(BattleConfig::default(), [loadout(), loadout()])
        .unwrap();
    let tickets = instance.issue_tickets(Duration::from_secs(60)).unwrap();
    instance
        .redeem_ticket(0, tickets[0].as_ref().unwrap())
        .unwrap();
    let token = instance.issue_resume(0).unwrap();
    assert!(instance.redeem_resume(0, &token).is_err());
    assert!(instance.redeem_resume(1, &token).is_err());
    instance.disconnect(0);
    let next = instance.redeem_resume(0, &token).unwrap();
    instance.disconnect(0);
    assert!(instance.redeem_resume(0, &token).is_err());
    let current = instance.redeem_resume(0, &next).unwrap();
    assert!(instance
        .redeem_ticket(0, tickets[0].as_ref().unwrap())
        .is_err());
    instance.disconnect(0);
    instance.status.lock().unwrap().resume[0]
        .as_mut()
        .unwrap()
        .disconnected = Some(Instant::now() - Duration::from_secs(31));
    assert!(instance.redeem_resume(0, &current).is_ok());
}

#[tokio::test]
async fn echo_state_survives_resume_and_is_reset_for_new_battle() {
    let manager = BattleManager::new(2, config()).unwrap();
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 0.01;
    cfg.player_max_health = 100_000.;
    let mut a = loadout();
    a.cards.clear();
    for i in 0..8 {
        let kind = format!("echo_resume_test_{i}");
        let mut def = crate::player::definition("test_instant", &cfg).unwrap();
        def.kind = kind.clone();
        def.base_cost = 4.;
        cfg.card_definitions.insert(kind.clone(), def);
        a.cards.push(LoadoutCard { kind, level: 1 });
    }
    a.echo = Some("expensive_spell_caster".into());
    let mut b = loadout();
    b.echo = Some("cheap_spell_caster".into());
    let (_, instance) = manager.create(cfg.clone(), [a.clone(), b.clone()]).unwrap();
    let tickets = instance.issue_tickets(Duration::from_secs(60)).unwrap();
    instance
        .redeem_ticket(0, tickets[0].as_ref().unwrap())
        .unwrap();
    let token = instance.issue_resume(0).unwrap();
    instance
        .redeem_ticket(1, tickets[1].as_ref().unwrap())
        .unwrap();
    let card = instance
        .subscribe()
        .borrow()
        .for_player(1)
        .private
        .unwrap()
        .hand
        .into_iter()
        .find(|c| c.kind.starts_with("echo_resume_test_"))
        .unwrap();
    instance
        .enqueue(
            0,
            Input::Cast {
                player: 1,
                card_id: card.id,
                target: Point { x: 100., y: 80. },
            },
        )
        .unwrap();
    for _ in 0..100 {
        if instance
            .subscribe()
            .borrow()
            .for_player(1)
            .private
            .unwrap()
            .echo_cast_count
            == 1
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        instance
            .subscribe()
            .borrow()
            .for_player(1)
            .private
            .unwrap()
            .echo_cast_count,
        1
    );
    instance.disconnect(0);
    let rotated_token = instance.redeem_resume(0, &token).unwrap();
    let current = instance.subscribe().borrow().for_player(1).private.unwrap();
    assert_eq!(current.echo.as_deref(), Some("expensive_spell_caster"));
    assert_eq!(current.echo_cast_count, 1);
    for expected in [2, 0] {
        let mut chosen = None;
        for _ in 0..300 {
            let current = instance.subscribe().borrow().for_player(1).private.unwrap();
            if !current.casting {
                chosen = current
                    .hand
                    .into_iter()
                    .find(|c| c.available && c.kind.starts_with("echo_resume_test_"));
                if chosen.is_some() {
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let card = chosen.expect("available spell");
        instance
            .enqueue(
                0,
                Input::Cast {
                    player: 1,
                    card_id: card.id,
                    target: Point { x: 100., y: 80. },
                },
            )
            .unwrap();
        for _ in 0..200 {
            if instance
                .subscribe()
                .borrow()
                .for_player(1)
                .private
                .unwrap()
                .echo_cast_count
                == expected
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            instance
                .subscribe()
                .borrow()
                .for_player(1)
                .private
                .unwrap()
                .echo_cast_count,
            expected
        );
    }
    let enhanced = instance
        .subscribe()
        .borrow()
        .for_player(1)
        .private
        .unwrap()
        .hand
        .into_iter()
        .find(|c| c.expensive_spell_caster_bonus)
        .expect("enhanced card");
    instance.disconnect(0);
    instance.redeem_resume(0, &rotated_token).unwrap();
    let restored = instance.subscribe().borrow().for_player(1).private.unwrap();
    assert!(restored
        .hand
        .iter()
        .any(|c| c.id == enhanced.id && c.expensive_spell_caster_bonus && c.cost == enhanced.cost));
    assert_eq!(
        instance
            .subscribe()
            .borrow()
            .for_player(2)
            .private
            .unwrap()
            .echo
            .as_deref(),
        Some("cheap_spell_caster")
    );
    let (_, second) = manager.create(cfg, [a, b]).unwrap();
    let fresh = second.subscribe().borrow().for_player(1).private.unwrap();
    assert_eq!(fresh.echo_cast_count, 0);
    assert!(fresh.hand.iter().all(|c| !c.expensive_spell_caster_bonus));
}
#[tokio::test]
async fn abandoned_running_session_is_released_after_all_disconnect_grace() {
    let manager = BattleManager::new(1, config()).unwrap();
    let (id, instance) = manager
        .create(BattleConfig::default(), [loadout(), loadout()])
        .unwrap();
    let tickets = instance.issue_tickets(Duration::from_secs(60)).unwrap();
    for slot in 0..2 {
        instance
            .redeem_ticket(slot, tickets[slot].as_ref().unwrap())
            .unwrap();
        instance.issue_resume(slot).unwrap();
    }
    instance.disconnect(0);
    assert_eq!(manager.expire_disconnected(Duration::from_secs(30)), 0);
    instance.status.lock().unwrap().resume[0]
        .as_mut()
        .unwrap()
        .disconnected = Some(Instant::now() - Duration::from_secs(31));
    assert_eq!(manager.expire_disconnected(Duration::from_secs(30)), 0);
    let before = instance.subscribe().borrow().tick;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(instance.subscribe().borrow().tick > before);
    instance.disconnect(1);
    assert_eq!(manager.expire_disconnected(Duration::from_secs(30)), 0);
    instance.status.lock().unwrap().all_disconnected_since =
        Some(Instant::now() - Duration::from_secs(31));
    assert_eq!(manager.expire_disconnected(Duration::from_secs(30)), 1);
    assert!(manager.get(&id).is_none());
    assert!(instance.subscribe().borrow().result().is_none());
}

#[tokio::test]
async fn duo_partial_disconnect_keeps_running_and_can_resume_after_grace() {
    let manager = BattleManager::new(1, config()).unwrap();
    let (id, instance) = manager
        .create_duo(BattleConfig::default(), std::array::from_fn(|_| loadout()))
        .unwrap();
    let tickets = instance.issue_duo_tickets(Duration::from_secs(60)).unwrap();
    let mut tokens = Vec::new();
    for (slot, ticket) in tickets.iter().enumerate() {
        instance
            .redeem_ticket(slot, ticket.as_ref().unwrap())
            .unwrap();
        tokens.push(instance.issue_resume(slot).unwrap());
    }
    for slot in 0..3 {
        instance.disconnect(slot);
        instance.status.lock().unwrap().resume[slot]
            .as_mut()
            .unwrap()
            .disconnected = Some(Instant::now() - Duration::from_secs(31));
    }
    let before = instance.subscribe().borrow().tick;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(instance.subscribe().borrow().tick > before);
    assert_eq!(manager.expire_disconnected(Duration::from_secs(30)), 0);
    assert!(manager.get(&id).is_some());
    assert!(instance.redeem_resume(1, &tokens[0]).is_err());
    let rotated = instance.redeem_resume(0, &tokens[0]).unwrap();
    instance.disconnect(0);
    assert!(instance.redeem_resume(0, &tokens[0]).is_err());
    assert!(instance.redeem_resume(0, &rotated).is_ok());
}
