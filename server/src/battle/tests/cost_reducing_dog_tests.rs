use super::*;

#[test]
fn dog_in_fifth_slot_gets_discount_from_the_rotating_spell() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut battle = Battle::new(cfg);
    let player = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "disarming".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 3.;
    player.data.deck[4].kind = "cost_reducing_dog".into();
    player.data.deck[4].level = 18;
    player.data.deck[4].cost = 14.;
    let id = player.data.deck[0].id;
    let dog_id = player.data.deck[4].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 130., y: 80. },
        }],
        1. / 60.,
    );
    let player = battle.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    let dog = player
        .data
        .deck
        .iter()
        .take(4)
        .find(|c| c.id == dog_id)
        .expect("dog rotated into hand");
    assert_eq!(
        player.data.resolve_card(dog, &battle.config).unwrap().cost,
        13.
    );
}

#[test]
fn dog_commits_three_hits_to_same_target_at_base_attack_rate() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 95.)] {
        battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let player = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "cost_reducing_dog".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 14.;
    let id = player.data.deck[0].id;
    let hp = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    let mut hp_last = hp;
    let mut hits = Vec::new();
    for tick in 0..90 {
        battle.advance(vec![], 1. / 60.);
        let now = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
        if now < hp_last {
            hits.push((tick, hp_last - now));
            hp_last = now;
        }
    }
    assert_eq!(hits.len(), 3, "hits {hits:?}");
    assert!(hits.iter().all(|(_, damage)| *damage == 75.));
    assert_eq!(hits[1].0 - hits[0].0, 24);
    assert_eq!(hits[2].0 - hits[1].0, 24);
}

#[test]
fn dog_boosted_attack_rate_shortens_both_sequence_and_complete_cycle() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 95.)] {
        battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let player = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "cost_reducing_dog".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 14.;
    let id = player.data.deck[0].id;
    let hp = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    let dog = loop {
        battle.advance(vec![], 1. / 60.);
        if let Some(id) = battle.active.iter().find_map(|(&id, s)| {
            s.effect_context()
                .is_some_and(|ctx| ctx.effect_id == "cost_reducing_dog")
                .then_some(id)
        }) {
            break id;
        }
    };
    battle
        .active
        .get_mut(&dog)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(
            StateId(9999),
            0,
            crate::attributes::Modifier::AttackSpeed(1.4),
            false,
        );
    let mut hp_last = hp;
    let mut hits = Vec::new();
    for tick in 0..320 {
        battle.advance(vec![], 1. / 60.);
        let now = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
        if now < hp_last {
            hits.push(tick);
            hp_last = now;
        }
    }
    assert!(hits.len() >= 6, "hits {hits:?}");
    assert!((17..=18).contains(&(hits[1] - hits[0])), "hits {hits:?}");
    assert!((17..=18).contains(&(hits[2] - hits[1])), "hits {hits:?}");
    assert!(hits.len() >= 9, "hits {hits:?}");
    // The first transition inherits the existing attack timer startup quantization.
    assert_eq!(hits[3] - hits[0], 125, "hits {hits:?}");
    assert_eq!(hits[6] - hits[3], 126, "hits {hits:?}");
}

#[test]
fn dog_discount_ignores_summons_and_rejected_spells() {
    for rejected in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 0.;
        cfg.mana_initial = if rejected { 0. } else { 30. };
        cfg.mana_max = 30.;
        let mut battle = Battle::new(cfg);
        let player = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        player.data.deck[0].kind = if rejected {
            "disarming"
        } else {
            "cost_reducing_snail"
        }
        .into();
        player.data.deck[0].level = 18;
        player.data.deck[0].cost = if rejected { 3. } else { 0. };
        player.data.deck[1].kind = "cost_reducing_dog".into();
        player.data.deck[1].level = 18;
        player.data.deck[1].cost = 14.;
        let id = player.data.deck[0].id;
        let dog = player.data.deck[1].id;
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 70., y: 80. },
            }],
            1. / 60.,
        );
        let accepted = battle.events.iter().any(|e| matches!(
            &e.event, crate::cards::CardEvent::PlayerCardAccepted(ctx, _) if ctx.instance_id == Some(id)
        ));
        assert_eq!(accepted, !rejected);
        let player = battle.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        let card = player.data.deck.iter().find(|c| c.id == dog).unwrap();
        assert_eq!(
            player.data.resolve_card(card, &battle.config).unwrap().cost,
            14.,
            "rejected={rejected}"
        );
    }
}

#[test]
fn dog_does_not_retarget_after_first_hit_kills_target() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 95.)] {
        battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 75.;
    let player = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "cost_reducing_dog".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 14.;
    let id = player.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    let mut damage_ticks = std::collections::BTreeSet::new();
    for _ in 0..100 {
        battle.advance(vec![], 1. / 60.);
        for event in &battle.events {
            if matches!(&event.event,crate::cards::CardEvent::DamageResolved{target,after,before,..} if *target==StateId(2) && after<before)
            {
                damage_ticks.insert(event.tick);
            }
        }
    }
    assert_eq!(damage_ticks.len(), 1, "damage ticks {damage_ticks:?}");
}
