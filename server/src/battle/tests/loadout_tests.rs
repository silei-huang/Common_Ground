use super::*;
fn setup(kinds: &[&str], level: u32, companion: &str) -> PlayerLoadout {
    PlayerLoadout {
        cards: kinds
            .iter()
            .map(|k| LoadoutCard {
                kind: (*k).into(),
                level,
            })
            .collect(),
        companions: vec![LoadoutCard {
            kind: companion.into(),
            level,
        }],
        echo: None,
    }
}
#[test]
fn distinct_loadouts_and_levels_reach_private_snapshots() {
    let config = BattleConfig::default();
    let a = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let b = setup(
        &[
            "area_heal",
            "explosive_firework",
            "hiding_fog",
            "healing_drip",
            "small_shield",
            "randomized_book",
            "card_stealer",
            "big_shield",
        ],
        17,
        "resource_painter",
    );
    let battle = Battle::with_loadouts(config, [a, b]).unwrap();
    let snapshot = battle.snapshot();
    let a = snapshot.for_player(1).private.unwrap();
    let b = snapshot.for_player(2).private.unwrap();
    assert_eq!(a.hand.len(), 4);
    assert_eq!(b.hand.len(), 4);
    assert!(a.hand.iter().all(|c| c.level == 18));
    assert!(b.hand.iter().all(|c| c.level == 17));
    let ca = a.companion.unwrap();
    let cb = b.companion.unwrap();
    assert_eq!((ca.kind.as_str(), ca.level), ("resource_painter", 18));
    assert_eq!((cb.kind.as_str(), cb.level), ("resource_painter", 17));
}
#[test]
fn rejects_short_duplicate_invalid_level_and_unimplemented_echo() {
    let config = BattleConfig::default();
    let valid = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut bad = valid.clone();
    bad.cards.pop();
    assert_eq!(bad.validate(&config), Err("deck_requires_eight_cards"));
    bad = valid.clone();
    bad.cards[1] = bad.cards[0].clone();
    assert_eq!(bad.validate(&config), Err("duplicate_card"));
    bad = valid.clone();
    bad.cards[0].level = 1;
    assert_eq!(bad.validate(&config), Err("unsupported_level"));
    bad = valid.clone();
    bad.echo = Some("unknown".into());
    assert_eq!(bad.validate(&config), Err("unsupported_echo"));
}
#[test]
fn selected_echo_is_private_and_legacy_loadout_defaults_to_none() {
    let config = BattleConfig::default();
    let mut a = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = a.clone();
    a.echo = Some("expensive_spell_caster".into());
    b.echo = Some("cheap_spell_caster".into());
    let snapshot = Battle::with_loadouts(config, [a, b]).unwrap().snapshot();
    assert_eq!(
        snapshot.for_player(1).private.unwrap().echo.as_deref(),
        Some("expensive_spell_caster")
    );
    assert_eq!(
        snapshot.for_player(2).private.unwrap().echo.as_deref(),
        Some("cheap_spell_caster")
    );
    let old: PlayerLoadout = serde_json::from_str(r#"{"cards":[],"companions":[]}"#).unwrap();
    assert!(old.echo.is_none());
}
#[test]
fn duo_initializes_four_independent_players_with_candidate_geometry() {
    let config = BattleConfig::default();
    let mut loadouts: [PlayerLoadout; 4] = std::array::from_fn(|_| {
        setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "resource_painter",
        )
    });
    loadouts[0].echo = Some("expensive_spell_caster".into());
    loadouts[2].echo = Some("cheap_spell_caster".into());
    let battle = Battle::with_duo_loadouts(config.clone(), loadouts).unwrap();
    assert_eq!(battle.mode, BattleMode::Duo);
    assert_eq!((battle.config.width, battle.config.height), (250., 180.));
    assert_eq!(battle.config.late_1v1_seconds, 120.);
    assert_eq!(battle.config.sudden_death_first, 240.);
    for (i, team) in [Team::A, Team::B, Team::A, Team::B].into_iter().enumerate() {
        let p = battle.active[&StateId((i + 1) as u64)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert_eq!(p.player_id, i + 1);
        assert_eq!(p.unit.team, team);
        assert_eq!(p.unit.dynamic.position, config.duo.spawn[i]);
        assert_eq!(p.unit.base.max_health, 4029.);
        assert_eq!(p.unit.dynamic.health, 4029.);
        assert_eq!(p.unit.base.move_speed, 35.);
        assert_eq!(p.data.deck.len(), 8);
    }
    assert_eq!(
        battle
            .snapshot()
            .for_player(1)
            .private
            .unwrap()
            .echo
            .as_deref(),
        Some("expensive_spell_caster")
    );
    assert_eq!(
        battle
            .snapshot()
            .for_player(3)
            .private
            .unwrap()
            .echo
            .as_deref(),
        Some("cheap_spell_caster")
    );
    assert!(battle
        .snapshot()
        .for_player(2)
        .private
        .unwrap()
        .echo
        .is_none());
    let mut bad = config;
    bad.duo.spawn[0].x = 200.;
    assert!(Battle::with_duo_loadouts(
        bad,
        std::array::from_fn(|_| setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell"
            ],
            18,
            "resource_painter"
        ))
    )
    .is_err());
}
#[test]
fn duo_attackers_progress_independently_and_commit_same_tick() {
    let cfg = BattleConfig::default();
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, x, y) in [
        (1, 100., 50.),
        (2, 140., 50.),
        (3, 100., 120.),
        (4, 140., 120.),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y };
        if id % 2 == 1 {
            u.modifiers
                .register(StateId(999), 0, Modifier::AttackSpeed(1.4), false);
        }
    }
    b.advance(vec![], 0.18);
    let sources = |b: &Battle| {
        b.pending
            .values()
            .filter_map(|s| {
                s.as_any()
                    .downcast_ref::<crate::projectile::Projectile>()
                    .and_then(|p| p.source)
            })
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(sources(&b), [StateId(1), StateId(3)].into_iter().collect());
    b.advance(vec![], 0.07);
    assert_eq!(sources(&b), [StateId(2), StateId(4)].into_iter().collect());
}
#[test]
fn duo_teammate_hand_is_authoritative_and_never_exposes_enemies() {
    let config = BattleConfig::default();
    let loadouts: [PlayerLoadout; 4] = std::array::from_fn(|_| {
        setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "resource_painter",
        )
    });
    let mut battle = Battle::with_duo_loadouts(config, loadouts).unwrap();
    let ally = battle
        .active
        .get_mut(&StateId(3))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    ally.data.mana = 2.5;
    ally.data.echo = Some("cheap_spell_caster".into());
    ally.data.deck[0].cost = 0.75;
    let expected = ally.data.snapshot(&battle.config);
    let s = battle.snapshot();
    let a = serde_json::to_value(s.for_player(1)).unwrap();
    let other = serde_json::to_value(s.for_player(2)).unwrap();
    assert_eq!(
        a["private"]["companion"]["placement"]["effect_id"],
        "resource_painter"
    );
    assert!(a["teammate"]["companion"].get("placement").is_none());
    assert!(other["teammate"]["companion"].get("placement").is_none());
    assert_eq!(a["teammate"]["player_id"], 3);
    assert_eq!(a["teammate"]["mana"], 2.5);
    assert_eq!(a["teammate"]["echo"], "cheap_spell_caster");
    assert_eq!(a["teammate"]["hand"][0]["id"], expected.hand[0].id);
    assert_eq!(
        a["teammate"]["preview"]["id"],
        expected.preview.as_ref().unwrap().id
    );
    assert_eq!(other["teammate"]["player_id"], 4);
    assert_ne!(other["teammate"]["mana"], 2.5);
    let absent = serde_json::to_value(s.for_player(999)).unwrap();
    assert!(absent.get("teammate").is_none());
    let teammate = battle
        .active
        .get_mut(&StateId(3))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    teammate.data.deck.rotate_left(1);
    teammate.data.mana = 1.25;
    teammate.data.echo = Some("expensive_spell_caster".into());
    let next = serde_json::to_value(battle.snapshot().for_player(1)).unwrap();
    assert_eq!(next["teammate"]["mana"], 1.25);
    assert_eq!(next["teammate"]["echo"], "expensive_spell_caster");
    assert_ne!(
        next["teammate"]["hand"][0]["id"],
        a["teammate"]["hand"][0]["id"]
    );
}
#[test]
fn duo_single_knockdown_retains_resources_and_team_elimination_is_authoritative() {
    for (dead_slots, winner) in [
        (vec![1], None),
        (vec![1, 3], Some(Team::B)),
        (vec![2, 4], Some(Team::A)),
        (vec![1, 2, 3, 4], Some(Team::A)),
    ] {
        let cfg = BattleConfig::default();
        let loadouts = std::array::from_fn(|_| {
            setup(
                &[
                    "disarming",
                    "spell_copy",
                    "circling_birds",
                    "biting_cat",
                    "random_lightning",
                    "flying_broomstick",
                    "exploding_sand",
                    "speed_increasing_spell",
                ],
                18,
                "resource_painter",
            )
        });
        let mut battle = Battle::with_duo_loadouts(cfg, loadouts).unwrap();
        for slot in &dead_slots {
            let p = battle
                .active
                .get_mut(&StateId(*slot))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            p.unit.dynamic.health = 0.;
            p.data.mana = 0.;
            p.data.echo_cast_count = 2;
        }
        battle.advance(vec![], 0.1);
        assert_eq!(
            battle.result,
            winner.map(|team| BattleResult::TeamWinner { team })
        );
        for slot in &dead_slots {
            let p = battle.active[&StateId(*slot)]
                .as_any()
                .downcast_ref::<PlayerState>()
                .unwrap();
            assert!(p.dead);
            assert_eq!(p.data.deck.len(), 8);
            assert_eq!(p.data.echo_cast_count, 2);
        }
        if winner.is_none() {
            battle.advance(vec![], 0.1);
            assert!(
                battle.active[&StateId(1)]
                    .as_any()
                    .downcast_ref::<PlayerState>()
                    .unwrap()
                    .data
                    .mana
                    > 0.
            );
            assert_eq!(battle.result, None);
        }
    }
}
#[test]
fn duo_result_is_shared_stable_and_rejects_new_inputs_while_time_advances() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for id in [2, 4] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .health = 0.;
    }
    b.advance(vec![], 0.05);
    assert_eq!(b.result, Some(BattleResult::TeamWinner { team: Team::A }));
    for viewer in 1..=4 {
        let s = serde_json::to_value(b.snapshot().for_player(viewer)).unwrap();
        assert_eq!(s["result"]["outcome"], "team_winner");
        assert_eq!(s["result"]["team"], "a");
    }
    let target = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .target;
    let elapsed = b.elapsed;
    b.advance_inputs(
        vec![
            Input::Move(Command {
                player: 1,
                target: Point { x: 120., y: 100. },
            }),
            Input::Rescue {
                player: 1,
                target_player: 3,
            },
        ],
        0.1,
    );
    assert!(b.elapsed > elapsed);
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .target,
        target
    );
    assert_eq!(b.result, Some(BattleResult::TeamWinner { team: Team::A }));
}
#[test]
fn duo_rescue_preserves_progress_and_revives_at_configured_health() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    let loadouts = std::array::from_fn(|_| {
        setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "resource_painter",
        )
    });
    let mut b = Battle::with_duo_loadouts(cfg, loadouts).unwrap();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.health = 0.;
    p.data.mana = 9.;
    p.data.echo_cast_count = 2;
    p.unit
        .modifiers
        .register(StateId(777), 0, Modifier::BlockMove, false);
    b.advance(vec![], 0.1);
    assert!(b.active[&StateId(1)].is_dead());
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        1.,
    );
    assert!(
        (b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .rescue_progress
            - 1.)
            .abs()
            < 1e-9
    );
    let ally = serde_json::to_value(b.snapshot().for_player(3)).unwrap();
    let enemy = serde_json::to_value(b.snapshot().for_player(2)).unwrap();
    let target = |value: &serde_json::Value| {
        value["players"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == 1)
            .unwrap()
            .clone()
    };
    assert_eq!(target(&ally)["rescue_progress"], 1.);
    assert!(target(&enemy).get("rescue_progress").is_none());
    assert_eq!(ally["mode"], "duo");
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(778), 0, Modifier::BlockRescue, false);
    b.advance(vec![], 1.);
    assert_eq!(
        b.active[&StateId(3)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .rescue_target,
        None
    );
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .rescue_progress,
        1.
    );
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove(StateId(778), 0);
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        1.,
    );
    b.advance(vec![], 2.);
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(!p.dead);
    assert_eq!(p.unit.dynamic.health, 1208.);
    assert_eq!(p.data.mana, 10.);
    assert_eq!(p.data.echo_cast_count, 2);
    assert!(!p.unit.effective().block_move);
    assert!(p.unit.effective().control_immune);
    assert_eq!(p.unit.effective().damage_taken_multiplier, 0.);
    b.advance(vec![], 4.);
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(!p.unit.effective().control_immune);
    assert_eq!(p.unit.effective().damage_taken_multiplier, 1.);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.health = 0.;
    p.data.mana = 0.;
    b.advance(vec![], 0.1);
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        4.,
    );
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(!p.dead);
    assert_eq!(p.unit.dynamic.health, 805.);
    assert!(p.data.mana >= 5. && p.data.mana <= 10.);
    b.advance(vec![], 4.);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.1);
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        4.,
    );
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(p.dead);
    assert_eq!(p.knockdowns, 3);
    assert_eq!(p.rescue_progress, 0.);
}
#[test]
fn duo_grouped_speed_is_per_unit_and_rescue_clears_revived_body() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    let loadouts = std::array::from_fn(|_| {
        setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "resource_painter",
        )
    });
    let mut b = Battle::with_duo_loadouts(cfg, loadouts).unwrap();
    for (id, multiplier) in [(1, 1.5), (2, 0.8), (3, 1.3), (4, 1.65)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.modifiers.register(
            StateId(900 + id),
            0,
            Modifier::GroupedMoveSpeed {
                group: ("speed-test", 0),
                multiplier,
            },
            false,
        );
    }
    assert_eq!(
        b.active[&StateId(1)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier,
        1.5
    );
    assert_eq!(
        b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier,
        0.8
    );
    assert_eq!(
        b.active[&StateId(4)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier,
        1.65
    );
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.1);
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        1.,
    );
    let before = b.active[&StateId(3)].unit().unwrap().dynamic.position;
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 3,
            target: Point {
                x: before.x + 30.,
                y: before.y,
            },
        })],
        0.1,
    );
    let after = b.active[&StateId(3)].unit().unwrap().dynamic.position;
    assert!((after.x - before.x - 4.55).abs() < 1e-8);
    let progress = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .rescue_progress;
    assert!((progress - 1.1).abs() < 1e-8);
    b.advance(vec![], 3.0);
    assert!(!b.active[&StateId(1)].is_dead());
    assert_eq!(
        b.active[&StateId(1)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier,
        1.
    );
    assert_eq!(
        b.active[&StateId(3)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier,
        1.3
    );
    let revived = b.active.get_mut(&StateId(1)).unwrap().unit_mut().unwrap();
    assert!(revived.effective().control_immune);
    revived.modifiers.register(
        StateId(998),
        0,
        Modifier::GroupedMoveSpeed {
            group: ("friendly-speed", 0),
            multiplier: 1.5,
        },
        false,
    );
    assert_eq!(revived.effective().move_speed_multiplier, 1.5);
}
#[test]
fn duo_speed_snapshots_expose_each_units_current_multiplier() {
    let loadouts = std::array::from_fn(|_| {
        setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "resource_painter",
        )
    });
    let mut b = Battle::with_duo_loadouts(BattleConfig::default(), loadouts).unwrap();
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(
            StateId(999),
            0,
            Modifier::GroupedMoveSpeed {
                group: ("test", 0),
                multiplier: 1.5,
            },
            false,
        );
    for viewer in 1..=4 {
        let snap = serde_json::to_value(b.snapshot().for_player(viewer)).unwrap();
        let players = snap["players"].as_array().unwrap();
        let speed = |id| {
            players.iter().find(|p| p["id"] == id).unwrap()["effects"]["move_speed_multiplier"]
                .as_f64()
                .unwrap()
        };
        assert_eq!(speed(3), 1.5);
        assert_eq!(speed(1), 1.);
    }
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(999));
    let snap = serde_json::to_value(b.snapshot().for_player(3)).unwrap();
    let player = snap["players"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == 3)
        .unwrap();
    assert_eq!(player["effects"]["move_speed_multiplier"], 1.);
}
#[test]
fn duo_rescue_has_no_distance_limit_and_rejects_enemy_rescuers() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let down = b.active.get_mut(&StateId(1)).unwrap().unit_mut().unwrap();
    down.dynamic.position = Point { x: 0., y: 0. };
    down.dynamic.health = 0.;
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 125., y: 180. };
    b.advance(vec![], 0.05);
    b.advance_inputs(
        vec![
            Input::Rescue {
                player: 2,
                target_player: 1,
            },
            Input::Rescue {
                player: 3,
                target_player: 1,
            },
        ],
        1.,
    );
    let enemy = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(enemy.rescue_target.is_none());
    let ally = b.active[&StateId(3)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(ally.rescue_target, Some(1));
    let down = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!((down.rescue_progress - 1.).abs() < 1e-9);
}
#[test]
fn duo_card_level_override_affects_effect_context_without_changing_solo() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.duo.card_level_overrides.insert(
        "disarming".into(),
        BTreeMap::from([(18, BTreeMap::from([("base_damage".into(), 200.)]))]),
    );
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut duo =
        Battle::with_duo_loadouts(cfg.clone(), std::array::from_fn(|_| loadout.clone())).unwrap();
    let mut solo = Battle::with_loadouts(cfg.clone(), [loadout.clone(), loadout.clone()]).unwrap();
    for (battle, expected) in [(&mut duo, 200.), (&mut solo, 134.)] {
        let player = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        let index = player
            .data
            .deck
            .iter()
            .position(|c| c.kind == "disarming")
            .unwrap();
        player.data.deck.swap(0, index);
        let card_id = player.data.deck[0].id;
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id,
                target: Point { x: 180., y: 50. },
            }],
            0.01,
        );
        assert!(battle.events.iter().any(|e| matches!(&e.event, crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "disarming" && c.level == 18 && c.values.get("base_damage") == Some(&expected))));
    }
    cfg.duo
        .card_level_overrides
        .get_mut("disarming")
        .unwrap()
        .get_mut(&18)
        .unwrap()
        .insert("not_a_parameter".into(), 1.);
    assert!(matches!(
        Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())),
        Err("invalid_duo_card_override")
    ));
}
#[test]
fn duo_lightning_can_credit_same_player_after_rescue() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    cfg.duo.rescue_seconds = 0.1;
    cfg.duo.revive_protection_seconds = 0.1;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(4))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(800), 0, Modifier::Invisible, false);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 1.;
    let player = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = player
        .data
        .deck
        .iter()
        .position(|c| c.kind == "random_lightning")
        .unwrap();
    player.data.deck.swap(0, i);
    let card_id = player.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 100., y: 80. },
        }],
        0.05,
    );
    for _ in 0..50 {
        if b.active[&StateId(2)].is_dead() {
            break;
        }
        b.advance(vec![], 0.05);
    }
    assert!(b.active[&StateId(2)].is_dead());
    b.advance_inputs(
        vec![Input::Rescue {
            player: 4,
            target_player: 2,
        }],
        0.1,
    );
    assert!(!b.active[&StateId(2)].is_dead());
    b.advance(vec![], 0.15);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 1.;
    for _ in 0..50 {
        if b.active[&StateId(2)].is_dead() {
            break;
        }
        b.advance(vec![], 0.05);
    }
    assert!(b.active[&StateId(2)].is_dead());
    let amounts: Vec<_> = b
        .snapshot()
        .visual_effects
        .iter()
        .filter(|v| v.kind == "damage")
        .map(|v| v.amount)
        .collect();
    assert!(
        amounts.contains(&50.) && amounts.contains(&55.),
        "{amounts:?}"
    );
    b.advance_inputs(
        vec![Input::Rescue {
            player: 4,
            target_player: 2,
        }],
        0.1,
    );
    b.advance(vec![], 0.15);
    let target = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    target.dynamic.health = 500.;
    for _ in 0..50 {
        if b.snapshot()
            .visual_effects
            .iter()
            .any(|v| v.kind == "damage" && v.amount == 60.)
        {
            break;
        }
        b.advance(vec![], 0.05);
    }
    assert!(b
        .snapshot()
        .visual_effects
        .iter()
        .any(|v| v.kind == "damage" && v.amount == 60.));
}
#[test]
fn duo_player_collision_separation_cannot_cross_midline() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, x) in [(1, 124.), (3, 123.), (2, 126.), (4, 127.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 90. };
    }
    b.advance(vec![], 1.);
    for id in [1, 3] {
        assert!(b.active[&StateId(id)].unit().unwrap().dynamic.position.x <= 125.);
    }
    for id in [2, 4] {
        assert!(b.active[&StateId(id)].unit().unwrap().dynamic.position.x >= 125.);
    }
}
#[test]
fn duo_rescue_is_interrupted_by_real_disarm_and_can_resume() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 210., y: 120. };
    b.advance(vec![], 0.05);
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        0.5,
    );
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let index = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "disarming")
        .unwrap();
    p.data.deck.swap(0, index);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id,
            target: Point { x: 40., y: 120. },
        }],
        0.05,
    );
    for _ in 0..30 {
        b.advance(vec![], 0.05);
        if b.active[&StateId(3)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .rescue_target
            .is_none()
        {
            break;
        }
    }
    let saved = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .rescue_progress;
    assert!(saved > 0. && saved < 4.);
    let rescuer = b.active[&StateId(3)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(rescuer.unit.dynamic.health < rescuer.unit.base.max_health);
    assert!(rescuer.rescue_target.is_none());
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        0.2,
    );
    assert!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .rescue_progress
            > saved
    );
}
#[test]
fn duo_invisibility_is_visible_to_allies_and_absent_to_both_enemies() {
    let cfg = BattleConfig::default();
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(888), 0, Modifier::Invisible, false);
    for viewer in [1, 3] {
        assert!(b
            .snapshot()
            .for_player(viewer)
            .players
            .iter()
            .any(|p| p.id == 1));
    }
    for viewer in [2, 4] {
        assert!(!b
            .snapshot()
            .for_player(viewer)
            .players
            .iter()
            .any(|p| p.id == 1));
    }
}
#[test]
fn auto_heal_preserves_lowest_health_unit_at_identical_position() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let position = b.active[&StateId(1)].unit().unwrap().dynamic.position;
    let ally = b.active.get_mut(&StateId(3)).unwrap().unit_mut().unwrap();
    ally.dynamic.position = position;
    ally.dynamic.health = ally.base.max_health * 0.25;
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "healing_drip".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::AutoCard {
            player: 1,
            card_id: card,
        }],
        0.01,
    );
    assert!(b.events.iter().any(|e| matches!(&e.event, crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.instance_id == Some(card) && c.target_unit == Some(StateId(3)))));
}
#[test]
fn friendly_health_strategy_includes_caster_and_respects_range() {
    use crate::auto_target::{resolve, Selection, Strategy};
    let cfg = BattleConfig::default();
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, x, ratio) in [(1, 40., 0.25), (3, 200., 0.1)] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y: 50. };
        u.dynamic.health = u.base.max_health * ratio;
    }
    let view = BattleView {
        active: &b.active,
        dt: 0.,
        events: &b.events,
        tick: b.tick,
        grade: Grade(2),
        bounds: b.config.battlefield_bounds(),
        config: &b.config,
    };
    assert_eq!(
        resolve(
            &view,
            StateId(1),
            Team::A,
            Strategy::LowestAllyHealthRatio,
            &b.config.card_definitions["healing_drip"]
        ),
        Some(Selection::Unit(StateId(1), Point { x: 40., y: 50. }))
    );
    assert_eq!(
        resolve(
            &view,
            StateId(1),
            Team::A,
            Strategy::LowestAllyHealthRatio,
            &b.config.card_definitions["area_heal"]
        ),
        Some(Selection::Unit(StateId(3), Point { x: 200., y: 50. }))
    );
}
#[test]
fn flashback_uses_effect_strategy_and_keeps_instance_identity() {
    for (kind, expected) in [
        ("explosive_firework", Some(Point { x: 130., y: 50. })),
        ("disarming", Some(Point { x: 180., y: 50. })),
        ("hiding_fog", Some(Point { x: 40., y: 50. })),
        ("flying_broomstick", Some(Point { x: 250., y: 50. })),
        ("area_heal", Some(Point { x: 40., y: 50. })),
        ("random_lightning", None),
    ] {
        let mut cfg = BattleConfig::default();
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 1.;
        let loadout = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        for (id, x, hp, max) in [
            (1, 40., 100., 100.),
            (2, 130., 80., 100.),
            (4, 180., 90., 200.),
        ] {
            let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            u.dynamic.position = Point { x, y: 50. };
            u.dynamic.health = hp;
            u.base.max_health = max;
        }
        let base = b.config.card_definitions[kind].base_cost;
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        let index = p
            .data
            .deck
            .iter()
            .position(|c| c.kind == "spell_copy")
            .unwrap();
        p.data.deck.swap(0, index);
        p.data.last_spell = Some(player::SpellRecord {
            kind: kind.into(),
            level: 18,
            base_cost: base,
            echo_bonus: 0,
        });
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: card,
            }],
            0.01,
        );
        assert!(b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::PlayerCardAccepted(c,_) if c.instance_id==Some(card)&&c.played_kind=="spell_copy"&&c.effect_id==kind&&expected.is_none_or(|target|c.target==target))),"flashback failed for {kind}");
    }
}
#[test]
fn invalid_flashback_does_not_spend_or_recurse() {
    for previous in [None, Some("spell_copy"), Some("unknown_effect")] {
        let mut cfg = BattleConfig::default();
        cfg.mana_initial = 10.;
        let loadout = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        let i = p
            .data
            .deck
            .iter()
            .position(|c| c.kind == "spell_copy")
            .unwrap();
        p.data.deck.swap(0, i);
        p.data.last_spell = previous.map(|kind| player::SpellRecord {
            kind: kind.into(),
            level: 18,
            base_cost: 3.,
            echo_bonus: 0,
        });
        let card = p.data.deck[0].id;
        let mana = p.data.mana;
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: card,
            }],
            0.,
        );
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert_eq!(p.data.mana, mana);
        assert_eq!(p.data.deck[0].id, card);
        assert!(!b
            .events
            .iter()
            .any(|e| matches!(e.event, crate::cards::CardEvent::PlayerCardAccepted(..))));
    }
}
#[test]
fn duo_selects_nearest_and_lowest_ratio_independently() {
    use crate::auto_target::{resolve, Selection, Strategy};
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, x, y, hp, max_hp) in [
        (1, 40., 50., 100., 100.),
        (2, 130., 50., 80., 100.),
        (4, 180., 50., 90., 200.),
    ] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y };
        unit.dynamic.health = hp;
        unit.base.max_health = max_hp;
    }
    let view = BattleView {
        active: &b.active,
        dt: 0.,
        events: &b.events,
        tick: b.tick,
        grade: Grade(2),
        bounds: b.config.battlefield_bounds(),
        config: &b.config,
    };
    let def = &b.config.card_definitions["disarming"];
    assert_eq!(
        resolve(&view, StateId(1), Team::A, Strategy::NearestEnemy, def),
        Some(Selection::Position(Point { x: 130., y: 50. }))
    );
    assert_eq!(
        resolve(
            &view,
            StateId(1),
            Team::A,
            Strategy::LowestEnemyHealthRatio,
            def
        ),
        Some(Selection::Position(Point { x: 180., y: 50. }))
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 50.;
    b.active
        .get_mut(&StateId(4))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 100.;
    let view = BattleView {
        active: &b.active,
        dt: 0.,
        events: &b.events,
        tick: b.tick,
        grade: Grade(2),
        bounds: b.config.battlefield_bounds(),
        config: &b.config,
    };
    assert_eq!(
        resolve(
            &view,
            StateId(1),
            Team::A,
            Strategy::LowestEnemyHealthRatio,
            &b.config.card_definitions["disarming"]
        ),
        Some(Selection::Position(Point { x: 130., y: 50. })),
        "equal ratios use deterministic StateId ordering"
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(888), 0, Modifier::Invisible, false);
    let view = BattleView {
        active: &b.active,
        dt: 0.,
        events: &b.events,
        tick: b.tick,
        grade: Grade(2),
        bounds: b.config.battlefield_bounds(),
        config: &b.config,
    };
    assert_eq!(
        resolve(
            &view,
            StateId(1),
            Team::A,
            Strategy::NearestEnemy,
            &b.config.card_definitions["biting_cat"]
        ),
        Some(Selection::Position(Point { x: 180., y: 50. })),
        "invisible enemy excluded"
    );
    for id in [2, 4] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(888), 0, Modifier::Invisible, false);
    }
    let view = BattleView {
        active: &b.active,
        dt: 0.,
        events: &b.events,
        tick: b.tick,
        grade: Grade(2),
        bounds: b.config.battlefield_bounds(),
        config: &b.config,
    };
    let bounds = view.battlefield_bounds();
    let center = Point {
        x: (bounds.min.x + bounds.max.x) / 2.,
        y: (bounds.min.y + bounds.max.y) / 2.,
    };
    assert_eq!(
        resolve(
            &view,
            StateId(1),
            Team::A,
            Strategy::NearestEnemy,
            &b.config.card_definitions["biting_cat"]
        ),
        Some(Selection::Position(center))
    );
}
#[test]
fn each_formal_spell_uses_its_strategy_in_real_duo_battle() {
    use crate::auto_target::{player_strategy, Strategy};
    for kind in [
        "randomized_book",
        "random_lightning",
        "circling_birds",
        "card_stealer",
        "speed_increasing_spell",
        "big_shield",
        "small_shield",
        "hiding_fog",
        "biting_cat",
        "explosive_firework",
        "bouncing_aoe",
        "disarming",
        "exploding_sand",
        "bouncing_dart",
        "area_heal",
        "healing_drip",
        "flying_broomstick",
    ] {
        let mut cfg = BattleConfig::default();
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 1.;
        let loadout = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        for (id, x, y, hp, max) in [
            (1, 40., 50., 50., 100.),
            (3, 60., 70., 90., 100.),
            (2, 130., 50., 80., 100.),
            (4, 180., 50., 90., 200.),
        ] {
            let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            u.dynamic.position = Point { x, y };
            u.dynamic.health = hp;
            u.base.max_health = max;
        }
        let base = b.config.card_definitions[kind].base_cost;
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = base;
        let id = p.data.deck[0].id;
        let bounds = b.config.battlefield_bounds();
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: id,
            }],
            0.01,
        );
        let ctx = b
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.instance_id == Some(id) => {
                    Some(c)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("not accepted: {kind}"));
        let expected = match player_strategy(kind).unwrap() {
            Strategy::PositionIndependent => None,
            Strategy::Source | Strategy::LowestAllyHealthRatio => Some(Point { x: 40., y: 50. }),
            Strategy::Forward => Some(Point {
                x: bounds.max.x,
                y: 50.,
            }),
            Strategy::NearestEnemy => Some(Point { x: 130., y: 50. }),
            Strategy::LowestEnemyHealthRatio => Some(Point { x: 180., y: 50. }),
            Strategy::Backward => panic!("unexpected backward spell"),
            Strategy::NearestFriendlySummonOrSelf => panic!("unexpected summon strategy"),
        };
        if let Some(expected) = expected {
            assert_eq!(ctx.target, expected, "wrong target for {kind}");
        }
    }
}
#[test]
fn shared_effect_definitions_preserve_identity_through_cast_flashback_and_spell_copier() {
    for (kind, range, damage) in [("a_short", 20., 134.), ("z_long", 60., 234.)] {
        for (flash, manual) in [(false, false), (false, true), (true, false)] {
            let mut cfg = BattleConfig::default();
            cfg.player_attack_range = 1.;
            cfg.mana_initial = 10.;
            cfg.mana_regen_interval = 1e12;
            for (name, r, d) in [("a_short", 20., 134.), ("z_long", 60., 234.)] {
                let mut def = cfg.card_definitions["disarming"].clone();
                def.kind = name.into();
                def.target_range = Some(r);
                def.levels
                    .insert(17, [("base_damage".into(), d + 1.)].into_iter().collect());
                def.levels
                    .insert(18, [("base_damage".into(), d)].into_iter().collect());
                cfg.card_definitions.insert(name.into(), def);
            }
            let loadout = setup(
                &[
                    "disarming",
                    "spell_copy",
                    "circling_birds",
                    "biting_cat",
                    "random_lightning",
                    "flying_broomstick",
                    "exploding_sand",
                    "speed_increasing_spell",
                ],
                18,
                "spell_copier",
            );
            let mut b =
                Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
            b.active
                .get_mut(&StateId(1))
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position = Point { x: 40., y: 50. };
            for id in [2, 4] {
                b.active
                    .get_mut(&StateId(id))
                    .unwrap()
                    .unit_mut()
                    .unwrap()
                    .dynamic
                    .position = Point { x: 150., y: 50. };
            }
            let p = b
                .active
                .get_mut(&StateId(1))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            p.data.companion_elapsed = p.data.companion_duration;
            let companion = p.data.companions[0].id;
            p.data.deck[0].kind = if flash {
                "spell_copy".into()
            } else {
                kind.into()
            };
            p.data.deck[0].cost = 3.;
            p.data.deck[0].level = if flash { 16 } else { 18 };
            p.data.last_spell = Some(player::SpellRecord {
                kind: kind.into(),
                level: 18,
                base_cost: 3.,
                echo_bonus: 0,
            });
            let card = p.data.deck[0].id;
            b.advance_inputs(
                vec![Input::Companion {
                    player: 1,
                    card_id: companion,
                    target: Point { x: 55., y: 50. },
                }],
                0.05,
            );
            b.advance(vec![], 0.05);
            let input = if manual {
                Input::Cast {
                    player: 1,
                    card_id: card,
                    target: Point { x: 50., y: 50. },
                }
            } else {
                Input::AutoCard {
                    player: 1,
                    card_id: card,
                }
            };
            b.advance_inputs(vec![input], 0.05);
            let accepted = b
                .events
                .iter()
                .find_map(|e| match &e.event {
                    crate::cards::CardEvent::PlayerCardAccepted(c, _)
                        if c.instance_id == Some(card) =>
                    {
                        Some(c.clone())
                    }
                    _ => None,
                })
                .expect("card accepted through Battle");
            assert_eq!(accepted.kind, kind);
            assert_eq!(
                accepted.played_kind,
                if flash { "spell_copy" } else { kind }
            );
            assert_eq!(accepted.level, if flash { 17 } else { 18 });
            assert_eq!(
                accepted.values["base_damage"],
                if flash { damage + 1. } else { damage }
            );
            if !manual {
                assert!(
                    (accepted.origin.unwrap().distance(accepted.target) - range).abs() < 1e-6,
                    "{kind} flash={flash} origin={:?} target={:?}",
                    accepted.origin,
                    accepted.target
                );
            }
            let mut copy = None;
            for _ in 0..100 {
                b.advance(vec![], 0.05);
                for e in &b.events {
                    if let crate::cards::CardEvent::EffectExecuted(c) = &e.event {
                        if c.effect_id == "disarming"
                            && c.invocation == crate::cards::Invocation::Effect
                            && c.owner == 1
                        {
                            copy = Some(c.clone());
                        }
                    }
                }
            }
            let copy = copy.expect("SpellCopier copied effect through Battle");
            assert_eq!(copy.kind, kind);
            assert_eq!(copy.values["base_damage"], damage);
            assert_eq!(copy.level, 18);
            let origin = copy.origin.unwrap();
            assert!((origin.distance(copy.target) - range).abs() < 1e-6);
            assert_ne!(copy.source, StateId(1));
            assert!(
                [StateId(2), StateId(4)].iter().any(|id| {
                    let unit = b.active[id].unit().unwrap();
                    unit.dynamic.health < unit.base.max_health
                }),
                "the shared effect must also settle real damage"
            );
        }
    }
}
#[test]
fn spider_swarm_uses_clamped_center_and_six_independent_units() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 50., y: 80. };
    p.data.deck[0].kind = "six_spiders".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        0.01,
    );
    b.advance(vec![], 0.01);
    let units: Vec<_> = b
        .pending
        .values()
        .filter_map(|s| {
            (s.effect_context()
                .is_some_and(|c| c.effect_id == "six_spiders"))
            .then(|| s.unit().unwrap())
        })
        .collect();
    assert_eq!(units.len(), 6);
    let center = Point { x: 80., y: 80. };
    assert_eq!(
        units
            .iter()
            .filter(|u| u.dynamic.position.distance(center) < 1e-9)
            .count(),
        1
    );
    assert_eq!(
        units
            .iter()
            .filter(|u| (u.dynamic.position.distance(center) - 18.).abs() < 1e-8)
            .count(),
        5
    );
    assert!(units
        .iter()
        .any(|u| (u.dynamic.position.x - 98.).abs() < 1e-8
            && (u.dynamic.position.y - 80.).abs() < 1e-8));
    assert!(units
        .iter()
        .all(|u| u.base.max_health == 88. && u.base.attack_damage == 44.));
}
#[test]
fn spider_swarm_reserves_whole_batches_across_teammates() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 100.;
    cfg.mana_max = 100.;
    cfg.mana_regen_interval = 1e12;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let mut commands = Vec::new();
    for (id, count) in [(1, 3), (3, 2)] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        for card in p.data.deck.iter_mut().take(count) {
            card.kind = "six_spiders".into();
            card.level = 18;
            card.cost = 3.;
            commands.push(Input::Cast {
                player: id as usize,
                card_id: card.id,
                target: p.unit.dynamic.position,
            });
        }
    }
    b.advance_inputs(commands, 0.01);
    let mana: f64 = [1, 3]
        .into_iter()
        .map(|id| {
            b.active[&StateId(id)]
                .as_any()
                .downcast_ref::<PlayerState>()
                .unwrap()
                .data
                .mana
        })
        .sum();
    assert!(
        (mana - 188.).abs() < 1e-8,
        "fifth batch must not be charged"
    );
    let reserved: usize = b
        .active
        .values()
        .chain(b.pending.values())
        .filter(|s| {
            s.effect_context()
                .is_some_and(|c| c.effect_id == "six_spiders")
        })
        .map(|s| s.summon_reservation())
        .sum();
    assert_eq!(reserved, 24);
    b.advance(vec![], 0.01);
    let individuals = b
        .pending
        .values()
        .filter(|s| {
            s.effect_context()
                .is_some_and(|c| c.effect_id == "six_spiders")
                && s.unit().is_some()
        })
        .count();
    assert_eq!(individuals, 24);
}
#[test]
fn spider_swarm_individuals_attack_and_cast_event_is_not_multiplied() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    cfg.player_max_health = 2000.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 110.)] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y: 80. };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        u.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "six_spiders".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        0.05,
    );
    let mut effects = std::collections::BTreeSet::new();
    let mut attackers = std::collections::BTreeSet::new();
    for _ in 0..120 {
        b.advance(vec![], 0.05);
        for record in &b.events {
            match &record.event {
                crate::cards::CardEvent::EffectExecuted(ctx) if ctx.effect_id == "six_spiders" => {
                    effects.insert(record.tick);
                }
                crate::cards::CardEvent::DamageResolved {
                    source: Some(source),
                    target,
                    before,
                    after,
                    ..
                } if *target == StateId(2) && (before - after - 44.).abs() < 1e-8 => {
                    attackers.insert(*source);
                }
                _ => {}
            }
        }
    }
    assert_eq!(
        effects.len(),
        1,
        "one actual cast must not generate six effect events"
    );
    assert!(
        attackers.len() >= 2,
        "multiple individual spiders must deal actual damage"
    );
}
#[test]
fn centaur_pierces_ground_and_air_beyond_acquisition_range() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, x) in [(1, 10.), (3, 80.), (2, 130.), (4, 180.)] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y: 50. };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        u.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
        if id == 2 {
            u.height = Height::Air;
        }
    }
    let health: Vec<_> = [2, 3, 4]
        .iter()
        .map(|id| b.active[&StateId(*id)].unit().unwrap().dynamic.health)
        .collect();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "centaur_archer".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 30., y: 50. },
        }],
        0.05,
    );
    for _ in 0..64 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        health[0] - 70.
    );
    assert_eq!(
        b.active[&StateId(3)].unit().unwrap().dynamic.health,
        health[1]
    );
    assert_eq!(
        b.active[&StateId(4)].unit().unwrap().dynamic.health,
        health[2] - 70.
    );
}
#[test]
fn centaur_does_not_fire_until_enemy_enters_acquisition_range() {
    let mut cfg = test_config();
    cfg.player_max_health = 2000.;
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 10.), (2, 180.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "centaur_archer".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 30., y: 80. },
        }],
        0.05,
    );
    for _ in 0..60 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 2000.);
    let centaur = b
        .active
        .values()
        .find(|s| {
            s.effect_context()
                .is_some_and(|c| c.effect_id == "centaur_archer")
        })
        .unwrap()
        .unit()
        .unwrap();
    assert!(
        centaur.dynamic.position.x > 30.,
        "centaur advances toward out-of-range enemy"
    );
    for _ in 0..100 {
        b.advance(vec![], 0.05);
    }
    assert!(b.active[&StateId(2)].unit().unwrap().dynamic.health < 2000.);
}
#[test]
fn snowball_knockback_does_not_interrupt_casting() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 20.), (2, 100.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let snow = {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "growing_snowball".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        p.data.deck[0].id
    };
    let disarm = {
        let p = b
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "disarming".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        p.data.deck[0].id
    };
    let health = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: snow,
                target: Point { x: 180., y: 80. },
            },
            Input::Cast {
                player: 2,
                card_id: disarm,
                target: Point { x: 20., y: 80. },
            },
        ],
        1. / 60.,
    );
    for _ in 0..55 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < health {
            break;
        }
    }
    assert!(b.active[&StateId(2)].unit().unwrap().dynamic.health < health);
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        b.active[&StateId(2)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .casting
            .is_some(),
        "snowball displacement must not interrupt an otherwise valid cast"
    );
}
#[test]
fn snowball_continuous_hit_damage_and_snow_lifetime_across_tick_rates() {
    for hz in [20., 30., 60.] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        cfg.player_attack_range = 1.;
        cfg.player_max_health = 5000.;
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 20.), (2, 100.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x, y: 80. };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
            unit.modifiers
                .register(StateId(999), 1, Modifier::BlockMove, false);
        }
        let card = {
            let p = b
                .active
                .get_mut(&StateId(1))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            p.data.deck[0].kind = "growing_snowball".into();
            p.data.deck[0].level = 18;
            p.data.deck[0].cost = 3.;
            p.data.deck[0].id
        };
        let health = b.active[&StateId(2)].unit().unwrap().dynamic.health;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 180., y: 80. },
            }],
            1. / hz,
        );
        for _ in 0..(hz as usize * 2) {
            b.advance(vec![], 1. / hz);
            if b.active[&StateId(2)].unit().unwrap().dynamic.health < health {
                break;
            }
        }
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            health - 185.,
            "swept hit and distance band at {hz} Hz"
        );
        for _ in 0..(hz as usize * 3) {
            b.advance(vec![], 1. / hz);
        }
        assert!(
            (b.active[&StateId(2)]
                .unit()
                .unwrap()
                .effective()
                .move_speed_multiplier
                - 0.7)
                .abs()
                < 1e-8,
            "snow slow at {hz} Hz"
        );
        for _ in 0..(hz as usize * 8) {
            b.advance(vec![], 1. / hz);
        }
        assert!(
            (b.active[&StateId(2)]
                .unit()
                .unwrap()
                .effective()
                .move_speed_multiplier
                - 1.)
                .abs()
                < 1e-8,
            "snow expires at {hz} Hz"
        );
    }
}
#[test]
fn snowball_damage_cap_uses_battle_configuration() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    cfg.player_max_health = 5000.;
    cfg.card_definitions
        .get_mut("growing_snowball")
        .unwrap()
        .parameters
        .insert("max_damage_multiplier".into(), 1.2);
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 20.), (2, 100.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let player = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "growing_snowball".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 3.;
    let card_id = player.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 180., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000. - 125.
    );
}
#[test]
fn snowball_air_targets_become_hittable_after_one_hundred_units() {
    for (x, expected) in [(80., 0.), (145., 267.)] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 1.;
        cfg.player_max_health = 5000.;
        let mut b = Battle::new(cfg);
        for (id, pos) in [(1, 20.), (2, x)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x: pos, y: 80. };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
            unit.modifiers
                .register(StateId(999), 1, Modifier::BlockMove, false);
        }
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .height = Height::Air;
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "growing_snowball".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        let card = p.data.deck[0].id;
        let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 180., y: 80. },
            }],
            1. / 60.,
        );
        for _ in 0..130 {
            b.advance(vec![], 1. / 60.);
        }
        assert_eq!(
            before - b.active[&StateId(2)].unit().unwrap().dynamic.health,
            expected,
            "air target at x={x}"
        );
    }
}
#[test]
fn resource_converter_actual_move_windows_grant_one_mana_after_four_charges() {
    fn player(b: &Battle) -> &PlayerState {
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
    }
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    let mut b = Battle::new(cfg);
    {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.echo = Some("resource_converter".into());
        p.data.mana = 0.;
    }
    let start = player(&b).data.move_cards;
    for i in 0..5 {
        let pos = player(&b).unit.dynamic.position;
        let target = Point {
            x: if pos.x < 60. { 75. } else { 25. },
            y: pos.y,
        };
        b.advance_inputs(vec![Input::Move(Command { player: 1, target })], 0.01);
        for _ in 0..100 {
            b.advance(vec![], 0.01);
        }
        assert_eq!(player(&b).data.move_cards, start - i - 1);
        assert_eq!(player(&b).data.resource_converter_move_count, ((i + 1) % 4) as u8);
        assert_eq!(player(&b).data.resource_converter_pending_snitch, i == 3);
    }
    // Normal regeneration also runs during movement; the fifth charge adds exactly one.
    let expected = 5.05 / b.config.mana_regen_interval + 1.;
    assert!((player(&b).data.mana - expected).abs() < 0.05);
}
#[test]
fn six_companion_carrier_twins_companion_pool_cooldowns_and_health_in_real_battle() {
    let cfg = BattleConfig::default();
    assert_eq!(cfg.companion_initial_cooldown, 6.);
    assert_eq!(cfg.companion_next_cooldown, 46.5);
    let mut loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    loadout.companions = vec![
        LoadoutCard {
            kind: "spell_copier".into(),
            level: 14,
        },
        LoadoutCard {
            kind: "resource_painter".into(),
            level: 16,
        },
        LoadoutCard {
            kind: "ball_striker".into(),
            level: 18,
        },
    ];
    loadout.echo = Some("six_companion_carrier".into());
    let mut opponent = loadout.clone();
    opponent.echo = None;
    let mut b = Battle::with_loadouts(cfg, [loadout, opponent]).unwrap();
    let first = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(first.data.companion_duration, 6.);
    assert_eq!(first.data.companion_full, 6.);
    let mut ids = BTreeSet::new();
    for index in 0..6 {
        let (id, kind, level, origin) = {
            let p = b
                .active
                .get_mut(&StateId(1))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            p.data.companion_elapsed = p.data.companion_duration;
            let c = &p.data.companions[0];
            (
                c.id,
                c.kind.clone(),
                c.level(&b.config),
                p.unit.dynamic.position,
            )
        };
        assert!(ids.insert(id), "each extra is a distinct instance");
        assert!(["spell_copier", "resource_painter", "ball_striker"].contains(&kind.as_str()));
        if index < 3 {
            assert_eq!(
                kind,
                ["spell_copier", "resource_painter", "ball_striker"][index]
            );
        }
        assert_eq!(
            level,
            match kind.as_str() {
                "spell_copier" => 14,
                "resource_painter" => 16,
                _ => 18,
            }
        );
        let raw = b.config.card_definitions[&kind]
            .effect_level_values(level)
            .unwrap()["max_hp"];
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: id,
                target: Point {
                    x: origin.x + 25.,
                    y: origin.y,
                },
            }],
            0.01,
        );
        let accepted = b
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCompanionAccepted(ctx)
                    if ctx.instance_id == Some(id) =>
                {
                    Some(ctx)
                }
                _ => None,
            })
            .expect("companion accepted");
        assert_eq!(accepted.values["max_hp"], (raw * 0.95).round());
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert_eq!(p.data.companion_duration, 34.5);
        if index < 5 {
            assert!(!p.data.companions.is_empty());
        } else {
            assert!(p.data.companions.is_empty());
            assert_eq!(p.data.six_companion_carrier_extra_count, 3);
        }
        for _ in 0..3 {
            b.advance(vec![], 0.01);
        }
        let spawned = b
            .active
            .values()
            .find(|s| {
                s.effect_context()
                    .is_some_and(|c| c.instance_id == Some(id))
                    && s.unit().is_some()
            })
            .expect("accepted companion is spawned");
        assert_eq!(
            spawned.unit().unwrap().base.max_health,
            (raw * 0.95).round(),
            "health reduction must reach the Unit itself"
        );
        for state in b.active.values_mut() {
            if let Some(unit) = state.unit_mut() {
                if unit.team == Team::A && unit.kind == UnitKind::Companion {
                    unit.dynamic.health = 0.;
                }
            }
        }
        b.advance(vec![], 0.01);
    }
    let other = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(other.data.companion_duration, 6.);
    assert_eq!(other.data.six_companion_carrier_extra_count, 0);
}
#[test]
fn weather_two_independent_clouds_damage_and_do_not_stack_same_debuff() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, pos) in [
        (1, Point { x: 50., y: 60. }),
        (2, Point { x: 150., y: 80. }),
        (3, Point { x: 50., y: 100. }),
        (4, Point { x: 220., y: 150. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = pos;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        u.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
    }
    let mut commands = Vec::new();
    for id in [1, 3] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "moving_cloud".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        commands.push(Input::Cast {
            player: id as usize,
            card_id: p.data.deck[0].id,
            target: Point { x: 150., y: 80. },
        });
    }
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.advance_inputs(commands, 1. / 60.);
    for _ in 0..62 {
        b.advance(vec![], 1. / 60.);
    }
    let target = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(target.dynamic.health, before - 90.);
    assert!((target.effective().healing_taken_multiplier - 0.4).abs() < 1e-8);
}
#[test]
fn weather_nineteen_ticks_and_debuff_outlives_cloud() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    for (id, pos) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 110., y: 80. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = pos;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        u.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "moving_cloud".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 105., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..630 {
        b.advance(vec![], 1. / 60.);
    }
    let u = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(u.dynamic.health, before - 19. * 45.);
    assert!(
        (u.effective().healing_taken_multiplier - 0.4).abs() < 1e-8,
        "reduction remains after cloud expires"
    );
    for _ in 0..240 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        (b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .healing_taken_multiplier
            - 1.)
            .abs()
            < 1e-8
    );
}
#[test]
fn weather_motion_uses_nearest_but_damage_keeps_its_lock() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, pos) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 150., y: 75. }),
        (3, Point { x: 30., y: 20. }),
        (4, Point { x: 155., y: 85. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = pos;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        u.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "moving_cloud".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    let initial = [2, 4].map(|id| b.active[&StateId(id)].unit().unwrap().dynamic.health);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 140., y: 80. },
        }],
        1. / 60.,
    );
    let mut locked = None;
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < initial[0] {
            locked = Some(2);
            break;
        }
        if b.active[&StateId(4)].unit().unwrap().dynamic.health < initial[1] {
            locked = Some(4);
            break;
        }
    }
    let lock = locked.expect("first weather strike");
    let other = if lock == 2 { 4 } else { 2 };
    let cloud = b
        .active
        .iter()
        .find(|(_, s)| s.effect_context().is_some_and(|c| c.kind == "moving_cloud"))
        .map(|(id, _)| *id)
        .unwrap();
    let old = b.active[&cloud].moving_visual().unwrap().0;
    b.active
        .get_mut(&StateId(lock))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point {
        x: old.x + 15.,
        y: 80.,
    };
    b.active
        .get_mut(&StateId(other))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point {
        x: old.x - 8.,
        y: 80.,
    };
    let before_lock = b.active[&StateId(lock)].unit().unwrap().dynamic.health;
    let before_other = b.active[&StateId(other)].unit().unwrap().dynamic.health;
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        b.active[&cloud].moving_visual().unwrap().0.x < old.x,
        "cloud follows the newly nearest enemy"
    );
    assert!(
        b.active[&StateId(lock)].unit().unwrap().dynamic.health < before_lock,
        "damage stays locked on its original target"
    );
    assert_eq!(
        b.active[&StateId(other)].unit().unwrap().dynamic.health,
        before_other
    );
}
#[test]
fn swell_changes_real_summon_attack_cycle() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 1.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 105.)] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y: 80. };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        u.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
    }
    let (troll, swell) = {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "troll".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        p.data.deck[1].kind = "strengthen_liquid".into();
        p.data.deck[1].level = 18;
        p.data.deck[1].cost = 2.;
        (p.data.deck[0].id, p.data.deck[1].id)
    };
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: troll,
                target: Point { x: 80., y: 80. },
            },
            Input::Cast {
                player: 1,
                card_id: swell,
                target: Point { x: 80., y: 80. },
            },
        ],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let id = b
        .active
        .iter()
        .find(|(_, s)| s.effect_context().is_some_and(|c| c.kind == "troll") && s.unit().is_some())
        .map(|(id, _)| *id)
        .unwrap();
    let mut hits = Vec::new();
    for _ in 0..600 {
        b.advance(vec![], 1. / 60.);
        if let Some(e)=b.events.iter().find(|e|matches!(&e.event,crate::cards::CardEvent::DamageResolved{source:Some(source),target,before,after,..} if *source==id&&*target==StateId(2)&&after<before)&&hits.last()!=Some(&e.tick)){hits.push(e.tick);}
        if hits.len() == 2 {
            break;
        }
    }
    assert_eq!(hits.len(), 2, "buffed troll commits two actual attacks");
    let interval = (hits[1] - hits[0]) as f64 / 60.;
    assert!(
        (interval - (0.1 + 4.3 / 1.4)).abs() < 2. / 60.,
        "dynamic attack interval {interval}"
    );
}
#[test]
fn swell_auto_targets_friendly_summoned_structure() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let (bottle, swell) = {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x: 40., y: 50. };
        p.data.deck[0].kind = "accelerating_bottle".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        p.data.deck[1].kind = "strengthen_liquid".into();
        p.data.deck[1].level = 18;
        p.data.deck[1].cost = 2.;
        (p.data.deck[0].id, p.data.deck[1].id)
    };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: bottle,
            target: Point { x: 65., y: 50. },
        }],
        1. / 60.,
    );
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let bottle_position = b
        .active
        .values()
        .find(|s| {
            s.effect_context()
                .is_some_and(|c| c.kind == "accelerating_bottle")
                && s.unit().is_some()
        })
        .unwrap()
        .unit()
        .unwrap()
        .dynamic
        .position;
    b.advance_inputs(
        vec![Input::AutoCard {
            player: 1,
            card_id: swell,
        }],
        1. / 60.,
    );
    let event = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(ctx, _)
                if ctx.instance_id == Some(swell) =>
            {
                Some(ctx)
            }
            _ => None,
        })
        .expect("auto spell is accepted");
    assert_eq!(
        event.target, bottle_position,
        "summoned structure is a legal strategy-9 target"
    );
}
#[test]
fn swell_overlapping_areas_refresh_without_stacking_and_keep_independent_expiry() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    cfg.mana_regen_interval = 1e12;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, pos) in [
        (1, Point { x: 55., y: 65. }),
        (2, Point { x: 90., y: 65. }),
        (3, Point { x: 75., y: 95. }),
        (4, Point { x: 180., y: 140. }),
    ] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = pos;
    }
    let u = b.active.get_mut(&StateId(1)).unwrap().unit_mut().unwrap();
    u.modifiers
        .register(StateId(999), 0, Modifier::MoveSpeed(1.1), false);
    u.modifiers
        .register(StateId(999), 1, Modifier::AttackSpeed(1.2), false);
    let mut inputs = Vec::new();
    for id in [1, 3] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "strengthen_liquid".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 2.;
        inputs.push(Input::Cast {
            player: id as usize,
            card_id: p.data.deck[0].id,
            target: Point { x: 70., y: 80. },
        });
    }
    b.advance_inputs(inputs, 1. / 60.);
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    let unit = b.active[&StateId(1)].unit().unwrap();
    assert!((unit.effective().move_speed_multiplier - 1.43).abs() < 1e-8);
    assert!((unit.effective().attack_speed_multiplier - 1.6).abs() < 1e-8);
    assert_eq!(unit.hit_radius, 5.);
    assert!(
        (b.active[&StateId(1)]
            .effective_collision_profile(b.config.collision)
            .unwrap()
            .radius
            - 6.)
            .abs()
            < 1e-8
    );
    assert_eq!(
        b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .attack_speed_multiplier,
        1.,
        "enemies do not receive the friendly buff"
    );
    assert!(
        (b.active[&StateId(3)]
            .unit()
            .unwrap()
            .effective()
            .attack_speed_multiplier
            - 1.4)
            .abs()
            < 1e-8
    );
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 30., y: 140. };
    for _ in 0..550 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(3)]
            .unit()
            .unwrap()
            .effective()
            .attack_speed_multiplier,
        1.,
        "leaving expires this unit's own buff"
    );
    assert!(
        (b.active[&StateId(1)]
            .unit()
            .unwrap()
            .effective()
            .attack_speed_multiplier
            - 1.6)
            .abs()
            < 1e-8,
        "the other unit still has the buff"
    );
    for _ in 0..600 {
        b.advance(vec![], 1. / 60.);
    }
    let unit = b.active[&StateId(1)].unit().unwrap();
    assert!((unit.effective().move_speed_multiplier - 1.1).abs() < 1e-8);
    assert!((unit.effective().attack_speed_multiplier - 1.2).abs() < 1e-8);
    assert!(
        (b.active[&StateId(1)]
            .effective_collision_profile(b.config.collision)
            .unwrap()
            .radius
            - 5.)
            .abs()
            < 1e-8
    );
}
#[test]
fn inflate_control_immunity_does_not_block_damage() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 110.)] {
        let unit = battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(998), 0, Modifier::ControlImmune, false);
    let player = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "local_control".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 3.;
    let card = player.data.deck[0].id;
    let health = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 110., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..100 {
        battle.advance(vec![], 1. / 60.);
    }
    let target = battle.active[&StateId(2)].unit().unwrap();
    assert_eq!(target.dynamic.health, health - 152.);
    assert!(!target.effective().block_move && !target.effective().block_cast);
}
#[test]
fn inflate_damage_and_control_keep_original_height_and_separate_durations() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    cfg.card_definitions
        .get_mut("troll")
        .unwrap()
        .parameters
        .insert("spawn_windup".into(), 100.);
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, position) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 110., y: 80. }),
        (3, Point { x: 30., y: 20. }),
        (4, Point { x: 118., y: 90. }),
    ] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = position;
    }
    b.active
        .get_mut(&StateId(4))
        .unwrap()
        .unit_mut()
        .unwrap()
        .height = Height::Air;
    let troll_card = {
        let p = b
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "troll".into();
        p.data.deck[0].cost = 5.;
        p.data.deck[0].level = 18;
        p.data.deck[0].id
    };
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: troll_card,
            target: Point { x: 120., y: 65. },
        }],
        1. / 60.,
    );
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let troll = b
        .active
        .iter()
        .find(|(_, s)| s.effect_context().is_some_and(|c| c.kind == "troll") && s.unit().is_some())
        .map(|(id, _)| *id)
        .unwrap();
    let before2 = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let before4 = b.active[&StateId(4)].unit().unwrap().dynamic.health;
    let card = {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "local_control".into();
        p.data.deck[0].cost = 3.;
        p.data.deck[0].level = 18;
        p.data.deck[0].id
    };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 115., y: 80. },
        }],
        1. / 60.,
    );
    let mut impact = false;
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(2)].unit().unwrap().effective().block_cast {
            impact = true;
            break;
        }
    }
    assert!(impact);
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        before2 - 152.
    );
    assert_eq!(
        b.active[&StateId(4)].unit().unwrap().dynamic.health,
        before4 - 152.
    );
    assert_eq!(
        b.active[&troll].unit().unwrap().dynamic.health,
        1014. - 152.
    );
    assert_eq!(b.active[&troll].unit().unwrap().height, Height::Ground);
    assert_eq!(b.active[&StateId(4)].unit().unwrap().height, Height::Air);
    assert!(b.active[&troll].unit().unwrap().effective().block_move);
    for _ in 0..170 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        !b.active[&StateId(2)].unit().unwrap().effective().block_cast,
        "wizard control ends at 2.64s"
    );
    assert!(
        b.active[&troll].unit().unwrap().effective().block_cast,
        "non-wizard remains controlled for 4.4s"
    );
    for _ in 0..105 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active[&troll].unit().unwrap().effective().block_cast);
    assert_eq!(b.active[&troll].unit().unwrap().height, Height::Ground);
    assert_eq!(b.active[&StateId(4)].unit().unwrap().height, Height::Air);
}
#[test]
fn memory_bottle_independent_effect_cannot_restore_owner_resources() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 1.;
    cfg.mana_regen_interval = 1e12;
    cfg.move_regen_intervals = vec![1e12];
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .move_cards = 3;
    let definition = &b.config.card_definitions["accelerating_bottle"];
    let mut values = definition.parameters.clone();
    values.extend(definition.levels[&18].clone());
    values.insert("__player_mana_before".into(), 9.);
    values.insert("__player_moves_before".into(), 20.);
    let context = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "accelerating_bottle".into(),
        played_kind: String::new(),
        instance_id: None,
        target_unit: None,
        effect_id: "accelerating_bottle".into(),
        values,
        level: 18,
        source: StateId(1),
        owner: 1,
        team: Team::A,
        target: Point { x: 60., y: 80. },
        origin: Some(Point { x: 50., y: 80. }),
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    b.enqueue(crate::cards::execute(context).unwrap());
    for _ in 0..205 {
        b.advance(vec![], 0.05);
    }
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!((p.data.mana - 1.).abs() < 1e-8);
    assert_eq!(p.data.move_cards, 3);
}
#[test]
fn memory_bottle_records_pre_payment_rejects_duplicate_and_restores_only_when_alive() {
    for (destroyed, excess) in [(false, false), (true, false), (false, true)] {
        let mut cfg = BattleConfig::default();
        cfg.mana_initial = 15.;
        cfg.mana_max = 20.;
        cfg.mana_regen_interval = 1e12;
        cfg.move_regen_intervals = vec![1e12];
        cfg.player_attack_range = 1.;
        let loadout = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        let (first, second) = {
            let p = b
                .active
                .get_mut(&StateId(1))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            p.data.move_cards = 20;
            for card in p.data.deck.iter_mut().take(2) {
                card.kind = "accelerating_bottle".into();
                card.level = 18;
                card.cost = 5.;
            }
            (p.data.deck[0].id, p.data.deck[1].id)
        };
        b.advance_inputs(
            vec![
                Input::Cast {
                    player: 1,
                    card_id: first,
                    target: Point { x: 60., y: 80. },
                },
                Input::Cast {
                    player: 1,
                    card_id: second,
                    target: Point { x: 60., y: 90. },
                },
            ],
            0.01,
        );
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!(
            (p.data.mana - 10.).abs() < 1e-8,
            "duplicate is rejected before payment"
        );
        assert!(
            p.data.deck.iter().take(4).any(|c| c.id == second),
            "rejected instance is not rotated"
        );
        for _ in 0..3 {
            b.advance(vec![], 0.05);
        }
        let bottle = b
            .active
            .iter()
            .find(|(_, s)| {
                s.effect_context()
                    .is_some_and(|c| c.kind == "accelerating_bottle")
                    && s.unit().is_some()
            })
            .map(|(id, _)| *id)
            .unwrap();
        assert_eq!(b.active[&bottle].unit().unwrap().base.max_health, 364.);
        if destroyed {
            b.active
                .get_mut(&bottle)
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .health = 0.;
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.mana = if excess { 16. } else { 1. };
        p.data.move_cards = if excess { 25 } else { 3 };
        for _ in 0..205 {
            b.advance(vec![], 0.05);
        }
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        if destroyed {
            assert!((p.data.mana - 1.).abs() < 1e-8);
            assert_eq!(p.data.move_cards, 3);
        } else if excess {
            assert!((p.data.mana - 16.).abs() < 1e-8);
            assert_eq!(p.data.move_cards, 25);
        } else {
            assert!((p.data.mana - 15.).abs() < 1e-8);
            assert_eq!(p.data.move_cards, 20);
        }
    }
}
#[test]
fn firework_box_five_shots_then_delayed_finale_and_exit() {
    for (speed, expected_delay) in [(1., 4.3), (1.4, 3.5)] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.player_max_health = 5000.;
        cfg.player_attack_range = 1.;
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 50.), (2, 110.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x, y: 80. };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
            unit.modifiers
                .register(StateId(999), 1, Modifier::BlockMove, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "firework_shooter".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 80., y: 80. },
            }],
            1. / 60.,
        );
        for _ in 0..4 {
            b.advance(vec![], 1. / 60.);
        }
        let box_id = b
            .active
            .iter()
            .find(|(_, s)| {
                s.effect_context()
                    .is_some_and(|c| c.kind == "firework_shooter")
                    && s.unit().is_some()
            })
            .map(|(id, _)| *id)
            .unwrap();
        b.active
            .get_mut(&box_id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(998), 0, Modifier::AttackSpeed(speed), false);
        let mut hits = Vec::new();
        for _ in 0..1200 {
            b.advance(vec![], 1. / 60.);
            for e in &b.events {
                if let crate::cards::CardEvent::DamageResolved {
                    source: Some(source),
                    target,
                    before,
                    after,
                    ..
                } = &e.event
                {
                    if *source == box_id
                        && *target == StateId(2)
                        && after < before
                        && !hits.iter().any(|(tick, _)| *tick == e.tick)
                    {
                        hits.push((e.tick, before - after));
                    }
                }
            }
            if hits.len() >= 6 {
                break;
            }
        }
        assert_eq!(
            hits.iter().map(|(_, d)| *d).collect::<Vec<_>>(),
            vec![114., 114., 114., 114., 114., 342.]
        );
        assert!(
            ((hits[5].0 - hits[4].0) as f64 / 60. - expected_delay).abs() < 0.15,
            "finale delay: {hits:?}"
        );
        assert!(
            !b.active.contains_key(&box_id),
            "box exits after its final shot"
        );
    }
}
#[test]
fn fire_crab_shell_and_directional_cone_use_authoritative_damage() {
    struct Hit(StateId);
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: self.0,
                    operation: Modification::Damage {
                        amount: 100.,
                        source: None,
                    },
                }],
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, point) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 180., y: 140. }),
        (3, Point { x: 30., y: 20. }),
        (4, Point { x: 170., y: 130. }),
    ] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = point;
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        unit.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "self_protecting_crab".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let crab = b
        .active
        .iter()
        .find(|(_, s)| {
            s.effect_context()
                .is_some_and(|c| c.kind == "self_protecting_crab")
                && s.unit().is_some()
        })
        .map(|(id, _)| *id)
        .unwrap();
    b.enqueue(Box::new(Hit(crab)));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&crab].unit().unwrap().dynamic.health, 758. - 42.);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 110., y: 80. };
    b.active
        .get_mut(&StateId(4))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 120. };
    let before2 = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let before4 = b.active[&StateId(4)].unit().unwrap().dynamic.health;
    for _ in 0..155 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health < before2,
        "enemy in cone is burned"
    );
    assert_eq!(
        b.active[&StateId(4)].unit().unwrap().dynamic.health,
        before4,
        "enemy outside cone is not burned"
    );
    b.active
        .get_mut(&StateId(4))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 112., y: 85. };
    let first = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let second = b.active[&StateId(4)].unit().unwrap().dynamic.health;
    for _ in 0..50 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active[&StateId(2)].unit().unwrap().dynamic.health < first);
    assert!(
        b.active[&StateId(4)].unit().unwrap().dynamic.health < second,
        "one cone affects multiple enemies"
    );
    let hp = b.active[&crab].unit().unwrap().dynamic.health;
    b.enqueue(Box::new(Hit(crab)));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&crab].unit().unwrap().dynamic.health,
        hp - 100.,
        "open shell no longer reduces damage"
    );
    for (id, position) in [
        (2, Point { x: 180., y: 140. }),
        (4, Point { x: 170., y: 130. }),
    ] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = position;
    }
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let hp = b.active[&crab].unit().unwrap().dynamic.health;
    b.enqueue(Box::new(Hit(crab)));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&crab].unit().unwrap().dynamic.health,
        hp - 42.,
        "shell closes again after enemies leave"
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 110., y: 80. };
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let modifier_owner = StateId(997);
    b.active
        .get_mut(&crab)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(modifier_owner, 0, Modifier::BlockAttack, true);
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let hp = b.active[&crab].unit().unwrap().dynamic.health;
    let enemy_hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.enqueue(Box::new(Hit(crab)));
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&crab].unit().unwrap().dynamic.health,
        hp - 42.,
        "control closes the shell"
    );
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        enemy_hp,
        "controlled crab does not attack"
    );
    b.active
        .get_mut(&crab)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove(modifier_owner, 0);
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let hp = b.active[&crab].unit().unwrap().dynamic.health;
    b.enqueue(Box::new(Hit(crab)));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&crab].unit().unwrap().dynamic.health,
        hp - 100.,
        "shell reopens after control ends"
    );
}
#[test]
fn fire_crab_attack_timing_and_stationary_behavior_at_multiple_rates() {
    for hz in [20, 30, 60] {
        for speed in [1.0, 1.4] {
            let mut cfg = test_config();
            cfg.mana_initial = 10.;
            cfg.player_max_health = 5000.;
            cfg.player_attack_range = 1.;
            let mut b = Battle::new(cfg);
            for (id, x) in [(1, 50.), (2, 110.)] {
                let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
                unit.dynamic.position = Point { x, y: 80. };
                unit.modifiers
                    .register(StateId(999), 0, Modifier::BlockAttack, false);
                unit.modifiers
                    .register(StateId(999), 1, Modifier::BlockMove, false);
            }
            let p = b
                .active
                .get_mut(&StateId(1))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            p.data.deck[0].kind = "self_protecting_crab".into();
            p.data.deck[0].level = 18;
            p.data.deck[0].cost = 5.;
            let card = p.data.deck[0].id;
            let dt = 1. / hz as f64;
            b.advance_inputs(
                vec![Input::Cast {
                    player: 1,
                    card_id: card,
                    target: Point { x: 80., y: 80. },
                }],
                dt,
            );
            for _ in 0..4 {
                b.advance(vec![], dt);
            }
            let crab = b
                .active
                .iter()
                .find(|(_, s)| {
                    s.effect_context()
                        .is_some_and(|c| c.kind == "self_protecting_crab")
                        && s.unit().is_some()
                })
                .map(|(id, _)| *id)
                .unwrap();
            b.active
                .get_mut(&crab)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(998), 0, Modifier::AttackSpeed(speed), false);
            let origin = b.active[&crab].unit().unwrap().dynamic.position;
            let mut hits = Vec::new();
            for _ in 0..hz * 6 {
                b.advance(vec![], dt);
                for e in &b.events {
                    if let crate::cards::CardEvent::DamageResolved {
                        source: Some(source),
                        target,
                        before,
                        after,
                        ..
                    } = &e.event
                    {
                        if *source == crab
                            && *target == StateId(2)
                            && after < before
                            && !hits.contains(&e.tick)
                        {
                            hits.push(e.tick);
                        }
                    }
                }
                if hits.len() >= 4 {
                    break;
                }
            }
            assert!(hits.len() >= 4, "{hz} Hz, speed {speed}: {hits:?}");
            for pair in hits.windows(2) {
                let interval = (pair[1] - pair[0]) as f64 / hz as f64;
                assert!(
                    (interval - 0.6 / speed).abs() <= 2. / hz as f64,
                    "{hz} Hz, speed {speed}: {hits:?}"
                );
            }
            assert_eq!(b.active[&crab].unit().unwrap().dynamic.position, origin);
        }
    }
}
#[test]
fn pixies_real_cast_formation_air_and_damage_classes() {
    struct Hit {
        target: StateId,
        basic: bool,
    }
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn is_basic_attack_effect(&self) -> bool {
            self.basic
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: self.target,
                    operation: Modification::Damage {
                        amount: 100.,
                        source: Some(StateId(2)),
                    },
                }],
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 180.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        unit.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "biting_flies".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        0.01,
    );
    for _ in 0..5 {
        b.advance(vec![], 0.01);
    }
    let pixies: Vec<_> = b
        .active
        .iter()
        .filter_map(|(id, s)| {
            (s.effect_context().is_some_and(|c| c.kind == "biting_flies") && s.unit().is_some())
                .then_some(*id)
        })
        .collect();
    assert_eq!(pixies.len(), 3);
    let mut positions = Vec::new();
    for id in &pixies {
        let unit = b.active[id].unit().unwrap();
        assert_eq!(unit.height, Height::Air);
        assert_eq!(unit.base.max_health, 122.);
        assert_eq!(unit.base.attack_damage, 40.);
        positions.push((
            unit.dynamic.position.x.round() as i32,
            unit.dynamic.position.y.round() as i32,
        ));
    }
    positions.sort();
    assert_eq!(positions, vec![(70, 65), (70, 95), (80, 80)]);
    let target_position = b.active[&pixies[0]].unit().unwrap().dynamic.position;
    let mut normal_shot = crate::projectile::Projectile::tracking_with_damage(
        &b.config,
        target_position,
        target_position,
        pixies[0],
        Team::B,
        Some(StateId(2)),
        1.,
        Grade(2),
        100.,
        0.,
    );
    normal_shot.interception = crate::projectile::Interception::None;
    b.enqueue(Box::new(normal_shot));
    b.enqueue(Box::new(Hit {
        target: pixies[1],
        basic: false,
    }));
    for _ in 0..3 {
        b.advance(vec![], 0.01);
    }
    assert!((b.active[&pixies[0]].unit().unwrap().dynamic.health - 22.).abs() < 1e-8);
    assert!((b.active[&pixies[1]].unit().unwrap().dynamic.health - 77.).abs() < 1e-8);
    let protected_position = b.active[&pixies[1]].unit().unwrap().dynamic.position;
    let owner = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    owner.data.deck[0].kind = "big_shield".into();
    owner.data.deck[0].level = 18;
    owner.data.deck[0].cost = 5.;
    let dome_card = owner.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: dome_card,
            target: protected_position,
        }],
        0.01,
    );
    for _ in 0..100 {
        if b.active.values().any(|s| s.barrier().is_some()) {
            break;
        }
        b.advance(vec![], 0.01);
    }
    let (barrier_id, barrier_hp) = b
        .active
        .iter()
        .find_map(|(&id, s)| s.barrier().map(|v| (id, v.3)))
        .expect("dome spawned");
    b.enqueue(Box::new(Hit {
        target: pixies[1],
        basic: false,
    }));
    for _ in 0..3 {
        b.advance(vec![], 0.01);
    }
    let barrier_after = b.active[&barrier_id].barrier().unwrap().3;
    assert!(
        (barrier_after - (barrier_hp - 100.)).abs() < 1e-8,
        "pixie defense must not reduce damage redirected to dome"
    );
    assert!((b.active[&pixies[1]].unit().unwrap().dynamic.health - 77.).abs() < 1e-8);
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.dynamic.position = Point { x: 100., y: 80. };
    let before_ground = enemy.dynamic.health;
    for _ in 0..400 {
        b.advance(vec![], 0.01);
    }
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    assert!(
        enemy.dynamic.health < before_ground,
        "pixies attack ground targets"
    );
    let before_air = enemy.dynamic.health;
    enemy.height = Height::Air;
    for _ in 0..300 {
        b.advance(vec![], 0.01);
    }
    assert!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health < before_air,
        "pixies attack air targets"
    );
}
#[test]
fn pixies_attack_lifecycle_respects_speed_and_tick_rates() {
    for hz in [20, 30, 60] {
        for speed in [1., 1.4] {
            let mut cfg = test_config();
            cfg.player_max_health = 5000.;
            cfg.player_attack_range = 1.;
            cfg.mana_initial = 10.;
            let mut b = Battle::new(cfg);
            for (id, x) in [(1, 50.), (2, 100.)] {
                let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
                unit.dynamic.position = Point { x, y: 80. };
                unit.modifiers
                    .register(StateId(999), 0, Modifier::BlockAttack, false);
                unit.modifiers
                    .register(StateId(999), 1, Modifier::BlockMove, false);
            }
            let p = b
                .active
                .get_mut(&StateId(1))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            p.data.deck[0].kind = "biting_flies".into();
            p.data.deck[0].level = 18;
            p.data.deck[0].cost = 3.;
            let card = p.data.deck[0].id;
            let dt = 1. / hz as f64;
            b.advance_inputs(
                vec![Input::Cast {
                    player: 1,
                    card_id: card,
                    target: Point { x: 80., y: 80. },
                }],
                dt,
            );
            for _ in 0..4 {
                b.advance(vec![], dt);
            }
            let pixies: Vec<_> = b
                .active
                .iter()
                .filter_map(|(id, s)| {
                    (s.effect_context().is_some_and(|c| c.kind == "biting_flies")
                        && s.unit().is_some())
                    .then_some(*id)
                })
                .collect();
            assert_eq!(pixies.len(), 3);
            for id in &pixies {
                b.active
                    .get_mut(id)
                    .unwrap()
                    .unit_mut()
                    .unwrap()
                    .modifiers
                    .register(StateId(998), 0, Modifier::AttackSpeed(speed), false);
            }
            let mut hits = Vec::new();
            for _ in 0..hz * 12 {
                b.advance(vec![], dt);
                for e in &b.events {
                    if let crate::cards::CardEvent::DamageResolved {
                        source: Some(source),
                        target,
                        before,
                        after,
                        ..
                    } = &e.event
                    {
                        if *source == pixies[0]
                            && *target == StateId(2)
                            && after < before
                            && !hits.contains(&e.tick)
                        {
                            hits.push(e.tick);
                        }
                    }
                }
                if hits.len() >= 3 {
                    break;
                }
            }
            assert!(hits.len() >= 3, "{hz} Hz, speed {speed}: {hits:?}");
            for pair in hits.windows(2) {
                let interval = (pair[1] - pair[0]) as f64 / hz as f64;
                let expected = 1.25 + 1.05 / speed;
                assert!(
                    (interval - expected).abs() <= 2. / hz as f64,
                    "{hz} Hz, speed {speed}: {hits:?}"
                );
            }
        }
    }
}
#[test]
fn pixies_complete_level_table_matches_reference() {
    let cfg = BattleConfig::default();
    let definition = &cfg.card_definitions["biting_flies"];
    let hp = [
        38., 41., 44., 47., 50., 54., 58., 62., 66., 70., 75., 81., 86., 93., 99., 106., 114.,
        122., 130., 139., 149.,
    ];
    let damage = [
        13., 14., 14., 15., 16., 17., 18., 20., 22., 23., 25., 26., 28., 30., 33., 35., 38., 40.,
        43., 46., 50.,
    ];
    for (i, (&health, &attack)) in hp.iter().zip(damage.iter()).enumerate() {
        let values = definition.effect_level_values((i + 1) as u32).unwrap();
        assert_eq!(values["max_hp"], health);
        assert_eq!(values["damage"], attack);
    }
}
#[test]
fn freeze_real_cast_wizard_slow_expires_before_zone_and_stun() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 100.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "freezing_zone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 180., y: 80. },
        }],
        0.01,
    );
    for _ in 0..200 {
        b.advance(vec![], 0.01);
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < 5000. {
            break;
        }
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4924.);
    for _ in 0..5 {
        b.advance(vec![], 0.01);
    }
    assert!(
        (b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier
            - 0.3)
            .abs()
            < 1e-9
    );
    for _ in 0..195 {
        b.advance(vec![], 0.01);
    }
    assert_eq!(
        b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier,
        1.
    );
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4924.);
    assert!(b
        .snapshot()
        .area_visuals
        .iter()
        .any(|a| a.visual == "freeze_area"));
    for _ in 0..150 {
        b.advance(vec![], 0.01);
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < 4924. {
            break;
        }
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4622.);
    for _ in 0..4 {
        b.advance(vec![], 0.01);
    }
    assert!(b.active[&StateId(2)].unit().unwrap().effective().block_cast);
    for _ in 0..185 {
        b.advance(vec![], 0.01);
    }
    assert!(!b.active[&StateId(2)].unit().unwrap().effective().block_cast);
}
#[test]
fn freeze_and_inflate_preserve_existing_move_during_windup() {
    for kind in ["freezing_zone", "local_control"] {
        let mut cfg = test_config();
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x: 30., y: 80. };
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        let card_id = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Move(Command {
                player: 1,
                target: Point { x: 90., y: 80. },
            })],
            1. / 60.,
        );
        let before = b.active[&StateId(1)].unit().unwrap().dynamic.position.x;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id,
                target: Point { x: 150., y: 80. },
            }],
            1. / 60.,
        );
        for _ in 0..10 {
            b.advance(vec![], 1. / 60.);
        }
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!(p.data.casting.is_some(), "{kind} should remain in windup");
        assert!(
            p.unit.dynamic.position.x > before + 1.,
            "{kind} must not stop ongoing movement"
        );
    }
}
#[test]
fn freeze_reentering_ice_reapplies_slow() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 100.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "freezing_zone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 180., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier
            < 1.
        {
            break;
        }
    }
    assert!(
        b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier
            < 1.
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 170., y: 140. };
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier,
        1.
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 100., y: 80. };
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier
            < 1.
    );
}
#[test]
fn freeze_single_and_duo_tables_are_distinct_and_exact() {
    let cfg = BattleConfig::default();
    let solo = [
        (26, 110),
        (29, 118),
        (31, 126),
        (34, 134),
        (36, 144),
        (38, 154),
        (41, 164),
        (43, 176),
        (47, 188),
        (50, 202),
        (54, 216),
        (58, 232),
        (61, 247),
        (66, 264),
        (71, 282),
        (76, 302),
        (80, 324),
        (86, 347),
        (92, 371),
    ];
    let duo = [
        (23, 99),
        (26, 106),
        (28, 113),
        (31, 121),
        (32, 130),
        (34, 139),
        (37, 148),
        (39, 158),
        (42, 169),
        (45, 182),
        (49, 194),
        (52, 209),
        (55, 222),
        (59, 238),
        (64, 254),
        (68, 272),
        (72, 292),
        (77, 312),
        (83, 334),
    ];
    for (index, ((a, b), (c, d))) in solo.into_iter().zip(duo).enumerate() {
        let level = (index + 3) as u32;
        let base = cfg.card_definitions["freezing_zone"]
            .effect_level_values(level)
            .unwrap();
        let override_values = &cfg.duo.card_level_overrides["freezing_zone"][&level];
        assert_eq!(
            (base["initial_damage"], base["burst_damage"]),
            (a as f64, b as f64)
        );
        assert_eq!(
            (
                override_values["initial_damage"],
                override_values["burst_damage"]
            ),
            (c as f64, d as f64)
        );
    }
    let solo22 = cfg.card_definitions["freezing_zone"]
        .effect_level_values(22)
        .unwrap();
    assert_eq!(
        (solo22["initial_damage"], solo22["burst_damage"]),
        (98., 397.)
    );
    let mut duo_cfg = cfg.clone();
    duo_cfg.active_card_level_overrides = cfg.duo.card_level_overrides.clone();
    let duo22 = duo_cfg.card_level_overrides("freezing_zone", 22).unwrap();
    assert_eq!(
        (duo22["initial_damage"], duo22["burst_damage"]),
        (89., 357.)
    );
    assert!(duo_cfg
        .card_level_overrides("freezing_zone", u32::MAX)
        .is_none());
}
#[test]
fn freeze_duo_pierces_ground_targets_and_uses_duo_damage() {
    for (airborne, level, damage) in [(false, 18, 68.), (true, 18, 68.), (false, 22, 89.)] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        let loadout = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        for (id, position) in [
            (1, Point { x: 40., y: 80. }),
            (2, Point { x: 80., y: 80. }),
            (3, Point { x: 40., y: 20. }),
            (4, Point { x: 130., y: 80. }),
        ] {
            let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            u.dynamic.position = position;
            u.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        if airborne {
            b.active
                .get_mut(&StateId(4))
                .unwrap()
                .unit_mut()
                .unwrap()
                .height = Height::Air;
        }
        let before2 = b.active[&StateId(2)].unit().unwrap().dynamic.health;
        let before4 = b.active[&StateId(4)].unit().unwrap().dynamic.health;
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "freezing_zone".into();
        p.data.deck[0].level = level;
        p.data.deck[0].cost = 5.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 200., y: 80. },
            }],
            0.01,
        );
        for _ in 0..200 {
            b.advance(vec![], 0.01);
        }
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            before2 - damage
        );
        assert_eq!(
            b.active[&StateId(4)].unit().unwrap().dynamic.health,
            before4 - if airborne { 0. } else { damage }
        );
    }
}
#[test]
fn freeze_pierces_only_first_eight_units() {
    struct Dummy(Unit);
    impl State for Dummy {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn collision_profile(
            &self,
            _: crate::collision::Parameters,
        ) -> Option<crate::collision::Profile> {
            None
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome::default()
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 10., y: 80. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 180., y: 130. };
    let base = b.active[&StateId(1)].unit().unwrap().base;
    let mut targets = Vec::new();
    for i in 0..9 {
        targets.push(b.insert_initial(Box::new(Dummy(Unit {
            base,
            dynamic: UnitDynamic {
                position: Point {
                    x: 40. + i as f64 * 12.,
                    y: 80.,
                },
                facing: 0.,
                health: 5000.,
            },
            modifiers: Modifiers::default(),
            team: Team::B,
            kind: UnitKind::Animal,
            height: Height::Ground,
            hit_radius: 1.,
        }))));
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "freezing_zone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 180., y: 80. },
        }],
        0.01,
    );
    for _ in 0..200 {
        b.advance(vec![], 0.01);
    }
    for (i, id) in targets.iter().enumerate() {
        assert_eq!(
            b.active[id].unit().unwrap().dynamic.health,
            if i < 8 { 4924. } else { 5000. },
            "target {i}"
        );
    }
    assert!(
        (b.active[&targets[0]]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier
            - 0.3)
            .abs()
            < 1e-9
    );
    for _ in 0..250 {
        b.advance(vec![], 0.01);
    }
    assert!(
        b.active[&targets[0]].unit().unwrap().effective().block_cast,
        "non-player is stunned after ice breaks"
    );
    for _ in 0..310 {
        b.advance(vec![], 0.01);
    }
    assert!(
        !b.active[&targets[0]].unit().unwrap().effective().block_cast,
        "non-player stun expires"
    );
}
#[test]
fn freeze_auto_ignores_closer_airborne_enemy() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, position) in [
        (1, Point { x: 40., y: 80. }),
        (2, Point { x: 75., y: 80. }),
        (3, Point { x: 40., y: 20. }),
        (4, Point { x: 130., y: 100. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = position;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .height = Height::Air;
    let before = b.active[&StateId(4)].unit().unwrap().dynamic.health;
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "freezing_zone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::AutoCard {
            player: 1,
            card_id: card,
        }],
        0.01,
    );
    for _ in 0..200 {
        b.advance(vec![], 0.01);
    }
    assert_eq!(
        b.active[&StateId(4)].unit().unwrap().dynamic.health,
        before - 68.
    );
}
#[test]
fn freeze_wizard_timing_is_consistent_at_supported_tick_rates() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.player_max_health = 5000.;
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 40.), (2, 100.)] {
            b.active
                .get_mut(&StateId(id))
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position = Point { x, y: 80. };
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "freezing_zone".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        let card = p.data.deck[0].id;
        let dt = 1. / hz as f64;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 180., y: 80. },
            }],
            dt,
        );
        let (mut start, mut end, mut burst) = (None, None, None);
        for _ in 0..hz * 6 {
            b.advance(vec![], dt);
            let unit = b.active[&StateId(2)].unit().unwrap();
            if unit.effective().move_speed_multiplier < 1. && start.is_none() {
                start = Some(b.elapsed);
            }
            if start.is_some() && unit.effective().move_speed_multiplier == 1. && end.is_none() {
                end = Some(b.elapsed);
            }
            if unit.dynamic.health <= 4622. {
                burst = Some(b.elapsed);
                break;
            }
        }
        let (start, end, burst) = (start.unwrap(), end.unwrap(), burst.unwrap());
        assert!(
            (end - start - 1.86).abs() <= 2. * dt,
            "{hz} Hz slow {start}..{end}"
        );
        assert!(
            (burst - start - 3.1).abs() <= 2. * dt,
            "{hz} Hz zone {start}..{burst}"
        );
    }
}
#[test]
fn freeze_distinct_ice_zones_each_deal_burst_damage() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, position) in [
        (1, Point { x: 40., y: 80. }),
        (2, Point { x: 140., y: 80. }),
        (3, Point { x: 40., y: 20. }),
        (4, Point { x: 170., y: 80. }),
    ] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = position;
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        unit.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
    }
    let before2 = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let before4 = b.active[&StateId(4)].unit().unwrap().dynamic.health;
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "freezing_zone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 180., y: 80. },
        }],
        0.01,
    );
    let mut ice_centers = Vec::new();
    for _ in 0..500 {
        b.advance(vec![], 0.01);
        for area in &b.snapshot().area_visuals {
            if area.visual == "freeze_area" && !ice_centers.contains(&area.center) {
                ice_centers.push(area.center);
            }
        }
    }
    assert_eq!(ice_centers.len(), 2);
    assert!((ice_centers[0].x - 121.).abs() < 0.01, "{ice_centers:?}");
    assert!((ice_centers[1].x - 151.).abs() < 0.01, "{ice_centers:?}");
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        before2 - 68. - 272. * 2.
    );
    assert_eq!(
        b.active[&StateId(4)].unit().unwrap().dynamic.health,
        before4 - 68. - 272.,
        "centers={ice_centers:?}, pos={:?}",
        b.active[&StateId(4)].unit().unwrap().dynamic.position
    );
}
#[test]
fn freeze_control_immunity_does_not_prevent_damage() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.dynamic.position = Point { x: 100., y: 80. };
    enemy
        .modifiers
        .register(StateId(999), 0, Modifier::ControlImmune, false);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "freezing_zone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 180., y: 80. },
        }],
        0.01,
    );
    for _ in 0..450 {
        b.advance(vec![], 0.01);
        let effective = b.active[&StateId(2)].unit().unwrap().effective();
        assert_eq!(effective.move_speed_multiplier, 1.);
        assert!(!effective.block_cast && !effective.block_move && !effective.block_attack);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000. - 76. - 302.
    );
}
#[test]
fn spider_nest_hatches_after_owned_deaths_and_survives_last_hatch() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "spider_maker".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 65., y: 80. },
        }],
        0.01,
    );
    for _ in 0..5 {
        b.advance(vec![], 0.01);
    }
    let nest = b
        .active
        .iter()
        .find_map(|(&id, s)| {
            (s.effect_context().is_some_and(|c| c.kind == "spider_maker") && s.unit().is_some())
                .then_some(id)
        })
        .unwrap();
    assert_eq!(b.active[&nest].unit().unwrap().dynamic.health, 460.);
    assert!(b.active[&nest].unit().unwrap().effective().control_immune);
    let mut seen = BTreeSet::new();
    let mut last_death_at = None;
    for index in 0..8 {
        let mut spider = None;
        for _ in 0..400 {
            b.advance(vec![], 0.01);
            spider = b.active.iter().find_map(|(&id, s)| {
                (s.unit_visual_name() == Some("巢穴蜘蛛") && !seen.contains(&id)).then_some(id)
            });
            if spider.is_some() {
                break;
            }
        }
        let spider = spider.expect("next owned spider was not hatched");
        if let Some(dead_at) = last_death_at {
            let delay = b.elapsed - dead_at;
            assert!((0.3..=0.35).contains(&delay), "hatch delay: {delay}");
        } else {
            assert!(
                (2.6..=2.7).contains(&b.elapsed),
                "first hatch: {}",
                b.elapsed
            );
        }
        seen.insert(spider);
        let unit = b.active[&spider].unit().unwrap();
        assert_eq!(unit.base.max_health, 252.);
        assert_eq!(unit.base.attack_damage, 63.);
        if index < 7 {
            assert_eq!(
                b.active[&nest].unit().unwrap().dynamic.health,
                460. - 61. * (index + 1) as f64
            );
        }
        if index < 7 {
            last_death_at = Some(b.elapsed);
            b.active
                .get_mut(&spider)
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .health = 0.;
        }
    }
    for _ in 0..3 {
        b.advance(vec![], 0.01);
    }
    assert!(
        !b.active.contains_key(&nest),
        "the final hatch exhausts the nest"
    );
    assert!(
        b.active
            .values()
            .any(|s| s.unit_visual_name() == Some("巢穴蜘蛛")),
        "the last spider is independent of its nest"
    );
}
#[test]
fn spider_nest_death_poison_survives_parent_and_ticks_six_times() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.dynamic.position = Point { x: 180., y: 130. };
    enemy
        .modifiers
        .register(StateId(999), 0, Modifier::BlockMove, false);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "spider_maker".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 90., y: 80. },
        }],
        0.01,
    );
    for _ in 0..280 {
        b.advance(vec![], 0.01);
    }
    let nest = b
        .active
        .iter()
        .find_map(|(&id, s)| (s.unit_visual_name() == Some("蜘蛛窝")).then_some(id))
        .unwrap();
    let spider = b
        .active
        .iter()
        .find_map(|(&id, s)| (s.unit_visual_name() == Some("巢穴蜘蛛")).then_some(id))
        .unwrap();
    b.active
        .get_mut(&spider)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 90., y: 80. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 103., y: 80. };
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.active
        .get_mut(&spider)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.active
        .get_mut(&nest)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    let mut poison_events = BTreeSet::new();
    for _ in 0..650 {
        b.advance(vec![], 0.01);
        for event in &b.events {
            if let crate::cards::CardEvent::BattleOperation {
                context,
                target,
                operation,
            } = &event.event
            {
                if context.kind == "spider_maker"
                    && context.owner == 1
                    && context.source == spider
                    && context.invocation == crate::cards::Invocation::Effect
                    && *target == StateId(2)
                    && *operation == "damage"
                {
                    poison_events.insert(event.tick);
                }
            }
        }
    }
    assert!(!b.active.contains_key(&nest));
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        before - 300.
    );
    assert_eq!(
        poison_events.len(),
        6,
        "each tick retains the original owner and independent spider source"
    );
    assert!(!b
        .snapshot()
        .area_visuals
        .iter()
        .any(|a| a.visual == "nest_poison"));
}
#[test]
fn spider_nests_only_react_to_their_own_spider_deaths() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    for card in p.data.deck.iter_mut().take(2) {
        card.kind = "spider_maker".into();
        card.level = 18;
        card.cost = 5.;
    }
    let (first, second) = (p.data.deck[0].id, p.data.deck[1].id);
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: first,
                target: Point { x: 55., y: 50. },
            },
            Input::Cast {
                player: 1,
                card_id: second,
                target: Point { x: 80., y: 110. },
            },
        ],
        0.01,
    );
    for _ in 0..280 {
        b.advance(vec![], 0.01);
    }
    let nests: Vec<_> = b
        .active
        .iter()
        .filter_map(|(&id, s)| {
            (s.unit_visual_name() == Some("蜘蛛窝"))
                .then_some((id, s.unit().unwrap().dynamic.position))
        })
        .collect();
    assert_eq!(nests.len(), 2);
    let spiders: Vec<_> = b
        .active
        .iter()
        .filter_map(|(&id, s)| {
            (s.unit_visual_name() == Some("巢穴蜘蛛"))
                .then_some((id, s.unit().unwrap().dynamic.position))
        })
        .collect();
    assert_eq!(spiders.len(), 2);
    let first_nest = nests
        .iter()
        .min_by(|a, b| a.1.y.total_cmp(&b.1.y))
        .unwrap()
        .0;
    let second_nest = nests
        .iter()
        .max_by(|a, b| a.1.y.total_cmp(&b.1.y))
        .unwrap()
        .0;
    let first_spider = spiders
        .iter()
        .min_by(|a, b| a.1.y.total_cmp(&b.1.y))
        .unwrap()
        .0;
    b.active
        .get_mut(&first_spider)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    for _ in 0..60 {
        b.advance(vec![], 0.01);
    }
    assert_eq!(b.active[&first_nest].unit().unwrap().dynamic.health, 338.);
    assert_eq!(b.active[&second_nest].unit().unwrap().dynamic.health, 399.);
    assert_eq!(
        b.active
            .values()
            .filter(|s| s.unit_visual_name() == Some("巢穴蜘蛛"))
            .count(),
        2
    );
}
#[test]
fn spider_nest_hatch_timing_across_tick_rates() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.player_max_health = 5000.;
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        let dt = 1. / hz as f64;
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "spider_maker".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 65., y: 80. },
            }],
            dt,
        );
        let mut first = None;
        for _ in 0..hz * 4 {
            b.advance(vec![], dt);
            first = b
                .active
                .iter()
                .find_map(|(&id, s)| (s.unit_visual_name() == Some("巢穴蜘蛛")).then_some(id));
            if first.is_some() {
                break;
            }
        }
        let first = first.unwrap();
        assert!(
            (b.elapsed - 2.6).abs() <= 3. * dt,
            "first hatch at {}",
            b.elapsed
        );
        b.active
            .get_mut(&first)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .health = 0.;
        let killed = b.elapsed;
        let mut second = None;
        for _ in 0..hz * 2 {
            b.advance(vec![], dt);
            second = b.active.iter().find_map(|(&id, s)| {
                (id != first && s.unit_visual_name() == Some("巢穴蜘蛛")).then_some(id)
            });
            if second.is_some() {
                break;
            }
        }
        assert!(second.is_some());
        assert!(
            (b.elapsed - killed - 0.3).abs() <= 3. * dt,
            "next hatch delay {}",
            b.elapsed - killed
        );
    }
}
#[test]
fn spider_nest_level_tables_preserve_independent_values() {
    let cfg = BattleConfig::default();
    let d = &cfg.card_definitions["spider_maker"];
    let spider = [
        (92, 22, 18),
        (98, 24, 19),
        (105, 26, 20),
        (112, 28, 21),
        (120, 30, 23),
        (128, 32, 25),
        (137, 34, 27),
        (147, 36, 29),
        (157, 39, 31),
        (168, 42, 33),
        (180, 45, 35),
        (193, 48, 38),
        (206, 51, 41),
        (220, 55, 44),
        (235, 59, 47),
        (252, 63, 50),
        (270, 67, 54),
        (289, 72, 58),
        (309, 77, 62),
    ];
    let nest = [
        (250, 33),
        (268, 36),
        (286, 38),
        (307, 41),
        (328, 43),
        (351, 47),
        (375, 50),
        (402, 53),
        (430, 57),
        (460, 61),
        (492, 65),
        (527, 70),
        (564, 75),
    ];
    for (i, (hp, attack, poison)) in spider.into_iter().enumerate() {
        let values = d.effect_level_values((i + 3) as u32).unwrap();
        assert_eq!(
            (
                values["spider_hp"],
                values["spider_damage"],
                values["poison_damage"]
            ),
            (hp as f64, attack as f64, poison as f64)
        );
    }
    for (i, (hp, cost)) in nest.into_iter().enumerate() {
        let values = d.effect_level_values((i + 9) as u32).unwrap();
        assert_eq!(
            (values["max_hp"], values["hatch_cost"]),
            (hp as f64, cost as f64)
        );
    }
    let v = d.effect_level_values(22).unwrap();
    assert_eq!(
        (v["spider_hp"], v["spider_damage"], v["poison_damage"]),
        (331., 82., 66.)
    );
}
#[test]
fn instant_displacement_updates_facing_without_restarting_cast() {
    struct Teleport {
        to: Point,
    }
    impl State for Teleport {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: StateId(1),
                    operation: Modification::InstantDisplacement {
                        to: self.to,
                        own_half: true,
                        propagate_owner_move: false,
                    },
                }],
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    for kind in [
        "disarming",
        "forced_puller",
        "local_control",
        "killing_melon",
    ] {
        let mut cfg = test_config();
        cfg.player_max_health = 5000.;
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut b = Battle::new(cfg);
        for (id, pos) in [
            (1, Point { x: 50., y: 80. }),
            (
                2,
                Point {
                    x: 150.,
                    y: if kind == "local_control" { 120. } else { 80. },
                },
            ),
        ] {
            let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            u.dynamic.position = pos;
            u.modifiers
                .register(StateId(999), 0, Modifier::BlockMove, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        let card = p.data.deck[0].id;
        let target = if kind == "local_control" {
            Point { x: 150., y: 120. }
        } else {
            Point { x: 50., y: 150. }
        };
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target,
            }],
            0.01,
        );
        for _ in 0..10 {
            b.advance(vec![], 0.01);
        }
        let before = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .casting
            .as_ref()
            .unwrap()
            .remaining;
        b.enqueue(Box::new(Teleport {
            to: Point { x: 80., y: 80. },
        }));
        for _ in 0..3 {
            b.advance(vec![], 0.01);
        }
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert_eq!(p.unit.dynamic.position, Point { x: 80., y: 80. });
        assert!(p.unit.dynamic.facing.abs() < 1e-9);
        let cast = p.data.casting.as_ref().unwrap();
        assert_eq!(cast.card.id, card);
        assert!(cast.remaining < before && cast.remaining > 0.);
        assert_eq!(cast.target, target);
        if kind == "disarming" {
            let visual = b
                .snapshot()
                .cast_visuals
                .into_iter()
                .find(|v| v.team == Team::A)
                .unwrap();
            assert_eq!(visual.origin, Point { x: 80., y: 80. });
            assert!((visual.direction.x - 1.).abs() < 1e-9 && visual.direction.y.abs() < 1e-9);
        }
        let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
        let mut context = None;
        for _ in 0..250 {
            b.advance(vec![], 0.01);
            if let Some(c) = b.active.values().find_map(|s| {
                s.effect_context()
                    .filter(|c| c.kind == kind && c.origin == Some(Point { x: 80., y: 80. }))
            }) {
                context = Some(c.clone());
            }
            if b.active[&StateId(2)].unit().unwrap().dynamic.health < hp {
                break;
            }
        }
        assert!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health < hp,
            "{kind} did not hit from new position"
        );
        if kind != "disarming" {
            let c = context.expect("released effect uses teleported origin");
            assert_eq!(c.target, target);
            assert!(c.facing.abs() < 1e-9);
        }
    }
}
#[test]
fn instant_displacement_is_not_overwritten_by_active_move_collision() {
    struct Teleport;
    impl State for Teleport {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: StateId(1),
                    operation: Modification::InstantDisplacement {
                        to: Point { x: 70., y: 60. },
                        own_half: true,
                        propagate_owner_move: false,
                    },
                }],
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    let mut battle = Battle::new(cfg);
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 90., y: 80. },
        })],
        0.01,
    );
    assert!(
        battle.active[&StateId(1)]
            .unit()
            .unwrap()
            .dynamic
            .position
            .x
            > 40.
    );
    battle.enqueue(Box::new(Teleport));
    let mut observed = None;
    for _ in 0..4 {
        battle.advance(vec![], 0.01);
        let position = battle.active[&StateId(1)].unit().unwrap().dynamic.position;
        if position.y < 79. {
            observed = Some(position);
            break;
        }
    }
    assert_eq!(
        observed,
        Some(Point { x: 70., y: 60. }),
        "teleport must commit before subsequent movement"
    );
}
#[test]
fn apparition_transports_allies_and_updates_windup_facing() {
    struct Ally(Unit);
    impl State for Ally {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn collision_profile(
            &self,
            _: crate::collision::Parameters,
        ) -> Option<crate::collision::Profile> {
            None
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome::default()
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 150.)] {
        let u = battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap();
        u.dynamic.position = Point { x, y: 80. };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let base = battle.active[&StateId(1)].unit().unwrap().base;
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 4000.;
    let ally = battle.insert_initial(Box::new(Ally(Unit {
        base,
        dynamic: UnitDynamic {
            position: Point { x: 45., y: 85. },
            facing: 1.,
            health: 1000.,
        },
        modifiers: Modifiers::default(),
        team: Team::A,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    })));
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "group_teleport".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    p.data.deck[1].kind = "disarming".into();
    p.data.deck[1].level = 18;
    p.data.deck[1].cost = 3.;
    let (teleport, disarm) = (p.data.deck[0].id, p.data.deck[1].id);
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: teleport,
            target: Point { x: 90., y: 80. },
        }],
        0.01,
    );
    for _ in 0..120 {
        battle.advance(vec![], 0.01);
    }
    assert_eq!(
        battle.active[&StateId(1)].unit().unwrap().dynamic.position,
        Point { x: 40., y: 80. }
    );
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: disarm,
            target: Point { x: 40., y: 130. },
        }],
        0.01,
    );
    for _ in 0..120 {
        battle.advance(vec![], 0.01);
    }
    let owner = battle.active[&StateId(1)].unit().unwrap();
    assert_eq!(owner.dynamic.position, Point { x: 90., y: 80. });
    assert_eq!(owner.dynamic.health, 4122.);
    assert!(owner.dynamic.facing.abs() < 1e-9);
    assert_eq!(
        battle.active[&ally].unit().unwrap().dynamic.position,
        Point { x: 95., y: 85. }
    );
    assert_eq!(battle.active[&ally].unit().unwrap().dynamic.health, 1122.);
    assert_eq!(
        battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        4700.
    );
}
#[test]
fn poison_real_battle_fourteen_scaled_ticks_and_slow_expire() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        let mut battle = Battle::new(cfg);
        for (id, x) in [(1, 40.), (2, 150.)] {
            let u = battle
                .active
                .get_mut(&StateId(id))
                .unwrap()
                .unit_mut()
                .unwrap();
            u.dynamic.position = Point { x, y: 80. };
            u.modifiers
                .register(StateId(999), 0, Modifier::BlockMove, false);
        }
        let p = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "slowing_poison".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        let card_id = p.data.deck[0].id;
        let dt = 1. / f64::from(hz);
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id,
                target: Point { x: 150., y: 80. },
            }],
            dt,
        );
        let mut last = 5000.;
        let mut hits = Vec::new();
        let mut slowed = false;
        for _ in 0..12 * hz {
            battle.advance(vec![], dt);
            let u = battle.active[&StateId(2)].unit().unwrap();
            if u.dynamic.health < last {
                hits.push(last - u.dynamic.health);
                last = u.dynamic.health;
            }
            slowed |= (u.effective().move_speed_multiplier - 0.4).abs() < 1e-9;
        }
        assert_eq!(
            hits,
            vec![35., 39., 42., 46., 49., 53., 56., 60., 63., 67., 70., 74., 77., 81.],
            "{hz} Hz"
        );
        assert!(slowed);
        assert_eq!(last, 4188.);
        assert_eq!(
            battle.active[&StateId(2)]
                .unit()
                .unwrap()
                .effective()
                .move_speed_multiplier,
            1.
        );
    }
}
#[test]
fn poison_tick_growth_uses_battle_configuration() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    cfg.card_definitions
        .get_mut("slowing_poison")
        .unwrap()
        .parameters
        .insert("tick_growth".into(), 0.2);
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 150.)] {
        let unit = battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let player = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "slowing_poison".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 4.;
    let card_id = player.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 150., y: 80. },
        }],
        1. / 60.,
    );
    let mut last = 5000.;
    let mut hits = Vec::new();
    for _ in 0..180 {
        battle.advance(vec![], 1. / 60.);
        let health = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
        if health < last {
            hits.push(last - health);
            last = health;
        }
    }
    assert!(hits.len() >= 2);
    assert_eq!(&hits[..2], &[35., 42.]);
}
#[test]
fn poison_growth_accepts_legacy_config_and_rejects_invalid_values() {
    let cfg = test_config();
    let mut parameters = cfg.card_definitions["slowing_poison"].parameters.clone();
    parameters.remove("tick_growth");
    assert!(crate::cards::valid_parameters(
        "slowing_poison",
        &parameters
    ));
    parameters.insert("tick_growth".into(), -0.1);
    assert!(!crate::cards::valid_parameters(
        "slowing_poison",
        &parameters
    ));
    parameters.insert("tick_growth".into(), f64::NAN);
    assert!(!crate::cards::valid_parameters(
        "slowing_poison",
        &parameters
    ));
}
#[test]
fn poison_level_values_use_independent_tables_and_extrapolation() {
    let cfg = BattleConfig::default();
    let d = &cfg.card_definitions["slowing_poison"];
    let damage = [
        11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 23, 25, 27, 29, 31, 33, 35, 37, 40, 43,
    ];
    let hp = [
        80, 86, 92, 98, 105, 112, 120, 128, 137, 147, 157, 168, 180, 193, 206, 220, 235, 252, 270,
        289, 309,
    ];
    let attack = [
        19, 21, 22, 24, 26, 28, 30, 32, 34, 36, 39, 42, 45, 48, 51, 55, 59, 63, 67, 72, 77,
    ];
    for level in 1..=21 {
        let v = d.effect_level_values(level).unwrap();
        let i = (level - 1) as usize;
        assert_eq!(
            (v["damage"], v["spider_hp"], v["spider_damage"]),
            (damage[i] as f64, hp[i] as f64, attack[i] as f64)
        );
    }
    let v = d.effect_level_values(22).unwrap();
    assert_eq!(
        (v["damage"], v["spider_hp"], v["spider_damage"]),
        (46., 331., 82.)
    );
}
#[test]
fn poison_original_area_does_not_hit_airborne_target() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    let enemy = battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap();
    enemy.dynamic.position = Point { x: 150., y: 80. };
    enemy.height = Height::Air;
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "slowing_poison".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 150., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..180 {
        battle.advance(vec![], 1. / 60.);
    }
    let enemy = battle.active[&StateId(2)].unit().unwrap();
    assert_eq!(enemy.dynamic.health, 5000.);
    assert_eq!(enemy.effective().move_speed_multiplier, 1.);
}
#[test]
fn poison_overlapping_areas_stack_damage_but_not_slow() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    let deck = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut battle = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| deck.clone())).unwrap();
    for (id, pos) in [
        (1, Point { x: 40., y: 50. }),
        (2, Point { x: 150., y: 50. }),
        (3, Point { x: 30., y: 100. }),
        (4, Point { x: 200., y: 150. }),
    ] {
        let u = battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap();
        u.dynamic.position = pos;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let initial = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
    let mut ids = Vec::new();
    for id in [1, 3] {
        let p = battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "slowing_poison".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        ids.push(p.data.deck[0].id);
    }
    battle.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: ids[0],
                target: Point { x: 150., y: 50. },
            },
            Input::Cast {
                player: 3,
                card_id: ids[1],
                target: Point { x: 150., y: 50. },
            },
        ],
        1. / 60.,
    );
    for _ in 0..90 {
        battle.advance(vec![], 1. / 60.);
    }
    let target = battle.active[&StateId(2)].unit().unwrap();
    assert_eq!(target.dynamic.health, initial - 70.);
    assert!((target.effective().move_speed_multiplier - 0.4).abs() < 1e-9);
}
#[test]
fn poison_same_grade_healing_prevents_false_offspring() {
    struct Dummy(Unit);
    impl State for Dummy {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome::default()
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    struct HealWhenPoisonTicks(StateId);
    impl State for HealWhenPoisonTicks {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
            if view.iter().any(|(_, s)| {
                s.as_any()
                    .downcast_ref::<crate::cards::slowing_poison::Poison>()
                    .is_some_and(|p| p.first_hit_due(view.dt))
            }) {
                Outcome {
                    finish: true,
                    operations: vec![TargetOperation {
                        target: self.0,
                        operation: Modification::Heal {
                            amount: 100.,
                            source: None,
                        },
                    }],
                    ..Outcome::default()
                }
            } else {
                Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 190., y: 150. };
    let base = battle.active[&StateId(2)].unit().unwrap().base;
    let target = battle.insert_initial(Box::new(Dummy(Unit {
        base,
        dynamic: UnitDynamic {
            position: Point { x: 140., y: 80. },
            facing: 0.,
            health: 20.,
        },
        modifiers: Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 3.,
    })));
    battle.insert_initial(Box::new(HealWhenPoisonTicks(target)));
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "slowing_poison".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 140., y: 80. },
        }],
        0.01,
    );
    for _ in 0..200 {
        battle.advance(vec![], 0.01);
        if battle.active[&target].unit().unwrap().dynamic.health == 85. {
            break;
        }
    }
    for _ in 0..4 {
        battle.advance(vec![], 0.01);
    }
    assert_eq!(battle.active[&target].unit().unwrap().dynamic.health, 85.);
    assert!(!battle
        .active
        .values()
        .any(|s| s.unit_visual_name() == Some("剧毒蜘蛛")));
}
#[test]
fn poison_offspring_uses_committed_death_position() {
    struct Dummy(Unit);
    impl State for Dummy {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn collision_profile(
            &self,
            _: crate::collision::Parameters,
        ) -> Option<crate::collision::Profile> {
            None
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome::default()
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    struct MoveOnPoison(StateId);
    impl State for MoveOnPoison {
        fn grade(&self) -> Grade {
            Grade(3)
        }
        fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
            if view.iter().any(|(_, s)| {
                s.as_any()
                    .downcast_ref::<crate::cards::slowing_poison::Poison>()
                    .is_some_and(|p| p.first_hit_due(view.dt))
            }) {
                Outcome {
                    finish: true,
                    operations: vec![TargetOperation {
                        target: self.0,
                        operation: Modification::SetBattlePosition(Point { x: 160., y: 80. }),
                    }],
                    ..Outcome::default()
                }
            } else {
                Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 190., y: 150. };
    let base = battle.active[&StateId(2)].unit().unwrap().base;
    let target = battle.insert_initial(Box::new(Dummy(Unit {
        base,
        dynamic: UnitDynamic {
            position: Point { x: 140., y: 80. },
            facing: 0.,
            health: 20.,
        },
        modifiers: Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 3.,
    })));
    battle.insert_initial(Box::new(MoveOnPoison(target)));
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "slowing_poison".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 140., y: 80. },
        }],
        0.01,
    );
    let mut child = None;
    for _ in 0..200 {
        battle.advance(vec![], 0.01);
        child = battle.active.values().find_map(|s| {
            (s.unit_visual_name() == Some("剧毒蜘蛛")).then(|| s.unit().unwrap().dynamic.position)
        });
        if child.is_some() {
            break;
        }
    }
    let position = child.expect("death must create a spider");
    assert!(
        position.distance(Point { x: 160., y: 80. }) <= 0.2,
        "new spider may move during its first tick: {position:?}"
    );
}
#[test]
fn poison_area_kills_create_two_bounded_spider_generations() {
    struct Dummy(Unit);
    impl State for Dummy {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn collision_profile(
            &self,
            _: crate::collision::Parameters,
        ) -> Option<crate::collision::Profile> {
            None
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome::default()
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    fn dummy(b: &mut Battle, at: Point) -> StateId {
        let base = b.active[&StateId(2)].unit().unwrap().base;
        b.insert_initial(Box::new(Dummy(Unit {
            base,
            dynamic: UnitDynamic {
                position: at,
                facing: 0.,
                health: 20.,
            },
            modifiers: Modifiers::default(),
            team: Team::B,
            kind: UnitKind::Animal,
            height: Height::Ground,
            hit_radius: 3.,
        })))
    }
    fn freeze(b: &mut Battle, id: StateId) {
        let u = b.active.get_mut(&id).unwrap().unit_mut().unwrap();
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
        u.modifiers
            .register(StateId(999), 1, Modifier::BlockAttack, false);
    }
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 190., y: 150. };
    let center = Point { x: 140., y: 80. };
    let victim = dummy(&mut battle, center);
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "slowing_poison".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: center,
        }],
        0.05,
    );
    let mut child = None;
    for _ in 0..80 {
        battle.advance(vec![], 0.05);
        child = battle
            .active
            .iter()
            .find_map(|(&id, s)| (s.unit_visual_name() == Some("剧毒蜘蛛")).then_some(id));
        if child.is_some() {
            break;
        }
    }
    assert!(!battle.active.contains_key(&victim));
    let child = child.expect("poison kill must spawn first-generation spider");
    assert_eq!(battle.active[&child].unit().unwrap().base.max_health, 252.);
    assert_eq!(
        battle.active[&child].unit().unwrap().base.attack_damage,
        63.
    );
    assert_eq!(battle.active[&child].unit().unwrap().hit_radius, 2.6);
    // A spider's own ordinary attack is not a poison-area kill.
    battle
        .active
        .get_mut(&child)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 50., y: 80. };
    let melee_victim = dummy(&mut battle, Point { x: 56., y: 80. });
    for _ in 0..100 {
        battle.advance(vec![], 0.05);
        if !battle.active.contains_key(&melee_victim) {
            break;
        }
    }
    assert!(
        !battle.active.contains_key(&melee_victim),
        "spider must actually defeat the melee target"
    );
    assert_eq!(
        battle
            .active
            .values()
            .filter(|s| s.unit_visual_name() == Some("剧毒蜘蛛"))
            .count(),
        1,
        "ordinary attack must not generate another spider"
    );
    freeze(&mut battle, child);
    for _ in 0..250 {
        battle.advance(vec![], 0.05);
    }
    let center = battle.active[&child].unit().unwrap().dynamic.position;
    let victim2 = dummy(&mut battle, center);
    battle
        .active
        .get_mut(&child)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    let mut grandchild = None;
    for _ in 0..60 {
        battle.advance(vec![], 0.05);
        grandchild = battle
            .active
            .iter()
            .find_map(|(&id, s)| (s.unit_visual_name() == Some("剧毒小蜘蛛")).then_some(id));
        if grandchild.is_some() {
            break;
        }
    }
    assert!(!battle.active.contains_key(&victim2));
    let grandchild =
        grandchild.expect("first-generation death poison must spawn second generation");
    assert_eq!(battle.active[&grandchild].unit().unwrap().hit_radius, 2.35);
    freeze(&mut battle, grandchild);
    for _ in 0..250 {
        battle.advance(vec![], 0.05);
    }
    let center = battle.active[&grandchild].unit().unwrap().dynamic.position;
    let victim3 = dummy(&mut battle, center);
    battle
        .active
        .get_mut(&grandchild)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    for _ in 0..30 {
        battle.advance(vec![], 0.05);
    }
    assert!(!battle.active.contains_key(&victim3));
    assert!(!battle
        .active
        .values()
        .any(|s| matches!(s.unit_visual_name(), Some("剧毒蜘蛛" | "剧毒小蜘蛛"))));
}
#[test]
fn apparition_clamps_range_and_keeps_timing_across_tick_rates() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        let mut battle = Battle::new(cfg);
        let origin = Point { x: 0., y: 0. };
        let request = Point { x: 100., y: 160. };
        let expected = crate::geometry::constrain_cast(
            origin,
            request,
            150.,
            battle.config.movement_bounds(Team::A),
        );
        let p = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = origin;
        p.unit
            .modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
        p.data.deck[0].kind = "group_teleport".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 2.;
        let card_id = p.data.deck[0].id;
        let dt = 1. / f64::from(hz);
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id,
                target: request,
            }],
            dt,
        );
        let mut observed = None;
        for _ in 0..3 * hz {
            battle.advance(vec![], dt);
            let position = battle.active[&StateId(1)].unit().unwrap().dynamic.position;
            if position.distance(origin) > 1e-9 {
                observed = Some((battle.elapsed, position));
                break;
            }
        }
        let (elapsed, actual) = observed.expect("apparition did not complete");
        assert!(
            actual.distance(expected) < 1e-8,
            "{hz} Hz: {actual:?} != {expected:?}"
        );
        assert!((elapsed - 1.9).abs() <= 3. * dt, "{hz} Hz: {elapsed}");
    }
}
#[test]
fn apparition_zero_displacement_does_not_snap_or_heal_a_moving_caster() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 40., y: 80. };
    p.unit.dynamic.health = 4000.;
    p.data.deck[0].kind = "group_teleport".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 40., y: 80. },
        }],
        0.01,
    );
    battle.advance(vec![], 0.01);
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 80., y: 80. },
        })],
        0.01,
    );
    for _ in 0..230 {
        battle.advance(vec![], 0.01);
    }
    let unit = battle.active[&StateId(1)].unit().unwrap();
    assert!(
        unit.dynamic.position.x > 70.,
        "caster must not be snapped back to the cast origin"
    );
    assert_eq!(unit.dynamic.health, 4000.);
}
#[test]
fn apparition_temporary_move_during_windup_keeps_cast_and_resource_converter_priority() {
    fn pstate(b: &Battle) -> &PlayerState {
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 150.)] {
        let unit = battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap();
        unit.dynamic.position = Point { x, y: 80. };
    }
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("resource_converter".into());
    p.data.resource_converter_pending_snitch = true;
    p.data.deck[0].kind = "group_teleport".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    p.data.deck[1].kind = "disarming".into();
    p.data.deck[1].level = 18;
    p.data.deck[1].cost = 3.;
    let (apparition, disarm, moves) = (p.data.deck[0].id, p.data.deck[1].id, p.data.move_cards);
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: apparition,
            target: Point { x: 40., y: 80. },
        }],
        0.01,
    );
    for _ in 0..4 {
        battle.advance(vec![], 0.01);
        if pstate(&battle).data.temporary_apparition.is_some() {
            break;
        }
    }
    assert!(pstate(&battle).data.temporary_apparition.is_some());
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: disarm,
            target: Point { x: 40., y: 130. },
        }],
        0.01,
    );
    let previous = pstate(&battle).data.casting.as_ref().unwrap().remaining;
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 70., y: 80. },
        })],
        0.01,
    );
    for _ in 0..3 {
        battle.advance(vec![], 0.01);
    }
    let p = pstate(&battle);
    assert_eq!(p.unit.dynamic.position, Point { x: 70., y: 80. });
    assert!(p.unit.dynamic.facing.abs() < 1e-9);
    assert!(p
        .data
        .casting
        .as_ref()
        .is_some_and(|c| c.remaining < previous));
    assert_eq!(p.data.move_cards, moves - 1);
    assert!(p.data.temporary_apparition.is_none());
    assert!(p.data.resource_converter_pending_snitch);
    assert_eq!(p.data.resource_converter_move_count, 1);
    assert!((p.data.mana - 5.).abs() < 1e-8);
    for _ in 0..120 {
        battle.advance(vec![], 0.01);
    }
    assert_eq!(
        battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        4700.
    );
}
#[test]
fn apparition_temporary_move_expires_and_insufficient_moves_do_not_consume_it() {
    fn pstate(b: &Battle) -> &PlayerState {
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
    }
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 40., y: 80. };
    p.data.move_cards = 0;
    p.data.deck[0].kind = "group_teleport".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 40., y: 80. },
        }],
        0.01,
    );
    for _ in 0..5 {
        battle.advance(vec![], 0.01);
    }
    assert!(pstate(&battle).data.temporary_apparition.is_some());
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 70., y: 80. },
        })],
        0.01,
    );
    assert!(pstate(&battle).data.temporary_apparition.is_some());
    assert_eq!(
        pstate(&battle).unit.dynamic.position,
        Point { x: 40., y: 80. }
    );
    for _ in 0..200 {
        battle.advance(vec![], 0.01);
    }
    assert!(pstate(&battle).data.temporary_apparition.is_none());
    // Natural restoration is independent of the unused temporary move.
    assert_eq!(pstate(&battle).data.move_cards, 1);
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 70., y: 80. },
        })],
        0.01,
    );
    assert!(pstate(&battle).data.movement.is_some());
}
#[test]
fn apparition_removing_effect_cleans_its_temporary_move() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "group_teleport".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 60., y: 80. },
        }],
        0.01,
    );
    for _ in 0..5 {
        battle.advance(vec![], 0.01);
    }
    let owner = battle.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .temporary_apparition
        .unwrap()
        .0;
    battle.finish(owner);
    assert!(battle.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .temporary_apparition
        .is_none());
}
#[test]
fn resource_converter_actual_apparition_keeps_pending_snitch_until_next_move() {
    fn player(b: &Battle) -> &PlayerState {
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
    }
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 5.;
    cfg.mana_regen_interval = 1e12;
    let mut battle = Battle::new(cfg);
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 40., y: 80. };
    p.data.echo = Some("resource_converter".into());
    p.data.deck[0].kind = "group_teleport".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let card_id = p.data.deck[0].id;
    let original_moves = p.data.move_cards;
    let dt = 1. / 60.;
    for n in 0..4 {
        let x = if n % 2 == 0 { 60. } else { 40. };
        battle.advance_inputs(
            vec![Input::Move(Command {
                player: 1,
                target: Point { x, y: 80. },
            })],
            dt,
        );
        for _ in 0..70 {
            battle.advance(vec![], dt);
        }
        assert_eq!(player(&battle).data.move_cards, original_moves - n - 1);
    }
    assert!(player(&battle).data.resource_converter_pending_snitch);
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 40., y: 80. },
        }],
        dt,
    );
    for _ in 0..4 {
        battle.advance(vec![], dt);
    }
    assert!(player(&battle).data.temporary_apparition.is_some());
    let mana_before = player(&battle).data.mana;
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 60., y: 80. },
        })],
        dt,
    );
    for _ in 0..3 {
        battle.advance(vec![], dt);
    }
    assert_eq!(
        player(&battle).unit.dynamic.position,
        Point { x: 60., y: 80. }
    );
    assert!(player(&battle).data.resource_converter_pending_snitch);
    assert_eq!(player(&battle).data.resource_converter_move_count, 1);
    assert!((player(&battle).data.mana - mana_before).abs() < 1e-8);
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 40., y: 80. },
        })],
        dt,
    );
    for _ in 0..70 {
        battle.advance(vec![], dt);
    }
    assert!(!player(&battle).data.resource_converter_pending_snitch);
    assert_eq!(player(&battle).data.resource_converter_move_count, 2);
    assert!((player(&battle).data.mana - mana_before - 1.).abs() < 1e-8);
    assert_eq!(player(&battle).data.move_cards, original_moves - 6);
}
#[test]
fn slingshot_hits_five_times_rewards_once_and_pays_health_after_last_shot() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 150.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.move_cards = 10;
    p.data.deck[0].kind = "slingshot".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 20., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let sling = b
        .active
        .iter()
        .find_map(|(&id, s)| (s.unit_visual_name() == Some("弹弓")).then_some(id))
        .unwrap();
    let mut hits = Vec::new();
    for _ in 0..250 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                source: Some(source),
                target,
                before,
                after,
                ..
            } = &e.event
            {
                if *source == sling
                    && *target == StateId(2)
                    && after < before
                    && !hits.iter().any(|(tick, _)| *tick == e.tick)
                {
                    hits.push((e.tick, before - after));
                }
            }
        }
        if hits.len() >= 5 {
            break;
        }
    }
    assert_eq!(
        hits.iter().map(|(_, v)| *v).collect::<Vec<_>>(),
        vec![59., 74., 89., 104., 133.]
    );
    let owner = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(owner.data.move_cards, 11);
    assert_eq!(b.active[&sling].unit().unwrap().dynamic.health, 512.);
}
#[test]
fn slingshot_first_hit_on_dome_locks_and_returns_move() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 150.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let enemy = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    enemy.data.deck[0].kind = "big_shield".into();
    enemy.data.deck[0].level = 18;
    enemy.data.deck[0].cost = 0.;
    let card = enemy.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: card,
            target: Point { x: 130., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    let dome = *b
        .active
        .iter()
        .find(|(_, s)| s.barrier().is_some())
        .unwrap()
        .0;
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.move_cards = 10;
    p.data.deck[0].kind = "slingshot".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 20., y: 80. },
        }],
        1. / 60.,
    );
    let mut locked = false;
    for _ in 0..250 {
        b.advance(vec![], 1. / 60.);
        locked |= b.events.iter().any(|e| matches!(e.event, crate::cards::CardEvent::SlingTargetAcquired { target, .. } if target == dome));
        if locked {
            break;
        }
    }
    assert!(
        locked,
        "first contact with the dome must become the locked target"
    );
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .move_cards,
        11
    );
}
#[test]
fn slingshot_later_hit_locks_moving_target_and_rewards_once() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, pos) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 150., y: 130. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = pos;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.move_cards = 10;
    p.data.deck[0].kind = "slingshot".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 20., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        if b.snapshot()
            .visual_effects
            .iter()
            .any(|v| v.kind == "sling_shot")
        {
            break;
        }
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 5000.);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 80. };
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < 5000. {
            break;
        }
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000. - 74.
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 120. };
    for _ in 0..80 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000. - 74. - 89. - 104. - 133.
    );
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .move_cards,
        11
    );
}
#[test]
fn slingshot_misses_still_pay_health_and_lethal_last_shot_commits() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, pos) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 150., y: 130. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = pos;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.move_cards = 10;
    p.data.deck[0].kind = "slingshot".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 20., y: 80. },
        }],
        1. / 60.,
    );
    let mut shots = BTreeSet::new();
    for _ in 0..2000 {
        b.advance(vec![], 1. / 60.);
        for event in b.snapshot().visual_effects {
            if event.kind == "sling_shot" {
                shots.insert(event.id);
            }
        }
        if shots.len() >= 19 {
            break;
        }
    }
    assert_eq!(shots.len(), 19);
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .move_cards,
        10
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 80. };
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000. - 133.
    );
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .move_cards,
        11
    );
    assert!(!b
        .active
        .values()
        .any(|s| s.unit_visual_name() == Some("弹弓")));
}
#[test]
fn slingshot_cycle_uses_fixed_and_variable_attack_time() {
    for hz in [20, 30, 60] {
        for speed in [1., 1.4] {
            let mut cfg = test_config();
            cfg.player_max_health = 5000.;
            cfg.player_attack_range = 0.;
            cfg.mana_initial = 10.;
            let mut b = Battle::new(cfg);
            let dt = 1. / hz as f64;
            for (id, x) in [(1, 50.), (2, 150.)] {
                let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
                u.dynamic.position = Point { x, y: 80. };
                u.modifiers
                    .register(StateId(999), 0, Modifier::BlockMove, false);
            }
            let p = b
                .active
                .get_mut(&StateId(1))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            p.data.deck[0].kind = "slingshot".into();
            p.data.deck[0].level = 18;
            p.data.deck[0].cost = 5.;
            let card = p.data.deck[0].id;
            b.advance_inputs(
                vec![Input::Cast {
                    player: 1,
                    card_id: card,
                    target: Point { x: 20., y: 80. },
                }],
                dt,
            );
            for _ in 0..hz {
                b.advance(vec![], dt);
            }
            let sling = b
                .active
                .iter()
                .find_map(|(&id, s)| (s.unit_visual_name() == Some("弹弓")).then_some(id))
                .unwrap();
            b.active
                .get_mut(&sling)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(998), 0, Modifier::AttackSpeed(speed), false);
            let mut ticks = Vec::new();
            for _ in 0..hz * 13 {
                b.advance(vec![], dt);
                for e in &b.events {
                    if let crate::cards::CardEvent::DamageResolved {
                        source: Some(source),
                        target,
                        before,
                        after,
                        ..
                    } = &e.event
                    {
                        if *source == sling
                            && *target == StateId(2)
                            && after < before
                            && !ticks.contains(&e.tick)
                        {
                            ticks.push(e.tick);
                        }
                    }
                }
                if ticks.len() >= 6 {
                    break;
                }
            }
            assert!(ticks.len() >= 6, "{hz} Hz {speed}: {ticks:?}");
            let actual = (ticks[5] - ticks[0]) as f64 * dt;
            let expected = 3.6 + 4. / speed;
            assert!(
                (actual - expected).abs() <= 3. * dt,
                "{hz} Hz {speed}: {actual} versus {expected}"
            );
        }
    }
}
#[test]
fn slingshot_attack_speed_changes_during_cooldown() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 150.)] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y: 80. };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "slingshot".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 20., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let sling = b
        .active
        .iter()
        .find_map(|(&id, s)| (s.unit_visual_name() == Some("弹弓")).then_some(id))
        .unwrap();
    let mut ticks = Vec::new();
    let mut changed = false;
    for _ in 0..900 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                source: Some(source),
                target,
                before,
                after,
                ..
            } = &e.event
            {
                if *source == sling
                    && *target == StateId(2)
                    && after < before
                    && !ticks.contains(&e.tick)
                {
                    ticks.push(e.tick);
                }
            }
        }
        if ticks.len() == 5 && !changed {
            b.active
                .get_mut(&sling)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(998), 0, Modifier::AttackSpeed(1.4), false);
            changed = true;
        }
        if ticks.len() >= 6 {
            break;
        }
    }
    assert!(ticks.len() >= 6);
    let actual = (ticks[5] - ticks[0]) as f64 / 60.;
    let expected = 0.9 + 3.6 + 3.1 / 1.4;
    assert!(
        (actual - expected).abs() < 0.08,
        "{actual} versus {expected}"
    );
}
#[test]
fn spell_copier_delayed_cast_reads_position_and_facing_after_teleport() {
    struct Teleport(StateId, Point);
    impl State for Teleport {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: self.0,
                    operation: Modification::InstantDisplacement {
                        to: self.1,
                        own_half: false,
                        propagate_owner_move: false,
                    },
                }],
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, position) in [
        (1, Point { x: 40., y: 50. }),
        (2, Point { x: 150., y: 50. }),
        (3, Point { x: 40., y: 130. }),
        (4, Point { x: 190., y: 130. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = position;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
        u.modifiers
            .register(StateId(999), 1, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 55., y: 50. },
        }],
        0.01,
    );
    for _ in 0..3 {
        b.advance(vec![], 0.01);
    }
    let spell_copier = b
        .active
        .iter()
        .find_map(|(&id, s)| (s.unit_visual_name() == Some("spell_copier")).then_some(id))
        .unwrap();
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 50. },
        }],
        0.01,
    );
    for _ in 0..250 {
        b.advance(vec![], 0.01);
        if b.active
            .values()
            .any(|s| s.action_lock_owner() == Some(spell_copier))
        {
            break;
        }
    }
    assert!(b
        .active
        .values()
        .any(|s| s.action_lock_owner() == Some(spell_copier)));
    let origin = b.active[&spell_copier].unit().unwrap().dynamic.position;
    let destination = Point {
        x: origin.x,
        y: origin.y + 20.,
    };
    b.enqueue(Box::new(Teleport(spell_copier, destination)));
    for _ in 0..3 {
        b.advance(vec![], 0.01);
    }
    assert_eq!(
        b.active[&spell_copier].unit().unwrap().dynamic.position,
        destination
    );
    assert!(
        (b.active[&spell_copier].unit().unwrap().dynamic.facing - std::f64::consts::FRAC_PI_2).abs()
            < 1e-9
    );
    let mut executed = None;
    for _ in 0..150 {
        b.advance(vec![], 0.01);
        if let Some(c) = b.events.iter().find_map(|e| match &e.event {
            crate::cards::CardEvent::EffectExecuted(c)
                if c.source == spell_copier && c.effect_id == "disarming" =>
            {
                Some(c.clone())
            }
            _ => None,
        }) {
            executed = Some(c);
            break;
        }
    }
    let c = executed.expect("copied disarm did not execute");
    assert_eq!(c.origin, Some(destination));
    assert!((c.facing - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
}
#[test]
fn killing_melon_uses_each_layer_table_and_full_layer_bypasses_small_shield() {
    for (layers, damage) in [(0, 683.), (1, 854.), (2, 1025.), (3, 1195.), (4, 5000.)] {
        let mut cfg = test_config();
        cfg.player_max_health = 5000.;
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 50.), (2, 150.)] {
            let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            u.dynamic.position = Point { x, y: 80. };
            u.modifiers
                .register(StateId(999), 0, Modifier::BlockMove, false);
        }
        if layers == 4 {
            b.active
                .get_mut(&StateId(2))
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .grant_shield(StateId(998), 1500.);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.killing_melon_layers = layers;
        p.data.deck[0].kind = "killing_melon".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 6.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 150., y: 80. },
            }],
            0.01,
        );
        for _ in 0..200 {
            b.advance(vec![], 0.01);
        }
        let enemy = b.active[&StateId(2)].unit().unwrap();
        assert_eq!(enemy.dynamic.health, 5000. - damage, "layer {layers}");
        if layers == 4 {
            assert_eq!(enemy.modifiers.shield_total(), 1500.);
        }
    }
}
#[test]
fn killing_melon_full_layer_respects_invulnerability_and_lethal_protection() {
    for (modifier, expected) in [
        (Modifier::DamageTaken(0.), 5000.),
        (Modifier::PreventLethal, 1.),
    ] {
        let mut cfg = test_config();
        cfg.player_max_health = 5000.;
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        let mut battle = Battle::new(cfg);
        for (id, x) in [(1, 50.), (2, 150.)] {
            let unit = battle
                .active
                .get_mut(&StateId(id))
                .unwrap()
                .unit_mut()
                .unwrap();
            unit.dynamic.position = Point { x, y: 80. };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockMove, false);
        }
        battle
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(998), 0, modifier, false);
        let player = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        player.data.killing_melon_layers = 4;
        player.data.deck[0].kind = "killing_melon".into();
        player.data.deck[0].level = 18;
        player.data.deck[0].cost = 6.;
        let card_id = player.data.deck[0].id;
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id,
                target: Point { x: 150., y: 80. },
            }],
            0.01,
        );
        for _ in 0..200 {
            battle.advance(vec![], 0.01);
        }
        assert_eq!(
            battle.active[&StateId(2)].unit().unwrap().dynamic.health,
            expected
        );
    }
}
#[test]
fn killing_melon_full_layer_is_blocked_by_dome() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 150.)] {
        let unit = battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let defender = battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    defender.data.deck[0].kind = "big_shield".into();
    defender.data.deck[0].level = 18;
    defender.data.deck[0].cost = 5.;
    let dome = defender.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: dome,
            target: Point { x: 150., y: 80. },
        }],
        0.05,
    );
    for _ in 0..30 {
        battle.advance(vec![], 0.05);
        if battle
            .active
            .values()
            .any(|state| state.barrier().is_some())
        {
            break;
        }
    }
    assert!(battle
        .active
        .values()
        .any(|state| state.barrier().is_some()));
    let attacker = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    attacker.data.killing_melon_layers = 4;
    attacker.data.deck[0].kind = "killing_melon".into();
    attacker.data.deck[0].level = 18;
    attacker.data.deck[0].cost = 6.;
    let card_id = attacker.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 150., y: 80. },
        }],
        0.05,
    );
    for _ in 0..45 {
        battle.advance(vec![], 0.05);
    }
    assert_eq!(
        battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000.
    );
    assert_eq!(
        battle.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .killing_melon_layers,
        4
    );
}
#[test]
fn killing_melon_defeats_teleport_afterimage_from_real_teleport_and_triggers_counter() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 150.)] {
        battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("teleporter".into());
    p.data.deck[0].kind = "group_teleport".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let apparition = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: apparition,
            target: Point { x: 150., y: 80. },
        }],
        0.01,
    );
    for _ in 0..4 {
        battle.advance(vec![], 0.01);
    }
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 2,
            target: Point { x: 180., y: 80. },
        })],
        0.01,
    );
    for _ in 0..4 {
        battle.advance(vec![], 0.01);
    }
    let ghost = battle
        .active
        .iter()
        .find_map(|(&id, s)| s.auxiliary_target().map(|_| id))
        .expect("real teleport must create afterimage");
    assert!(battle.active[&ghost].unit().is_none());
    assert_eq!(
        battle.active[&ghost].auxiliary_target().unwrap().position,
        Point { x: 150., y: 80. }
    );
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "killing_melon".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 6.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 150., y: 80. },
        }],
        0.01,
    );
    for _ in 0..250 {
        battle.advance(vec![], 0.01);
    }
    assert!(!battle.active.contains_key(&ghost));
    let owner = battle.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(owner.data.killing_melon_layers, 1);
    assert_eq!(
        owner.unit.dynamic.health,
        5000. - (battle.config.player_attack_damage * 1.26).round()
    );
    assert_eq!(
        battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000.
    );
}
#[test]
fn teleporter_real_loadout_alternates_movement_and_buffs_post_teleport_spell() {
    fn p(b: &Battle) -> &PlayerState {
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
    }
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut deck = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    deck.echo = Some("teleporter".into());
    let mut battle = Battle::with_loadouts(cfg.clone(), [deck.clone(), deck.clone()]).unwrap();
    let duo =
        Battle::with_duo_loadouts(cfg.clone(), std::array::from_fn(|_| deck.clone())).unwrap();
    assert_eq!(p(&battle).data.move_cards, cfg.move_cards_initial + 3);
    assert_eq!(p(&duo).data.move_cards, cfg.move_cards_initial + 8);
    {
        let p = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        let index = p
            .data
            .deck
            .iter()
            .position(|card| card.kind == "disarming")
            .unwrap();
        p.data.deck.swap(0, index);
    }
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 80. };
    let dt = 1. / 60.;
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 60., y: 80. },
        })],
        dt,
    );
    for _ in 0..70 {
        battle.advance(vec![], dt);
    }
    assert!(p(&battle).data.teleporter_next_apparition);
    assert!(p(&battle).data.apparition_range(&battle.config).is_some());
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 80., y: 80. },
        })],
        dt,
    );
    for _ in 0..4 {
        battle.advance(vec![], dt);
    }
    assert!(!p(&battle).data.teleporter_next_apparition);
    assert_eq!(p(&battle).unit.dynamic.position, Point { x: 80., y: 80. });
    assert!(battle
        .active
        .values()
        .any(|s| s.auxiliary_target().is_some()));
    let card_id = p(&battle)
        .data
        .deck
        .iter()
        .take(4)
        .find(|c| c.kind == "disarming")
        .unwrap()
        .id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 150., y: 80. },
        }],
        dt,
    );
    for _ in 0..90 {
        battle.advance(vec![], dt);
    }
    assert_eq!(
        battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        4679.
    );
    for _ in 0..150 {
        battle.advance(vec![], dt);
    }
    assert!(
        !battle
            .active
            .values()
            .any(|s| s.auxiliary_target().is_some()),
        "natural expiration must remove the afterimage"
    );
    assert_eq!(
        p(&battle).unit.dynamic.health,
        5000.,
        "natural expiration must not retaliate"
    );
    assert_eq!(p(&battle).data.teleporter_bonus_remaining, 0.);
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 150., y: 80. },
        }],
        dt,
    );
    for _ in 0..90 {
        battle.advance(vec![], dt);
    }
    assert_eq!(
        battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        4379.,
        "expired bonus must not apply to a later cast"
    );
}
#[test]
fn teleporting_companion_grants_moves_and_combines_afterimage_with_echo() {
    for echo in [false, true] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["teleporting_companion".into()];
        cfg.test_card_levels
            .insert("teleporting_companion".into(), 18);
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 5000.;
        let mut battle = Battle::new(cfg);
        let p = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x: 40., y: 80. };
        p.data.move_cards = 2;
        p.data.companion_elapsed = p.data.companion_duration;
        if echo {
            p.data.echo = Some("teleporter".into());
        }
        let companion = p.data.companions[0].id;
        battle.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 60., y: 80. },
            }],
            0.01,
        );
        for _ in 0..75 {
            battle.advance(vec![], 0.01);
        }
        let (partner, hp) = battle
            .active
            .iter()
            .find_map(|(&id, s)| {
                (s.unit_visual_name() == Some("teleporting_companion"))
                    .then(|| (id, s.unit().unwrap().dynamic.health))
            })
            .unwrap();
        assert_eq!(hp, 632.);
        let p = battle.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert_eq!(p.data.move_cards, 6);
        assert!(p.data.apparition_providers.contains(&partner));
        battle.advance_inputs(
            vec![Input::Move(Command {
                player: 1,
                target: Point { x: 25., y: 80. },
            })],
            0.01,
        );
        for _ in 0..50 {
            battle.advance(vec![], 0.01);
        }
        let p = battle.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!(p.data.provider_apparition_pending);
        let origin = p.unit.dynamic.position;
        battle.advance_inputs(
            vec![Input::Move(Command {
                player: 1,
                target: Point {
                    x: origin.x,
                    y: origin.y + 20.,
                },
            })],
            0.01,
        );
        for _ in 0..4 {
            battle.advance(vec![], 0.01);
        }
        let ghosts: Vec<_> = battle
            .active
            .values()
            .filter_map(|s| {
                s.as_any()
                    .downcast_ref::<crate::cards::afterimage::Afterimage>()
            })
            .collect();
        assert_eq!(ghosts.len(), 1);
        assert_eq!(
            ghosts[0].damage,
            (battle.config.player_attack_damage * 1.6).round() * if echo { 2. } else { 1. }
        );
        assert!(
            battle.active[&StateId(1)]
                .as_any()
                .downcast_ref::<PlayerState>()
                .unwrap()
                .data
                .provider_apparition_pending,
            "partner must convert the next movement card after a phantom move too"
        );
        let distance_before = battle.active[&partner]
            .unit()
            .unwrap()
            .dynamic
            .position
            .distance(battle.active[&StateId(1)].unit().unwrap().dynamic.position);
        for _ in 0..80 {
            battle.advance(vec![], 0.01);
        }
        let distance_after = battle.active[&partner]
            .unit()
            .unwrap()
            .dynamic
            .position
            .distance(battle.active[&StateId(1)].unit().unwrap().dynamic.position);
        assert!(
            distance_after < distance_before,
            "partner must follow the teleported owner"
        );
        assert_eq!(battle.active[&partner].unit().unwrap().dynamic.health, 604.);
    }
}
#[test]
fn teleporting_companion_period_and_self_cost_tiers_ignore_attack_speed() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["teleporting_companion".into()];
    cfg.test_card_levels
        .insert("teleporting_companion".into(), 12);
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut battle = Battle::new(cfg);
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let card_id = p.data.companions[0].id;
    let dt = 1. / 60.;
    let started = battle.elapsed;
    battle.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id,
            target: Point { x: 35., y: 80. },
        }],
        dt,
    );
    for _ in 0..5 {
        battle.advance(vec![], dt);
    }
    let partner = battle
        .active
        .iter()
        .find_map(|(&id, s)| {
            s.effect_context()
                .is_some_and(|c| c.effect_id == "teleporting_companion")
                .then_some(id)
        })
        .unwrap();
    battle
        .active
        .get_mut(&partner)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::AttackSpeed(2.), false);
    let mut hits = Vec::new();
    for _ in 0..2200 {
        battle.advance(vec![], dt);
        let unit = battle.active.get_mut(&partner).unwrap().unit_mut().unwrap();
        if unit.dynamic.health < 421. {
            hits.push((battle.elapsed, 421. - unit.dynamic.health));
            unit.dynamic.health = 421.;
            if hits.len() == 6 {
                break;
            }
        }
    }
    assert_eq!(
        hits.iter().map(|x| x.1).collect::<Vec<_>>(),
        vec![19., 19., 19., 19., 19., 51.]
    );
    assert!((hits[0].0 - started - 2.).abs() < 4. * dt);
    for pair in hits.windows(2) {
        assert!((pair[1].0 - pair[0].0 - 5.2).abs() < 4. * dt);
    }
}
#[test]
fn teleporting_companion_lethal_skill_still_grants_card_then_cleans_provider() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["teleporting_companion".into()];
    cfg.test_card_levels
        .insert("teleporting_companion".into(), 18);
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut battle = Battle::new(cfg);
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    p.data.move_cards = 0;
    let card_id = p.data.companions[0].id;
    battle.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id,
            target: Point { x: 35., y: 80. },
        }],
        0.01,
    );
    for _ in 0..75 {
        battle.advance(vec![], 0.01);
    }
    let partner = battle
        .active
        .iter()
        .find_map(|(&id, s)| (s.unit_visual_name() == Some("teleporting_companion")).then_some(id))
        .unwrap();
    assert_eq!(
        battle.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .move_cards,
        6
    );
    battle
        .active
        .get_mut(&partner)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 1.;
    for _ in 0..150 {
        battle.advance(vec![], 0.01);
    }
    assert!(!battle.active.contains_key(&partner));
    let p = battle.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(p.data.move_cards, 7);
    assert!(!p.data.apparition_providers.contains(&partner));
}
#[test]
fn killing_melon_defeats_actual_partner_afterimage_with_or_without_echo() {
    for echo in [false, true] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["teleporting_companion".into()];
        cfg.test_card_levels
            .insert("teleporting_companion".into(), 18);
        cfg.player_max_health = 5000.;
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut battle = Battle::new(cfg);
        for (id, x) in [(1, 40.), (2, 150.)] {
            battle
                .active
                .get_mut(&StateId(id))
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position = Point { x, y: 80. };
        }
        let p = battle
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        if echo {
            p.data.echo = Some("teleporter".into());
        }
        p.data.companion_elapsed = p.data.companion_duration;
        let partner = p.data.companions[0].id;
        p.data.deck[0].kind = "group_teleport".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 2.;
        let spell = p.data.deck[0].id;
        battle.advance_inputs(
            vec![Input::Companion {
                player: 2,
                card_id: partner,
                target: Point { x: 175., y: 80. },
            }],
            0.01,
        );
        for _ in 0..70 {
            battle.advance(vec![], 0.01);
        }
        assert!(!battle.active[&StateId(2)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .apparition_providers
            .is_empty());
        battle.advance_inputs(
            vec![Input::Cast {
                player: 2,
                card_id: spell,
                target: Point { x: 150., y: 80. },
            }],
            0.01,
        );
        for _ in 0..4 {
            battle.advance(vec![], 0.01);
        }
        battle.advance_inputs(
            vec![Input::Move(Command {
                player: 2,
                target: Point { x: 180., y: 80. },
            })],
            0.01,
        );
        for _ in 0..4 {
            battle.advance(vec![], 0.01);
        }
        let ghost = battle
            .active
            .iter()
            .find_map(|(&id, s)| s.auxiliary_target().map(|_| id))
            .expect("partner teleport must leave an afterimage");
        let p = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "killing_melon".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 6.;
        let card_id = p.data.deck[0].id;
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id,
                target: Point { x: 150., y: 80. },
            }],
            0.01,
        );
        for _ in 0..250 {
            battle.advance(vec![], 0.01);
        }
        assert!(!battle.active.contains_key(&ghost));
        let attacker = battle.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert_eq!(attacker.data.killing_melon_layers, 1, "echo={echo}");
        let retaliation =
            (battle.config.player_attack_damage * 1.6).round() * if echo { 2. } else { 1. };
        assert_eq!(
            attacker.unit.dynamic.health,
            5000. - retaliation,
            "echo={echo}"
        );
    }
}
#[test]
fn teleport_afterimage_same_grade_multiple_hits_only_defeat_once() {
    struct DoubleHit(StateId, Grade);
    impl State for DoubleHit {
        fn grade(&self) -> Grade {
            self.1
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: (0..2)
                    .map(|_| TargetOperation {
                        target: self.0,
                        operation: Modification::Damage {
                            amount: 10.,
                            source: Some(StateId(1)),
                        },
                    })
                    .collect(),
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    for grade in [Grade(1), Grade(2)] {
        let mut cfg = test_config();
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 5000.;
        let mut battle = Battle::new(cfg);
        battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 40., y: 80. };
        let ghost = battle.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
            Point { x: 80., y: 80. },
            Team::B,
            StateId(2),
            54.,
            4.,
            350.,
            3.5,
        )));
        battle.insert_initial(Box::new(DoubleHit(ghost, grade)));
        battle.advance(vec![], 0.01);
        assert_eq!(battle.events.iter().filter(|e| matches!(e.event,crate::cards::CardEvent::AuxiliaryTargetDefeated{target,..} if target==ghost)).count(),1);
        assert!(!battle.active.contains_key(&ghost));
        battle
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .health = 0.;
        for _ in 0..50 {
            battle.advance(vec![], 0.01);
        }
        assert_eq!(
            battle.active[&StateId(1)].unit().unwrap().dynamic.health,
            4946.
        );
    }
}
#[test]
fn freeze_projectile_hits_teleport_afterimage_without_hp() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, position) in [
        (1, Point { x: 40., y: 80. }),
        (2, Point { x: 160., y: 80. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = position;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let ghost = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        Point { x: 100., y: 80. },
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        3.5,
    )));
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "freezing_zone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 180., y: 80. },
        }],
        1. / 60.,
    );
    let mut defeats = 0;
    let mut ice_area = false;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        defeats += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(e.event, crate::cards::CardEvent::AuxiliaryTargetDefeated { target, .. } if target == ghost)).count();
        ice_area |= b
            .snapshot()
            .area_visuals
            .iter()
            .any(|a| a.visual == "freeze_area");
    }
    assert_eq!(defeats, 1);
    assert!(
        ice_area,
        "the ground contact must produce the ordinary ice zone"
    );
    assert_eq!(b.active[&StateId(1)].unit().unwrap().dynamic.health, 4946.);
    assert!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health < 5000.,
        "the projectile must continue through the afterimage to the enemy behind it"
    );
}
#[test]
fn firework_area_defeats_enemy_afterimage_only_once() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    let center = Point { x: 120., y: 80. };
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 180., y: 130. };
    let ghost = battle.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        center,
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        10.,
    )));
    let ally = battle.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        center,
        Team::A,
        StateId(1),
        54.,
        4.,
        350.,
        10.,
    )));
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "explosive_firework".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 7.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: center,
        }],
        1. / 60.,
    );
    let mut defeats = 0;
    for _ in 0..300 {
        battle.advance(vec![], 1. / 60.);
        defeats += battle.events.iter().filter(|e| e.tick + 1 == battle.tick && matches!(e.event, crate::cards::CardEvent::AuxiliaryTargetDefeated { target, .. } if target == ghost)).count();
    }
    assert_eq!(defeats, 1);
    assert!(!battle.active.contains_key(&ghost));
    assert!(battle.active.contains_key(&ally));
    assert_eq!(
        battle.active[&StateId(1)].unit().unwrap().dynamic.health,
        4946.
    );
}
#[test]
fn poison_defeats_echo_afterimage_without_spawning_child() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 190., y: 150. };
    let position = Point { x: 100., y: 80. };
    let ghost = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        position,
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        10.,
    )));
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "slowing_poison".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: position,
        }],
        1. / 60.,
    );
    let mut defeats = 0;
    let mut maximum = 0;
    for _ in 0..300 {
        b.advance(vec![], 1. / 60.);
        defeats += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(e.event, crate::cards::CardEvent::AuxiliaryTargetDefeated { target, .. } if target == ghost)).count();
        maximum = maximum.max(
            b.active
                .values()
                .filter(|s| s.unit_visual_name() == Some("剧毒蜘蛛"))
                .count(),
        );
    }
    assert_eq!(defeats, 1);
    assert_eq!(
        maximum, 0,
        "defeating an echo afterimage must not generate a child"
    );
}
#[test]
fn poison_afterimage_does_not_spawn_child() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 190., y: 150. };
    let position = Point { x: 100., y: 80. };
    let ghost = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        position,
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        10.,
    )));
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "slowing_poison".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: position,
        }],
        1. / 60.,
    );
    let mut defeats = 0;
    let mut maximum = 0;
    for _ in 0..300 {
        b.advance(vec![], 1. / 60.);
        defeats += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(e.event, crate::cards::CardEvent::AuxiliaryTargetDefeated { target, .. } if target == ghost)).count();
        maximum = maximum.max(
            b.active
                .values()
                .filter(|s| s.unit_visual_name() == Some("剧毒蜘蛛"))
                .count(),
        );
    }
    assert_eq!(defeats, 1);
    assert_eq!(maximum, 0, "afterimages must not generate children");
}
#[test]
fn teleport_afterimage_is_defeated_by_actual_area_spell() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 180., y: 130. };
    let ghost = battle.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        Point { x: 120., y: 80. },
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        3.5,
    )));
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "exploding_sand".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 120., y: 80. },
        }],
        0.01,
    );
    let mut defeats = 0;
    for _ in 0..200 {
        battle.advance(vec![], 0.01);
        defeats+=battle.events.iter().filter(|e|e.tick+1==battle.tick && matches!(e.event,crate::cards::CardEvent::AuxiliaryTargetDefeated{target,..} if target==ghost)).count();
    }
    assert_eq!(defeats, 1);
    assert!(!battle.active.contains_key(&ghost));
    assert_eq!(
        battle.active[&StateId(1)].unit().unwrap().dynamic.health,
        4946.
    );
}
#[test]
fn summons_target_and_attack_teleport_afterimage() {
    for kind in [
        "troll",
        "centaur_archer",
        "self_protecting_crab",
        "firework_shooter",
    ] {
        let mut cfg = test_config();
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        let mut battle = Battle::new(cfg);
        for (id, position) in [
            (1, Point { x: 40., y: 40. }),
            (2, Point { x: 180., y: 140. }),
        ] {
            let unit = battle
                .active
                .get_mut(&StateId(id))
                .unwrap()
                .unit_mut()
                .unwrap();
            unit.dynamic.position = position;
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let ghost = battle.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
            Point { x: 100., y: 40. },
            Team::B,
            StateId(2),
            54.,
            4.,
            350.,
            10.,
        )));
        let p = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        let card = p.data.deck[0].id;
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 70., y: 40. },
            }],
            1. / 60.,
        );
        let mut defeats = 0;
        for _ in 0..540 {
            battle.advance(vec![], 1. / 60.);
            defeats += battle.events.iter().filter(|e| e.tick + 1 == battle.tick && matches!(e.event, crate::cards::CardEvent::AuxiliaryTargetDefeated { target, .. } if target == ghost)).count();
        }
        assert_eq!(defeats, 1, "{kind} must defeat the independent target once");
        assert!(!battle.active.contains_key(&ghost));
    }
}
#[test]
fn teleport_afterimage_can_be_hit_by_wizard_basic_attack() {
    let mut cfg = test_config();
    cfg.player_attack_range = 50.;
    cfg.player_max_health = 5000.;
    let mut battle = Battle::new(cfg);
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 40., y: 80. };
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 80. };
    let ghost = battle.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        Point { x: 70., y: 80. },
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        3.5,
    )));
    for _ in 0..150 {
        battle.advance(vec![], 1. / 60.);
    }
    assert!(!battle.active.contains_key(&ghost));
    assert_eq!(
        battle.active[&StateId(1)].unit().unwrap().dynamic.health,
        4946.
    );
}
#[test]
fn teleporter_post_teleport_bonus_only_applies_to_enemy_wizard() {
    struct Animal(Unit);
    impl State for Animal {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn collision_profile(
            &self,
            _: crate::collision::Parameters,
        ) -> Option<crate::collision::Profile> {
            None
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome::default()
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 150.)] {
        let u = battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap();
        u.dynamic.position = Point { x, y: 80. };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    // The caster must be allowed to initiate the phantom move.
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(999));
    let base = battle.active[&StateId(2)].unit().unwrap().base;
    let animal = battle.insert_initial(Box::new(Animal(Unit {
        base,
        dynamic: UnitDynamic {
            position: Point { x: 145., y: 85. },
            facing: 0.,
            health: 5000.,
        },
        modifiers: Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    })));
    let damage = battle.config.card_definitions["exploding_sand"]
        .effect_level_values(18)
        .unwrap()["damage"];
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("teleporter".into());
    p.data.teleporter_next_apparition = true;
    p.data.deck[0].kind = "exploding_sand".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card_id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 70., y: 80. },
        })],
        0.01,
    );
    for _ in 0..4 {
        battle.advance(vec![], 0.01);
    }
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 150., y: 80. },
        }],
        0.01,
    );
    for _ in 0..150 {
        battle.advance(vec![], 0.01);
    }
    assert_eq!(
        battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000. - (damage * 1.07).round()
    );
    assert_eq!(
        battle.active[&animal].unit().unwrap().dynamic.health,
        5000. - damage
    );
}
#[test]
fn teleport_afterimage_physical_body_affects_actual_movement() {
    fn moved(with_ghost: bool) -> f64 {
        let mut cfg = test_config();
        cfg.player_attack_range = 0.;
        let mut battle = Battle::new(cfg);
        battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 50., y: 80. };
        if with_ghost {
            battle.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
                Point { x: 65., y: 80. },
                Team::B,
                StateId(2),
                54.,
                4.,
                350.,
                3.5,
            )));
        }
        battle.advance_inputs(
            vec![Input::Move(Command {
                player: 1,
                target: Point { x: 90., y: 80. },
            })],
            0.25,
        );
        battle.active[&StateId(1)]
            .unit()
            .unwrap()
            .dynamic
            .position
            .x
    }
    let free = moved(false);
    let blocked = moved(true);
    assert!(
        blocked < free - 1e-6,
        "healthless afterimage must still participate in collision: free={free}, blocked={blocked}"
    );
}
#[test]
fn teleporter_phantom_move_clamps_to_configured_distance_and_half() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    let mut battle = Battle::new(cfg);
    let p = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 0., y: 0. };
    p.data.echo = Some("teleporter".into());
    p.data.teleporter_next_apparition = true;
    let expected = crate::geometry::constrain_cast(
        Point { x: 0., y: 0. },
        Point { x: 100., y: 160. },
        100.,
        battle.config.movement_bounds(Team::A),
    );
    battle.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 100., y: 160. },
        })],
        1. / 60.,
    );
    for _ in 0..3 {
        battle.advance(vec![], 1. / 60.);
    }
    let position = battle.active[&StateId(1)].unit().unwrap().dynamic.position;
    assert!(position.distance(expected) < 1e-8);
    assert!((position.length() - 100.).abs() < 1e-8);
}
#[test]
fn killing_melon_miss_still_emits_one_visual_and_never_awards_layer() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    for (id, position) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 150., y: 130. }),
    ] {
        let unit = battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap();
        unit.dynamic.position = position;
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let player = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "killing_melon".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 6.;
    let card_id = player.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 150., y: 80. },
        }],
        0.01,
    );
    for _ in 0..200 {
        battle.advance(vec![], 0.01);
    }
    assert_eq!(
        battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000.
    );
    assert_eq!(
        battle.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .killing_melon_layers,
        0
    );
    assert_eq!(
        battle
            .visual_effects
            .iter()
            .filter(|(_, e)| e.kind == "killing_melon_impact")
            .count(),
        1
    );
}
#[test]
fn killing_melon_credits_only_committed_defeat_with_retained_deck_instance() {
    struct Dummy(Unit);
    impl State for Dummy {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn collision_profile(
            &self,
            _: crate::collision::Parameters,
        ) -> Option<crate::collision::Profile> {
            None
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome::default()
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 50., y: 80. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 130. };
    let base = b.active[&StateId(1)].unit().unwrap().base;
    let target = b.insert_initial(Box::new(Dummy(Unit {
        base,
        dynamic: UnitDynamic {
            position: Point { x: 120., y: 80. },
            facing: 0.,
            health: 100.,
        },
        modifiers: Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    })));
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "killing_melon".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 6.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        0.01,
    );
    for _ in 0..200 {
        b.advance(vec![], 0.01);
    }
    assert!(!b.active.contains_key(&target));
    let owner = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(owner.data.killing_melon_layers, 1);
    assert!(owner.data.deck.iter().any(|c| c.id == card));
}
#[test]
fn killing_melon_same_grade_heal_saves_target_without_awarding_layer() {
    struct Dummy(Unit);
    impl State for Dummy {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn collision_profile(
            &self,
            _: crate::collision::Parameters,
        ) -> Option<crate::collision::Profile> {
            None
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome::default()
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    struct HealOnCurse(StateId);
    impl State for HealOnCurse {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
            if view.iter().any(|(_, s)| {
                s.effect_context()
                    .is_some_and(|c| c.kind == "killing_melon")
                    && s.effect_is_executing(view)
            }) {
                Outcome {
                    finish: true,
                    operations: vec![TargetOperation {
                        target: self.0,
                        operation: Modification::Heal {
                            amount: 800.,
                            source: None,
                        },
                    }],
                    ..Outcome::default()
                }
            } else {
                Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 50., y: 80. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 130. };
    let base = b.active[&StateId(1)].unit().unwrap().base;
    let target = b.insert_initial(Box::new(Dummy(Unit {
        base,
        dynamic: UnitDynamic {
            position: Point { x: 120., y: 80. },
            facing: 0.,
            health: 100.,
        },
        modifiers: Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    })));
    b.insert_initial(Box::new(HealOnCurse(target)));
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "killing_melon".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 6.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        0.01,
    );
    for _ in 0..200 {
        b.advance(vec![], 0.01);
    }
    assert_eq!(b.active[&target].unit().unwrap().dynamic.health, 217.);
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .killing_melon_layers,
        0
    );
}
#[test]
fn killing_melon_spell_copier_kill_credits_owner_for_original_and_flashback() {
    struct Dummy(Unit);
    impl State for Dummy {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn collision_profile(
            &self,
            _: crate::collision::Parameters,
        ) -> Option<crate::collision::Profile> {
            None
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome::default()
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    for (flash, retains_killing_melon, initial_layers) in [
        (false, true, 0),
        (true, true, 0),
        (true, false, 0),
        (false, true, 4),
    ] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["spell_copier".into()];
        cfg.test_card_levels.insert("spell_copier".into(), 18);
        cfg.player_max_health = 5000.;
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut battle = Battle::new(cfg);
        for (id, position) in [
            (1, Point { x: 40., y: 80. }),
            (2, Point { x: 150., y: 130. }),
        ] {
            let unit = battle
                .active
                .get_mut(&StateId(id))
                .unwrap()
                .unit_mut()
                .unwrap();
            unit.dynamic.position = position;
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let base = battle.active[&StateId(1)].unit().unwrap().base;
        let target = battle.insert_initial(Box::new(Dummy(Unit {
            base,
            dynamic: UnitDynamic {
                position: Point { x: 125., y: 80. },
                facing: 0.,
                health: 1000.,
            },
            modifiers: Modifiers::default(),
            team: Team::B,
            kind: UnitKind::Animal,
            height: Height::Ground,
            hit_radius: 5.,
        })));
        let p = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = if flash { "spell_copy" } else { "killing_melon" }.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 6.;
        p.data.killing_melon_layers = initial_layers;
        p.data.deck[1].kind = if retains_killing_melon {
            "killing_melon"
        } else {
            "circling_birds"
        }
        .into();
        p.data.last_spell = Some(player::SpellRecord {
            kind: "killing_melon".into(),
            level: 18,
            base_cost: 6.,
            echo_bonus: 0,
        });
        let card_id = p.data.deck[0].id;
        battle.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 60., y: 80. },
            }],
            0.05,
        );
        battle.advance(vec![], 0.05);
        let spell_copier = battle
            .active
            .iter()
            .find_map(|(&id, s)| (s.unit_visual_name() == Some("spell_copier")).then_some(id))
            .unwrap();
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id,
                target: Point { x: 125., y: 80. },
            }],
            0.05,
        );
        let mut spell_copier_killed = false;
        let mut spell_copier_unboosted = false;
        let mut replacement = None;
        let mut copied_context = None;
        for _ in 0..160 {
            battle.advance(vec![], 0.05);
            if let Some(context) = battle.events.iter().find_map(|event| match &event.event {
                crate::cards::CardEvent::EffectExecuted(c)
                    if c.effect_id == "killing_melon" && c.source == spell_copier =>
                {
                    Some(c.clone())
                }
                _ => None,
            }) {
                copied_context = Some(context);
            }
            spell_copier_killed |= battle.events.iter().any(|event| matches!(&event.event, crate::cards::CardEvent::DamageResolved { source: Some(s), target: t, before, after, .. } if *s == spell_copier && *t == target && *before > 0. && *after <= 0.));
            if initial_layers == 4 && replacement.is_none() && !battle.active.contains_key(&target)
            {
                replacement = Some(battle.insert_initial(Box::new(Dummy(Unit {
                    base,
                    dynamic: UnitDynamic {
                        position: Point { x: 125., y: 80. },
                        facing: 0.,
                        health: 2000.,
                    },
                    modifiers: Modifiers::default(),
                    team: Team::B,
                    kind: UnitKind::Animal,
                    height: Height::Ground,
                    hit_radius: 5.,
                }))));
            }
            spell_copier_unboosted |= battle.events.iter().any(|event| matches!(&event.event, crate::cards::CardEvent::DamageResolved { source: Some(s), target: t, before, after, .. } if *s == spell_copier && Some(*t) == replacement && *before - *after == 683.));
        }
        if initial_layers == 4 {
            assert!(
                spell_copier_unboosted,
                "SpellCopier must not inherit the player's four layers"
            );
        } else {
            assert!(
                spell_copier_killed,
                "SpellCopier did not deliver the actual lethal hit, flash={flash}"
            );
        }
        assert_eq!(
            battle.active[&spell_copier].killing_melon_layers(),
            Some(if initial_layers == 4 { 0 } else { 1 }),
            "SpellCopier keeps her own layers and never inherits the player's layers"
        );
        if !flash && retains_killing_melon && initial_layers == 0 {
            let mut context = copied_context.expect("actual SpellCopier copy must execute");
            let position = battle.active[&spell_copier].unit().unwrap().dynamic.position;
            let direction = if position.x < 100. { 1. } else { -1. };
            context.origin = Some(position);
            context.facing = if direction > 0. {
                0.
            } else {
                std::f64::consts::PI
            };
            let target = battle.insert_initial(Box::new(Dummy(Unit {
                base,
                dynamic: UnitDynamic {
                    position: Point {
                        x: position.x + direction * 25.,
                        y: position.y,
                    },
                    facing: 0.,
                    health: 2000.,
                },
                modifiers: Modifiers::default(),
                team: Team::B,
                kind: UnitKind::Animal,
                height: Height::Ground,
                hit_radius: 5.,
            })));
            battle.enqueue(crate::cards::execute(context).unwrap());
            for _ in 0..4 {
                battle.advance(vec![], 1. / 60.);
            }
            assert_eq!(
                battle.active[&target].unit().unwrap().dynamic.health,
                2000. - 854.,
                "SpellCopier's next effect must use her own first layer"
            );
        }
        assert_eq!(
            battle.active[&StateId(1)]
                .as_any()
                .downcast_ref::<PlayerState>()
                .unwrap()
                .data
                .killing_melon_layers,
            if initial_layers == 4 {
                4
            } else {
                u8::from(retains_killing_melon)
            },
            "flash={flash}, retains_killing_melon={retains_killing_melon}"
        );
    }
}
#[test]
fn three_formal_companions_form_a_valid_duo_loadout() {
    let cfg = BattleConfig::default();
    let mut loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    loadout.companions = ["spell_copier", "resource_painter", "ball_striker"]
        .into_iter()
        .map(|kind| LoadoutCard {
            kind: kind.into(),
            level: 18,
        })
        .collect();
    let b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for id in 1..=4 {
        let p = b.active[&StateId(id)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        let kinds: Vec<_> = p.data.companions.iter().map(|c| c.kind.as_str()).collect();
        assert_eq!(kinds, ["spell_copier", "resource_painter", "ball_striker"]);
    }
}
#[test]
fn robin_entry_marks_multiple_targets_and_tracks_them_independently() {
    let mut cfg = BattleConfig::default();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "ball_striker",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, position) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 110., y: 80. }),
        (3, Point { x: 40., y: 20. }),
        (4, Point { x: 118., y: 84. }),
    ] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = position;
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        unit.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
    }
    let initial: Vec<_> = [2, 4]
        .into_iter()
        .map(|id| b.active[&StateId(id)].unit().unwrap().dynamic.health)
        .collect();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let card_id = p.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id,
            target: Point { x: 110., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let id = b
        .active
        .iter()
        .find(|(_, s)| {
            s.effect_context().is_some_and(|c| c.kind == "ball_striker") && s.unit().is_some()
        })
        .map(|(id, _)| *id)
        .unwrap();
    let robin = b.active.get_mut(&id).unwrap().unit_mut().unwrap();
    assert_eq!(robin.kind, UnitKind::Companion);
    assert!((robin.dynamic.position.x - 60.).abs() < 1e-6);
    robin
        .modifiers
        .register(StateId(998), 0, Modifier::BlockAttack, false);
    robin
        .modifiers
        .register(StateId(998), 1, Modifier::BlockMove, false);
    for _ in 0..80 {
        b.advance(vec![], 1. / 60.);
    }
    for (id, before) in [2, 4].into_iter().zip(&initial) {
        assert_eq!(
            b.active[&StateId(id)].unit().unwrap().dynamic.health,
            before - 101.
        );
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 160., y: 80. };
    b.active
        .get_mut(&StateId(4))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 110. };
    for _ in 0..230 {
        b.advance(vec![], 1. / 60.);
    }
    for (id, before) in [2, 4].into_iter().zip(&initial) {
        assert_eq!(
            b.active[&StateId(id)].unit().unwrap().dynamic.health,
            before - 303.,
            "each original mark receives an independent 202-point follow-up"
        );
    }
}
#[test]
fn dragon_attack_locks_world_position_and_hits_area() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, position) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 110., y: 80. }),
        (3, Point { x: 40., y: 20. }),
        (4, Point { x: 175., y: 140. }),
    ] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = position;
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        unit.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "fire_breathing_dragon".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 6.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    let mut launched = false;
    for _ in 0..400 {
        b.advance(vec![], 1. / 60.);
        if b.active.values().any(|s| {
            s.moving_visual()
                .is_some_and(|(_, _, name)| name == "dragon_orb")
        }) {
            launched = true;
            break;
        }
    }
    assert!(launched, "dragon must emit a fixed-destination attack");
    let dragon = b
        .active
        .values()
        .find(|s| {
            s.effect_context()
                .is_some_and(|c| c.kind == "fire_breathing_dragon")
                && s.unit().is_some()
        })
        .unwrap()
        .unit()
        .unwrap();
    assert_eq!(dragon.base.max_health, 664.);
    assert!(
        matches!(dragon.height, Height::Air),
        "the dragon is an airborne unit"
    );
    assert_eq!(dragon.base.attack_damage, 108.);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 170., y: 140. };
    b.active
        .get_mut(&StateId(4))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 110., y: 80. };
    b.active
        .get_mut(&StateId(4))
        .unwrap()
        .unit_mut()
        .unwrap()
        .height = Height::Air;
    let before2 = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let before4 = b.active[&StateId(4)].unit().unwrap().dynamic.health;
    for _ in 0..30 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        before2,
        "original target moved away from locked point"
    );
    assert_eq!(
        b.active[&StateId(4)].unit().unwrap().dynamic.health,
        before4 - 108.,
        "new enemy entering the locked area is hit"
    );
}
#[test]
fn monster_book_attack_complete_period_is_point_eight_seconds() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 105.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "one_book".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let book = b
        .active
        .iter()
        .find(|(_, s)| {
            s.effect_context().is_some_and(|c| c.kind == "one_book") && s.unit().is_some()
        })
        .map(|(id, _)| *id)
        .unwrap();
    let mut hits = Vec::new();
    for _ in 0..300 {
        b.advance(vec![], 1. / 60.);
        if let Some(hit) = b.events.iter().find(|e| matches!(&e.event, crate::cards::CardEvent::DamageResolved { source: Some(source), target, before, after, .. } if *source == book && *target == StateId(2) && after < before) && hits.last() != Some(&e.tick)) { hits.push(hit.tick); }
        if hits.len() >= 3 {
            break;
        }
    }
    assert_eq!(hits.len(), 3);
    for pair in hits.windows(2) {
        assert!(((pair[1] - pair[0]) as f64 / 60. - 0.8).abs() <= 2. / 60.);
    }
}
#[test]
fn book_discounts_stack_to_zero_and_clear_when_used() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    cfg.mana_regen_interval = 1e12;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let commands = {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        for card in p.data.deck.iter_mut().take(4) {
            card.kind = "one_book".into();
            card.level = 18;
            card.cost = 3.;
        }
        p.data.deck[4].kind = "three_books".into();
        p.data.deck[4].level = 18;
        p.data.deck[4].cost = 7.;
        p.data
            .deck
            .iter()
            .take(5)
            .map(|c| Input::Cast {
                player: 1,
                card_id: c.id,
                target: p.unit.dynamic.position,
            })
            .collect()
    };
    b.advance_inputs(commands, 0.01);
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(
        (p.data.mana - 18.).abs() < 1e-8,
        "four singles cost 12 and triple reaches zero"
    );
    let triple = p
        .data
        .deck
        .iter()
        .find(|c| c.kind == "three_books")
        .unwrap();
    assert!(!triple.parameters.contains_key("book_discount"));
    assert_eq!(p.data.resolve_card(triple, &b.config).unwrap().cost, 7.);
}
#[test]
fn three_books_discount_single_instances_to_zero_without_leaking() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    cfg.mana_regen_interval = 1e12;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let commands = {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        for card in p.data.deck.iter_mut().take(3) {
            card.kind = "three_books".into();
            card.level = 18;
            card.cost = 7.;
        }
        for card in p.data.deck.iter_mut().skip(3).take(2) {
            card.kind = "one_book".into();
            card.level = 18;
            card.cost = 3.;
        }
        p.data
            .deck
            .iter()
            .take(5)
            .map(|c| Input::Cast {
                player: 1,
                card_id: c.id,
                target: p.unit.dynamic.position,
            })
            .collect()
    };
    b.advance_inputs(commands, 0.01);
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(
        (p.data.mana - 9.).abs() < 1e-8,
        "three triples cost 21 and both singles cost zero"
    );
    for card in p.data.deck.iter().filter(|c| c.kind == "one_book") {
        assert!(!card.parameters.contains_key("book_discount"));
        assert_eq!(p.data.resolve_card(card, &b.config).unwrap().cost, 3.);
    }
    let other = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(other
        .data
        .deck
        .iter()
        .all(|c| !c.parameters.contains_key("book_discount")));
}
#[test]
fn monster_book_charge_pushes_without_charge_damage() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 115.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        unit.modifiers
            .register(StateId(999), 1, Modifier::BlockMove, false);
    }
    let id = {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "one_book".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        p.data.deck[0].id
    };
    let enemy_card = {
        let p = b
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "disarming".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        p.data.deck[0].id
    };
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 160., y: 80. },
            },
            Input::Cast {
                player: 2,
                card_id: enemy_card,
                target: Point { x: 50., y: 80. },
            },
        ],
        0.01,
    );
    for _ in 0..35 {
        b.advance(vec![], 0.02);
    }
    let target = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(
        target.dynamic.health, hp,
        "charge itself has no confirmed damage"
    );
    let enemy = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(
        enemy.data.casting.is_some(),
        "charge must not interrupt casting"
    );
    assert!(
        target.dynamic.position.x > 115.,
        "charge should push target: {:?}",
        target.dynamic.position
    );
}
#[test]
fn three_books_have_independent_charge_trajectories() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let id = {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x: 30., y: 80. };
        p.data.deck[0].kind = "three_books".into();
        p.data.deck[0].cost = 7.;
        p.data.deck[0].level = 18;
        p.data.deck[0].id
    };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 90., y: 80. },
        }],
        0.01,
    );
    for _ in 0..15 {
        b.advance(vec![], 0.02);
    }
    let positions: Vec<_> = b
        .active
        .values()
        .filter(|s| s.effect_context().is_some_and(|c| c.kind == "three_books"))
        .filter_map(|s| s.unit().map(|u| u.dynamic.position))
        .collect();
    assert_eq!(positions.len(), 3);
    assert!(positions.iter().all(|p| p.x > 30.));
    assert!(
        positions.iter().any(|p| p.y < 79.) && positions.iter().any(|p| p.y > 81.),
        "side books must not share the center trajectory: {positions:?}"
    );
}
#[test]
fn monster_books_charge_and_apply_hand_discount_in_real_battle() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let (id, origin) = {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x: 20., y: 80. };
        for (slot, kind, cost) in [(0, "one_book", 3.), (1, "three_books", 7.)] {
            p.data.deck[slot].kind = kind.into();
            p.data.deck[slot].level = 18;
            p.data.deck[slot].cost = cost;
        }
        (p.data.deck[0].id, p.unit.dynamic.position)
    };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 90., y: 80. },
        }],
        0.01,
    );
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    let triple = p
        .data
        .deck
        .iter()
        .take(4)
        .find(|c| c.kind == "three_books")
        .unwrap();
    assert_eq!(p.data.resolve_card(triple, &b.config).unwrap().cost, 5.);
    b.advance(vec![], 0.01);
    b.advance(vec![], 0.01);
    for _ in 0..10 {
        b.advance(vec![], 0.02);
    }
    let book = b
        .active
        .values()
        .find(|s| s.effect_context().is_some_and(|c| c.kind == "one_book") && s.unit().is_some())
        .unwrap();
    let unit = book.unit().unwrap();
    assert_eq!(unit.base.max_health, 516.);
    assert_eq!(unit.base.attack_damage, 23.);
    assert!(
        unit.dynamic.position.x > origin.x + 1.,
        "book should charge toward the requested point"
    );
}
#[test]
fn summon_groups_share_capacity_across_effects_and_separate_aliases() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 100.;
    cfg.mana_max = 100.;
    cfg.mana_regen_interval = 1e12;
    let mut troll = cfg.card_definitions["troll"].clone();
    troll.summon_count_group = Some("shared".into());
    cfg.card_definitions.insert("troll".into(), troll.clone());
    let mut centaur = cfg.card_definitions["centaur_archer"].clone();
    centaur.summon_count_group = Some("shared".into());
    centaur.parameters.insert("summon_team_limit".into(), 4.);
    cfg.card_definitions
        .insert("centaur_archer".into(), centaur);
    troll.kind = "troll_other_group".into();
    troll.summon_count_group = Some("other".into());
    cfg.card_definitions.insert(troll.kind.clone(), troll);
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let mut inputs = Vec::new();
    for (id, kinds) in [
        (1, vec!["troll", "centaur_archer", "troll"]),
        (3, vec!["centaur_archer", "troll", "troll_other_group"]),
    ] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        for (card, kind) in p.data.deck.iter_mut().zip(kinds) {
            card.kind = kind.into();
            card.level = 18;
            card.cost = 3.;
            inputs.push(Input::Cast {
                player: id as usize,
                card_id: card.id,
                target: p.unit.dynamic.position,
            });
        }
    }
    b.advance_inputs(inputs, 0.01);
    let contexts: Vec<_> = b
        .active
        .values()
        .chain(b.pending.values())
        .filter_map(|s| s.effect_context())
        .collect();
    assert_eq!(
        contexts
            .iter()
            .filter(|c| c.kind == "troll" || c.kind == "centaur_archer")
            .count(),
        4
    );
    assert_eq!(
        contexts
            .iter()
            .filter(|c| c.kind == "troll_other_group")
            .count(),
        1
    );
    let mana: f64 = [1, 3]
        .into_iter()
        .map(|id| {
            b.active[&StateId(id)]
                .as_any()
                .downcast_ref::<PlayerState>()
                .unwrap()
                .data
                .mana
        })
        .sum();
    assert!(
        (mana - 185.).abs() < 1e-8,
        "only the rejected summon must avoid payment"
    );
}
#[test]
fn troll_team_limit_counts_both_players_and_same_tick_summons() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 100.;
    cfg.mana_max = 100.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let mut inputs = Vec::new();
    for (id, count) in [(1, 3), (3, 2)] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        for card in p.data.deck.iter_mut().take(count) {
            card.kind = "troll".into();
            card.level = 18;
            card.cost = 5.;
            inputs.push(Input::Cast {
                player: id as usize,
                card_id: card.id,
                target: p.unit.dynamic.position,
            });
        }
    }
    b.advance_inputs(inputs, 0.01);
    let mana: f64 = [1, 3]
        .into_iter()
        .map(|id| {
            b.active[&StateId(id)]
                .as_any()
                .downcast_ref::<PlayerState>()
                .unwrap()
                .data
                .mana
        })
        .sum();
    assert!(
        (mana - 180.).abs() < 1e-8,
        "the rejected fifth summon must not charge"
    );
    let count = b
        .active
        .values()
        .chain(b.pending.values())
        .filter(|s| s.effect_context().is_some_and(|c| c.effect_id == "troll"))
        .count();
    assert_eq!(count, 4);
    let enemy = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    enemy.data.deck[0].kind = "troll".into();
    enemy.data.deck[0].level = 18;
    enemy.data.deck[0].cost = 5.;
    let card = enemy.data.deck[0].id;
    let target = enemy.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: card,
            target,
        }],
        0.01,
    );
    let count = b
        .active
        .values()
        .chain(b.pending.values())
        .filter(|s| s.effect_context().is_some_and(|c| c.effect_id == "troll"))
        .count();
    assert_eq!(count, 5, "the opposing team has its own summon capacity");
}
#[test]
fn stone_summon_formation_taunt_and_protection() {
    struct Hit(StateId);
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: self.0,
                    operation: Modification::Damage {
                        amount: 100.,
                        source: Some(StateId(2)),
                    },
                }],
                finish: true,
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 100.;
    let mut b = Battle::new(cfg);
    for (id, position) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 120., y: 55. }),
    ] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = position;
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "self_protecting_statue".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 6.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 90., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let stones: Vec<_> = b
        .active
        .iter()
        .filter(|(_, s)| {
            s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|c| c.effect_id == "self_protecting_statue")
        })
        .map(|(&id, s)| (id, s.unit().unwrap().dynamic.position))
        .collect();
    assert_eq!(stones.len(), 2);
    assert!(stones
        .iter()
        .any(|(_, p)| p.distance(Point { x: 90., y: 55. }) < 2.));
    assert!(stones
        .iter()
        .any(|(_, p)| p.distance(Point { x: 90., y: 105. }) < 2.));
    let stone = stones
        .iter()
        .min_by(|a, b| a.1.y.total_cmp(&b.1.y))
        .unwrap()
        .0;
    let enemy = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(enemy.unit.modifiers.forced_attack_target(), Some(stone));
    assert!(enemy.unit.effective().block_cast);
    assert_eq!(enemy.attack.target, Some(stone));
    assert_eq!(b.active[&stone].unit().unwrap().base.max_health, 692.);
    let other = stones.iter().find(|(id, _)| *id != stone).unwrap().0;
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy
        .modifiers
        .register(StateId(987), 0, Modifier::ForcedAttackTarget(other), true);
    enemy.dynamic.position = Point { x: 120., y: 105. };
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let enemy = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(
        enemy.attack.target,
        Some(other),
        "the nearest active taunter takes precedence"
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(987));
    b.insert_initial(Box::new(Hit(stone)));
    b.advance(vec![], 1. / 60.);
    assert_eq!(b.active[&stone].unit().unwrap().dynamic.health, 691.);
    for _ in 0..245 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active[&StateId(2)]
        .unit()
        .unwrap()
        .modifiers
        .forced_attack_target()
        .is_none());
    assert_eq!(
        b.active[&stone]
            .unit()
            .unwrap()
            .effective()
            .damage_taken_multiplier,
        1.
    );
}
#[test]
fn player_clone_virtual_apparition_uses_actual_delta_without_extra_afterimage() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 30., y: 80. };
    p.data.deck[0].kind = "player_clone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 180., y: 80. };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 70., y: 120. },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let clone = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some_and(|u| u.kind == UnitKind::Clone))
        .unwrap()
        .0;
    let start = b.active[&clone].unit().unwrap().dynamic.position;
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("teleporter".into());
    p.data.teleporter_next_apparition = true;
    let moves = p.data.move_cards;
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 50., y: 80. },
        })],
        1. / 60.,
    );
    for _ in 0..8 {
        b.advance(vec![], 1. / 60.);
    }
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(p.unit.dynamic.position, Point { x: 50., y: 80. });
    assert_eq!(p.data.move_cards, moves - 1);
    assert!(
        b.active[&clone]
            .unit()
            .unwrap()
            .dynamic
            .position
            .distance(start + Point { x: 20., y: 0. })
            < 1e-6
    );
    assert_eq!(
        b.active
            .values()
            .filter(|s| s.as_any().is::<crate::cards::afterimage::Afterimage>())
            .count(),
        1,
        "only the real player's apparition leaves an afterimage"
    );
}
#[test]
fn teleporting_companion_follows_owner_not_player_clone_clone_without_extra_resources() {
    let mut cfg = test_config();
    cfg.card_definitions
        .get_mut("teleporting_companion")
        .unwrap()
        .parameters
        .insert("first".into(), 100.);
    cfg.test_companions = vec!["teleporting_companion".into()];
    cfg.test_card_levels
        .insert("teleporting_companion".into(), 18);
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 40., y: 80. };
    p.data.companion_elapsed = p.data.companion_duration;
    p.data.deck[0].kind = "player_clone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    let companion = p.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 65., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..80 {
        b.advance(vec![], 1. / 60.);
    }
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 20., y: 40. };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 100., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..8 {
        b.advance(vec![], 1. / 60.);
    }
    let partner = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("teleporting_companion"))
        .unwrap()
        .0;
    let clone = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some_and(|u| u.kind == UnitKind::Clone))
        .unwrap()
        .0;
    b.active
        .get_mut(&partner)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 65., y: 80. };
    b.active
        .get_mut(&clone)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 100., y: 80. };
    let moves = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .move_cards;
    for _ in 0..20 {
        b.advance(vec![], 1. / 60.);
    }
    let pos = b.active[&partner].unit().unwrap().dynamic.position;
    assert!(
        pos.x < 62.,
        "partner must follow the owner rather than the closer clone, got {pos:?}"
    );
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .move_cards,
        moves
    );
    assert_eq!(
        b.active
            .values()
            .filter(|s| s.as_any().is::<crate::cards::afterimage::Afterimage>())
            .count(),
        0
    );
    let clone_before = b.active[&clone].unit().unwrap().dynamic.position;
    let partner_before = b.active[&partner].unit().unwrap().dynamic.position;
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("teleporter".into());
    p.data.teleporter_next_apparition = true;
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 5., y: 40. },
        })],
        1. / 60.,
    );
    let mut exact_teleport_seen = false;
    for _ in 0..20 {
        b.advance(vec![], 1. / 60.);
        exact_teleport_seen |= b.active[&clone]
            .unit()
            .unwrap()
            .dynamic
            .position
            .distance(clone_before + Point { x: -15., y: 0. })
            < 1e-6;
    }
    let clone_after = b.active[&clone].unit().unwrap().dynamic.position;
    let partner_after = b.active[&partner].unit().unwrap().dynamic.position;
    assert!(
            exact_teleport_seen,
            "clone must receive the actual teleport displacement: before={clone_before:?}, after={clone_after:?}, player={:?}",
            b.active[&StateId(1)].unit().unwrap().dynamic.position
        );
    assert!(
        partner_after.x < partner_before.x,
        "partner must continue toward its owner"
    );
    // Ordinary move-card spending settles when its existing window ends.
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .move_cards,
        moves - 1
    );
    assert_eq!(
        b.active
            .values()
            .filter(|s| s.as_any().is::<crate::cards::afterimage::Afterimage>())
            .count(),
        1,
        "only the player's teleport creates an afterimage"
    );
}
#[test]
fn healer_clones_heal_other_allies_but_not_owner_or_each_other() {
    let mut cfg = BattleConfig::default();
    cfg.player_max_health = 5000.;
    cfg.duo.health_multiplier = 1.;
    cfg.mana_initial = 100.;
    cfg.mana_max = 100.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_damage = 43.;
    let mut deck = setup(
        &[
            "player_clone",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    deck.echo = Some("healer".into());
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| deck.clone())).unwrap();
    for (id, pos) in [
        (1, Point { x: 40., y: 80. }),
        (2, Point { x: 210., y: 30. }),
        (3, Point { x: 65., y: 80. }),
        (4, Point { x: 210., y: 150. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = pos;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 4900.;
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 4900.;
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    for card in p.data.deck.iter_mut().take(2) {
        card.kind = "player_clone".into();
        card.level = 18;
        card.cost = 4.;
    }
    let ids = [p.data.deck[0].id, p.data.deck[1].id];
    b.advance_inputs(
        ids.into_iter()
            .enumerate()
            .map(|(i, card_id)| Input::Cast {
                player: 1,
                card_id,
                target: Point {
                    x: 70.,
                    y: 60. + 40. * i as f64,
                },
            })
            .collect(),
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let clones: Vec<_> = b
        .active
        .iter()
        .filter(|(_, s)| {
            s.unit().is_some_and(|u| u.kind == UnitKind::Clone)
                && s.effect_context().is_some_and(|c| c.owner == 1)
        })
        .map(|(&id, _)| id)
        .collect();
    assert_eq!(clones.len(), 2);
    for id in &clones {
        b.active
            .get_mut(id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .health = 400.;
    }
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(3)].unit().unwrap().dynamic.health >= 4938. {
            break;
        }
    }
    assert_eq!(
        b.active[&StateId(3)].unit().unwrap().dynamic.health,
        4938.,
        "two independent clone heals use their inherited attack"
    );
    assert_eq!(
        b.active[&StateId(1)].unit().unwrap().dynamic.health,
        4900.,
        "the owning player is excluded"
    );
    assert!(
        clones
            .iter()
            .all(|id| b.active[id].unit().unwrap().dynamic.health == 386.),
        "clones pay one attack cost and cannot heal one another"
    );
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .attack
            .healer_commits,
        2,
        "both actual clone attacks contribute once"
    );
}
#[test]
fn healer_cannot_heal_own_player_clone_clone() {
    let mut cfg = test_config();
    cfg.player_attack_range = 50.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("healer".into());
    p.unit.dynamic.position = Point { x: 30., y: 80. };
    p.unit.dynamic.health = 4900.;
    p.data.deck[0].kind = "player_clone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 180., y: 80. };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let clone = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some_and(|u| u.kind == UnitKind::Clone))
        .unwrap()
        .0;
    b.active
        .get_mut(&clone)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 300.;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&clone].unit().unwrap().dynamic.health, 300.);
    assert_eq!(b.active[&StateId(1)].unit().unwrap().dynamic.health, 4900.);
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .attack
            .healer_commits,
        0
    );
}
#[test]
fn five_cost_animal_strengthener_real_loadout_initial_preview_is_private_and_stable() {
    let mut cfg = BattleConfig::default();
    cfg.battle_seed = Some(123);
    let mut deck = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    deck.echo = Some("five_cost_animal_strengthener".into());
    let mut b = Battle::with_loadouts(cfg, [deck.clone(), deck]).unwrap();
    let first = b.snapshot().for_player(1).private.unwrap();
    assert_eq!(first.echo.as_deref(), Some("five_cost_animal_strengthener"));
    assert_eq!(first.five_cost_animal_strengthener_pieces.as_ref().unwrap().len(), 0);
    let preview = first
        .five_cost_animal_strengthener_preview
        .expect("preview must exist before the first spell");
    assert!(["knight", "bishop", "castle"].contains(&preview));
    for _ in 0..30 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.snapshot().for_player(1).private.unwrap().five_cost_animal_strengthener_preview,
        Some(preview)
    );
    let a = serde_json::to_value(b.snapshot().for_player(1)).unwrap();
    assert!(a["players"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p.get("five_cost_animal_strengthener_pieces").is_none() && p.get("five_cost_animal_strengthener_preview").is_none()));
}
#[test]
fn five_cost_animal_strengthener_single_summon_receives_three_distinct_real_effects() {
    use crate::player::FiveCostAnimalStrengthenerPiece::{Bishop, Castle, Knight};
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("five_cost_animal_strengthener".into());
    p.data.five_cost_animal_strengthener.lit = vec![Knight, Bishop, Castle];
    p.data.five_cost_animal_strengthener.preview = Some(Knight);
    p.data.deck[0].kind = "troll".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 100., y: 80. };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 65., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..7 {
        b.advance(vec![], 1. / 60.);
    }
    let troll = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.unit().is_some() && s.effect_context().is_some_and(|ctx| ctx.kind == "troll")
        })
        .unwrap()
        .0;
    let u = b.active[&troll].unit().unwrap();
    assert_eq!(u.modifiers.shield_total(), 243.);
    assert_eq!(u.modifiers.five_cost_animal_strengthener_bishops.len(), 1);
    assert!(b
        .active
        .values()
        .any(|s| s
            .as_any()
            .is::<crate::cards::five_cost_animal_strengthener::Knights>()));
    assert!(b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .five_cost_animal_strengthener
        .lit
        .is_empty());
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < 5000. {
            break;
        }
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        4716.,
        "the awarded knight must deal its own damage"
    );
}
#[test]
fn five_cost_animal_strengthener_summon_consumes_one_batch_and_distributes_to_independent_units() {
    use crate::player::FiveCostAnimalStrengthenerPiece::{Bishop, Castle, Knight};
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("five_cost_animal_strengthener".into());
    p.data.five_cost_animal_strengthener.lit = vec![Bishop, Bishop, Castle];
    p.data.five_cost_animal_strengthener.preview = Some(Knight);
    p.data.five_cost_animal_strengthener.stored_mana = 5.;
    p.data.deck[0].kind = "six_spiders".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 65., y: 80. },
        }],
        1. / 60.,
    );
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(
        p.data.five_cost_animal_strengthener.lit,
        vec![Knight],
        "stored mana must fill the next batch, not the current summon"
    );
    for _ in 0..8 {
        b.advance(vec![], 1. / 60.);
    }
    let spiders: Vec<_> = b
        .active
        .iter()
        .filter(|(_, s)| {
            s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|ctx| ctx.kind == "six_spiders")
        })
        .map(|(&id, _)| id)
        .collect();
    assert_eq!(spiders.len(), 6);
    assert_eq!(
        b.active[&spiders[0]]
            .unit()
            .unwrap()
            .modifiers
            .five_cost_animal_strengthener_bishops
            .len(),
        1
    );
    assert_eq!(
        b.active[&spiders[0]]
            .unit()
            .unwrap()
            .modifiers
            .shield_total(),
        243.
    );
    assert_eq!(
        b.active[&spiders[1]]
            .unit()
            .unwrap()
            .modifiers
            .five_cost_animal_strengthener_bishops
            .len(),
        1
    );
    assert_eq!(
        b.active[&spiders[1]]
            .unit()
            .unwrap()
            .modifiers
            .shield_total(),
        0.
    );
    for id in &spiders[2..] {
        let u = b.active[id].unit().unwrap();
        assert!(u.modifiers.five_cost_animal_strengthener_bishops.is_empty());
        assert_eq!(u.modifiers.shield_total(), 0.);
    }
}
#[test]
fn five_cost_animal_strengthener_preserves_batch_for_nonunit_control_immune_carrot_pending_rule_confirmation() {
    use crate::player::FiveCostAnimalStrengthenerPiece::Knight;
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("five_cost_animal_strengthener".into());
    p.data.five_cost_animal_strengthener.lit = vec![Knight];
    p.data.deck[0].kind = "control_immune_carrot".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(p.unit.base.max_health, 5454.);
    assert_eq!(p.data.five_cost_animal_strengthener.lit, vec![Knight]);
    assert!(!b
        .active
        .values()
        .any(|s| s
            .as_any()
            .is::<crate::cards::five_cost_animal_strengthener::Knights>()));
}
#[test]
fn five_cost_animal_strengthener_bishop_slingshot_misses_do_not_consume_attack_charges() {
    use crate::player::FiveCostAnimalStrengthenerPiece::Bishop;
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    let mut b = Battle::new(cfg);
    for (id, x, y) in [(1, 50., 80.), (2, 150., 135.)] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("five_cost_animal_strengthener".into());
    p.data.five_cost_animal_strengthener.lit = vec![Bishop];
    p.data.deck[0].kind = "slingshot".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 20., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let sling = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("弹弓"))
        .unwrap()
        .0;
    for _ in 0..270 {
        b.advance(vec![], 1. / 60.);
    }
    let u = b.active[&sling].unit().unwrap();
    assert_eq!(u.dynamic.health, 512.);
    assert_eq!(u.modifiers.five_cost_animal_strengthener_bishops.front().unwrap().1, 3);
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 5000.);
}
#[test]
fn five_cost_animal_strengthener_bishop_fire_crab_consumes_once_per_window_and_applies_ten_percent_between() {
    use crate::player::FiveCostAnimalStrengthenerPiece::Bishop;
    let mut cfg = test_config();
    cfg.player_max_health = 10000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("five_cost_animal_strengthener".into());
    p.data.five_cost_animal_strengthener.lit = vec![Bishop];
    p.data.deck[0].kind = "self_protecting_crab".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 100., y: 80. };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let crab = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|c| c.kind == "self_protecting_crab")
        })
        .unwrap()
        .0;
    let mut hits = Vec::new();
    for _ in 0..600 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                source: Some(source),
                target: StateId(2),
                before,
                after,
                ..
            } = e.event
            {
                if source == crab && hits.last().is_none_or(|(_, tick)| *tick != e.tick) {
                    hits.push((before - after, e.tick));
                }
            }
        }
        if hits.iter().filter(|h| h.0 == 253.).count() >= 2 {
            break;
        }
    }
    assert!(hits.len() >= 3, "{hits:?}");
    assert_eq!(hits[0].0, 253.);
    assert_eq!(hits[1].0, 74.);
    let second_full = hits.iter().skip(1).find(|h| h.0 == 253.).unwrap();
    assert!(
        second_full.1 - hits[0].1 >= 120,
        "full bonus must not recur inside two seconds: {hits:?}"
    );
    assert_eq!(
        b.active[&crab]
            .unit()
            .unwrap()
            .modifiers
            .five_cost_animal_strengthener_bishops
            .front()
            .unwrap()
            .1,
        1
    );
}
#[test]
fn five_cost_animal_strengthener_bishop_sling_round_consumes_once_and_retains_ten_percent_for_later_hits() {
    use crate::player::FiveCostAnimalStrengthenerPiece::Bishop;
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 150.)] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y: 80. };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("five_cost_animal_strengthener".into());
    p.data.five_cost_animal_strengthener.lit = vec![Bishop];
    p.data.deck[0].kind = "slingshot".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 20., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let sling = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("弹弓"))
        .unwrap()
        .0;
    let mut hits = Vec::new();
    for _ in 0..300 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                source: Some(source),
                target: StateId(2),
                before,
                after,
                ..
            } = e.event
            {
                if source == sling && hits.last().is_none_or(|(_, tick)| *tick != e.tick) {
                    hits.push((before - after, e.tick));
                }
            }
        }
        if hits.len() >= 5 {
            break;
        }
    }
    assert_eq!(
        hits.iter().map(|h| h.0).collect::<Vec<_>>(),
        vec![258., 94., 109., 124., 153.]
    );
    let tokens = &b.active[&sling].unit().unwrap().modifiers.five_cost_animal_strengthener_bishops;
    assert_eq!(tokens.len(), 1);
    assert_eq!(
        tokens.front().unwrap().1,
        2,
        "a five-hit round consumes one bishop use"
    );
    for _ in 0..1600 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                source: Some(source),
                target: StateId(2),
                before,
                after,
                ..
            } = e.event
            {
                if source == sling && hits.last().is_none_or(|(_, tick)| *tick != e.tick) {
                    hits.push((before - after, e.tick));
                }
            }
        }
        if hits.len() >= 15 {
            break;
        }
    }
    assert_eq!(
        hits.iter()
            .skip(10)
            .take(5)
            .map(|h| h.0)
            .collect::<Vec<_>>(),
        vec![258., 94., 109., 124., 153.],
        "the last bishop's follow-up bonus must survive exhaustion during its round"
    );
    assert!(b.active[&sling]
        .unit()
        .unwrap()
        .modifiers
        .five_cost_animal_strengthener_bishops
        .is_empty());
}
#[test]
fn five_cost_animal_strengthener_bishop_and_flock_consume_one_guard_per_composite_attack() {
    use crate::player::FiveCostAnimalStrengthenerPiece::Bishop;
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("five_cost_animal_strengthener".into());
    p.data.five_cost_animal_strengthener.lit = vec![Bishop];
    p.data.deck[0].kind = "centaur_archer".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let summon = p.data.deck[0].id;
    let enemy = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    enemy.unit.dynamic.position = Point { x: 120., y: 80. };
    enemy.data.deck[0].kind = "protective_bird".into();
    enemy.data.deck[0].level = 18;
    enemy.data.deck[0].cost = 4.;
    let flock = enemy.data.deck[0].id;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: summon,
                target: Point { x: 60., y: 80. },
            },
            Input::Cast {
                player: 2,
                card_id: flock,
                target: Point { x: 120., y: 80. },
            },
        ],
        1. / 60.,
    );
    for _ in 0..240 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < 5000. {
            break;
        }
    }
    let u = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(
        u.dynamic.health, 4865.5,
        "the whole 70+199 hit receives one 50% reduction"
    );
    assert_eq!(
        u.modifiers.bird_flocks.values().next().unwrap().0,
        5,
        "one attack must consume exactly one bird"
    );
}
#[test]
fn five_cost_animal_strengthener_bishop_retains_distinct_projectile_components_until_collision() {
    use crate::player::FiveCostAnimalStrengthenerPiece::Bishop;
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("five_cost_animal_strengthener".into());
    p.data.five_cost_animal_strengthener.lit = vec![Bishop];
    p.data.deck[0].kind = "centaur_archer".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 120., y: 80. };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    let mut components = false;
    for _ in 0..240 {
        b.advance(vec![], 1. / 60.);
        components |= b.active.values().any(|s| {
            s.as_any()
                .downcast_ref::<crate::projectile::Projectile>()
                .is_some_and(|p| {
                    p.visual == "centaur_arrow" && p.damage == 70. && p.attack_bonus == 199.
                })
        });
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < 5000. {
            break;
        }
    }
    assert!(
        components,
        "flight must retain separate base and bishop values"
    );
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4731.);
}
#[test]
fn five_cost_animal_strengthener_knight_keeps_last_locked_position_after_target_dies() {
    struct Lethal;
    impl State for Lethal {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: StateId(2),
                    operation: Modification::Damage {
                        amount: 100_000.,
                        source: Some(StateId(1)),
                    },
                }],
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = BattleConfig::default();
    cfg.player_max_health = 5000.;
    cfg.duo.health_multiplier = 1.;
    cfg.player_attack_range = 0.;
    let deck = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| deck.clone())).unwrap();
    for (id, x, y) in [
        (1, 80., 80.),
        (2, 150., 80.),
        (3, 40., 130.),
        (4, 210., 130.),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(4))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(998), 0, Modifier::Invisible, false);
    let knight = b.enqueue(Box::new(
        crate::cards::five_cost_animal_strengthener::Knights::new(
            StateId(1),
            1,
            Team::A,
            284.,
            1,
            7,
            Point { x: 80., y: 80. },
        ),
    ));
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active.contains_key(&knight));
    b.insert_initial(Box::new(Lethal));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active[&StateId(2)].is_dead());
    let target = b.active.get_mut(&StateId(4)).unwrap().unit_mut().unwrap();
    target.dynamic.position = Point { x: 160., y: 80. };
    target.modifiers.remove_source(StateId(998));
    let mut closest = f64::INFINITY;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        if let Some((point, _, _)) = b.active.get(&knight).and_then(|s| s.moving_visual()) {
            closest = closest.min(point.distance(Point { x: 150., y: 80. }));
        }
        if b.active[&StateId(4)].unit().unwrap().dynamic.health < 5000. {
            break;
        }
    }
    assert!(
        closest < 5.,
        "knight must continue toward the old target location: {closest}"
    );
    assert_eq!(b.active[&StateId(4)].unit().unwrap().dynamic.health, 4716.);
}
#[test]
fn five_cost_animal_strengthener_knights_lock_and_damage_area_twice_with_delayed_relaunch() {
    let mut cfg = BattleConfig::default();
    cfg.player_max_health = 5000.;
    cfg.duo.health_multiplier = 1.;
    cfg.player_attack_range = 0.;
    let deck = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| deck.clone())).unwrap();
    for (id, x, y) in [
        (1, 80., 80.),
        (2, 150., 75.),
        (3, 120., 80.),
        (4, 150., 85.),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.enqueue(Box::new(
        crate::cards::five_cost_animal_strengthener::Knights::new(
            StateId(1),
            1,
            Team::A,
            284.,
            2,
            7,
            Point { x: 80., y: 80. },
        ),
    ));
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 5000.);
    let mut ticks = Vec::new();
    for _ in 0..400 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if matches!(e.event,crate::cards::CardEvent::DamageResolved{source:Some(StateId(1)),target:StateId(2),before,after,..} if (before-after-284.).abs()<1e-9)
                && ticks.last() != Some(&e.tick)
            {
                ticks.push(e.tick);
            }
        }
        if ticks.len() == 2 {
            break;
        }
    }
    assert_eq!(ticks.len(), 2, "{ticks:?}");
    assert!(
        ticks[1] - ticks[0] >= 120,
        "second knight must wait at least two seconds"
    );
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4432.);
    assert_eq!(b.active[&StateId(4)].unit().unwrap().dynamic.health, 4432.);
    assert_eq!(b.active[&StateId(3)].unit().unwrap().dynamic.health, 5000.);
}
#[test]
fn five_cost_animal_strengthener_bishops_grant_six_attacks_without_stacking_and_then_expire() {
    let mut cfg = test_config();
    cfg.player_max_health = 30000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "troll".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 100., y: 80. };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 75., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let troll = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some() && s.effect_context().is_some_and(|c| c.kind == "troll"))
        .unwrap()
        .0;
    for _ in 0..2 {
        b.enqueue(Box::new(
            crate::cards::five_cost_animal_strengthener::BishopGrant {
                target: troll,
                damage: 199.,
                speed: 2.2,
            },
        ));
    }
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        (b.active[&troll]
            .unit()
            .unwrap()
            .effective()
            .attack_speed_multiplier
            - 2.2)
            .abs()
            < 1e-9
    );
    let mut hits = Vec::new();
    for _ in 0..1800 {
        b.advance(vec![], 1. / 60.);
        for event in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                source: Some(s),
                target: StateId(2),
                before,
                after,
                ..
            } = event.event
            {
                if s == troll && hits.last().is_none_or(|(_, tick)| *tick != event.tick) {
                    hits.push((before - after, event.tick));
                }
            }
        }
        if hits.len() >= 7 {
            break;
        }
    }
    assert!(hits.len() >= 7, "{hits:?}");
    assert_eq!(
        hits.iter().take(7).map(|h| h.0).collect::<Vec<_>>(),
        vec![420., 420., 553., 420., 420., 553., 221.]
    );
    assert!(
        (b.active[&troll]
            .unit()
            .unwrap()
            .effective()
            .attack_speed_multiplier
            - 1.)
            .abs()
            < 1e-9
    );
    assert!(b.active[&troll]
        .unit()
        .unwrap()
        .modifiers
        .five_cost_animal_strengthener_bishops
        .is_empty());
}
#[test]
fn five_cost_animal_strengthener_values_use_exact_independent_columns_and_explicit_gap_rejection() {
    let mut config = BattleConfig::default().five_cost_animal_strengthener;
    for (level, k, b, c) in [
        (9, 155., 108., 132.),
        (13, 203., 142., 173.),
        (15, 232., 163., 199.),
        (16, 248., 174., 212.),
        (18, 284., 199., 243.),
        (21, 348., 244., 297.),
    ] {
        let v = config.values_at(level).unwrap();
        assert_eq!((v.knight, v.bishop, v.castle), (k, b, c));
    }
    let v = config.values_at(22).unwrap();
    assert_eq!((v.knight, v.bishop, v.castle), (372., 261., 318.));
    assert!(config.values_at(0).is_none());
    assert!(config.values_at(u32::MAX).is_none());
    config.levels.remove(&16);
    assert!(config.values_at(16).is_none());
}
#[test]
fn five_cost_animal_strengthener_castle_independent_shields_stack_absorb_and_expire_in_real_battle() {
    struct Hit(StateId);
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: self.0,
                    operation: Modification::Damage {
                        amount: 100.,
                        source: Some(StateId(2)),
                    },
                }],
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    assert_eq!(
        cfg.five_cost_animal_strengthener
            .values_at(15)
            .unwrap()
            .castle,
        199.
    );
    assert_eq!(
        cfg.five_cost_animal_strengthener
            .values_at(16)
            .unwrap()
            .castle,
        212.
    );
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "troll".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let troll = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some() && s.effect_context().is_some_and(|c| c.kind == "troll"))
        .unwrap()
        .0;
    let shield = b
        .config
        .five_cost_animal_strengthener
        .values_at(18)
        .unwrap()
        .castle;
    for _ in 0..2 {
        b.enqueue(Box::new(
            crate::cards::five_cost_animal_strengthener::Castle {
                target: troll,
                amount: shield,
                remaining: 20.,
                started: false,
            },
        ));
    }
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&troll].unit().unwrap().modifiers.shield_total(),
        486.
    );
    let hp = b.active[&troll].unit().unwrap().dynamic.health;
    b.insert_initial(Box::new(Hit(troll)));
    b.advance(vec![], 1. / 60.);
    assert_eq!(b.active[&troll].unit().unwrap().dynamic.health, hp);
    assert_eq!(
        b.active[&troll].unit().unwrap().modifiers.shield_total(),
        386.
    );
    for _ in 0..1210 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&troll].unit().unwrap().dynamic.health, hp);
    assert_eq!(
        b.active[&troll].unit().unwrap().modifiers.shield_total(),
        0.
    );
}
#[test]
fn five_cost_animal_strengthener_charges_only_actual_accepted_spell_cost_in_real_battle() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("five_cost_animal_strengthener".into());
    for c in p.data.deck.iter_mut().take(3) {
        c.kind = "test_instant".into();
        c.cost = 5.;
    }
    p.data.deck[3].kind = "troll".into();
    p.data.deck[3].level = 18;
    p.data.deck[3].cost = 4.;
    let ids: Vec<_> = p.data.deck.iter().take(4).map(|c| c.id).collect();
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: ids[3],
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(
        p.data.five_cost_animal_strengthener.lit.is_empty() && p.data.five_cost_animal_strengthener.stored_mana.abs() < 1e-8,
        "summon cost must not charge chess pieces"
    );
    b.advance_inputs(
        ids[..3]
            .iter()
            .map(|&card_id| Input::Cast {
                player: 1,
                card_id,
                target: Point { x: 50., y: 80. },
            })
            .collect(),
        1. / 60.,
    );
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(p.data.five_cost_animal_strengthener.lit.len(), 3);
    assert!(p.data.five_cost_animal_strengthener.stored_mana.abs() < 1e-8);
    assert!(
        p.data.five_cost_animal_strengthener.lit.iter().any(|x| *x != p.data.five_cost_animal_strengthener.lit[0]),
        "three identical pieces are forbidden"
    );
    assert!(p.data.five_cost_animal_strengthener.preview.is_some());
    assert!((p.data.mana - 1.).abs() < 1e-8);
    let before = p.data.five_cost_animal_strengthener.preview;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: ids[0],
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(p.data.five_cost_animal_strengthener.lit.len(), 3);
    assert_eq!(p.data.five_cost_animal_strengthener.preview, before);
    assert!(p.data.five_cost_animal_strengthener.stored_mana.abs() < 1e-8);
}
#[test]
fn flock_without_valid_targets_cleans_up_at_multiple_tick_rates() {
    for hz in [20., 30., 60.] {
        let mut cfg = test_config();
        cfg.player_max_health = 5000.;
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        cfg.mana_max = 10.;
        let mut b = Battle::new(cfg);
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "protective_bird".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        let card = p.data.deck[0].id;
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::Invisible, false);
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 40., y: 80. },
            }],
            1. / hz,
        );
        for _ in 0..(9. * hz) as usize {
            b.advance(vec![], 1. / hz);
            assert!(!b.snapshot().projectiles.iter().any(|p| p.visual == "bird"));
        }
        assert!(!b
            .active
            .values()
            .any(|s| s.as_any().is::<crate::cards::protective_bird::Flock>()));
        let u = b.active[&StateId(1)].unit().unwrap();
        assert_eq!(u.effective().move_speed_multiplier, 1.);
        assert!(u.modifiers.bird_flocks.is_empty());
    }
}
#[test]
fn flock_tracks_and_defeats_teleport_afterimage() {
    for collateral in [false, true] {
        let mut cfg = test_config();
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        for (id, pos) in [
            (1, Point { x: 40., y: 40. }),
            (
                2,
                if collateral {
                    Point { x: 96., y: 40. }
                } else {
                    Point { x: 180., y: 140. }
                },
            ),
        ] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = pos;
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let ghost = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
            Point { x: 100., y: 40. },
            Team::B,
            StateId(2),
            54.,
            4.,
            350.,
            10.,
        )));
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "protective_bird".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 40., y: 40. },
            }],
            1. / 60.,
        );
        let mut defeats = 0;
        for _ in 0..540 {
            b.advance(vec![], 1. / 60.);
            defeats += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(e.event, crate::cards::CardEvent::AuxiliaryTargetDefeated { target, .. } if target == ghost)).count();
        }
        assert_eq!(
            defeats, 1,
            "flock must follow its selected auxiliary target and defeat it once"
        );
        assert_eq!(b.active[&StateId(1)].unit().unwrap().dynamic.health, 4946.);
        if collateral {
            assert!(b.active[&StateId(2)].unit().unwrap().dynamic.health < 5000.);
        }
    }
}
#[test]
fn flock_area_shot_hits_multiple_enemies_without_hurting_friendlies() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.duo.health_multiplier = 1.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let deck = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| deck.clone())).unwrap();
    for (id, x) in [(1, 80.), (2, 145.), (3, 125.), (4, 153.)] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y: 80. };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "protective_bird".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..500 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < 5000. {
            break;
        }
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4884.);
    assert_eq!(b.active[&StateId(4)].unit().unwrap().dynamic.health, 4884.);
    assert_eq!(b.active[&StateId(3)].unit().unwrap().dynamic.health, 5000.);
}
#[test]
fn flock_flashback_and_spell_copier_use_actual_source_and_shared_level_table() {
    for flash in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 1.;
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let deck = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| deck.clone())).unwrap();
        for (id, x) in [(1, 40.), (2, 100.), (3, 20.), (4, 180.)] {
            let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            u.dynamic.position = Point { x, y: 50. };
            u.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = if flash {
            "spell_copy"
        } else {
            "protective_bird"
        }
        .into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        p.data.last_spell = Some(player::SpellRecord {
            kind: "protective_bird".into(),
            level: 18,
            base_cost: 4.,
            echo_bonus: 0,
        });
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 55., y: 50. },
            }],
            1. / 60.,
        );
        for _ in 0..5 {
            b.advance(vec![], 1. / 60.);
        }
        let spell_copier = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .unwrap()
            .0;
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: card,
            }],
            1. / 60.,
        );
        let accepted = b
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _)
                    if c.instance_id == Some(card) =>
                {
                    Some(c)
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(accepted.kind, "protective_bird");
        assert_eq!(
            accepted.played_kind,
            if flash {
                "spell_copy"
            } else {
                "protective_bird"
            }
        );
        assert_eq!(accepted.values["damage1"], 116.);
        let mut sources = std::collections::BTreeSet::new();
        let mut copied = false;
        for _ in 0..660 {
            b.advance(vec![], 1. / 60.);
            for e in &b.events {
                match &e.event {
                    crate::cards::CardEvent::EffectExecuted(c)
                        if c.effect_id == "protective_bird"
                            && c.source == spell_copier
                            && c.owner == 1
                            && c.values["damage1"] == 116. =>
                    {
                        copied = true
                    }
                    crate::cards::CardEvent::DamageResolved {
                        source: Some(source),
                        before,
                        after,
                        ..
                    } if (*before - *after - 116.).abs() < 1e-8 => {
                        sources.insert(*source);
                    }
                    _ => {}
                }
            }
        }
        assert!(
            copied && sources.contains(&StateId(1)) && sources.contains(&spell_copier),
            "flash={flash}, sources={sources:?}"
        );
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!((p.data.mana - if flash { 5. } else { 6. }).abs() < 1e-8);
    }
}
#[test]
fn flock_seventh_hit_is_unmitigated_and_consumed_birds_never_fire() {
    struct Hits;
    impl State for Hits {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: (0..7)
                    .map(|_| TargetOperation {
                        target: StateId(1),
                        operation: Modification::Damage {
                            amount: 100.,
                            source: Some(StateId(2)),
                        },
                    })
                    .collect(),
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "protective_bird".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    b.insert_initial(Box::new(Hits));
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&StateId(1)].unit().unwrap().dynamic.health, 4600.);
    assert_eq!(
        b.active[&StateId(1)]
            .unit()
            .unwrap()
            .modifiers
            .bird_flocks
            .values()
            .next()
            .unwrap()
            .0,
        0
    );
    for _ in 0..500 {
        b.advance(vec![], 1. / 60.);
        assert!(!b.snapshot().projectiles.iter().any(|p| p.visual == "bird"));
    }
    assert!(b.active[&StateId(1)]
        .unit()
        .unwrap()
        .modifiers
        .bird_flocks
        .is_empty());
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 5000.);
}
#[test]
fn flock_real_battle_consumes_guards_then_fires_independent_level_values() {
    struct Hits;
    impl State for Hits {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: (0..2)
                    .map(|_| TargetOperation {
                        target: StateId(1),
                        operation: Modification::Damage {
                            amount: 100.,
                            source: Some(StateId(2)),
                        },
                    })
                    .collect(),
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 40., y: 80. };
    p.data.deck[0].kind = "protective_bird".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 70., y: 80. };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        (b.active[&StateId(1)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier
            - 1.5)
            .abs()
            < 1e-9
    );
    b.insert_initial(Box::new(Hits));
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&StateId(1)].unit().unwrap().dynamic.health, 4900.);
    assert_eq!(
        b.active[&StateId(1)]
            .unit()
            .unwrap()
            .modifiers
            .bird_flocks
            .values()
            .next()
            .unwrap()
            .0,
        4
    );
    let mut damage = Vec::new();
    for _ in 0..850 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                target: StateId(2),
                before,
                after,
                source: Some(StateId(1)),
                ..
            } = e.event
            {
                let amount = before - after;
                if damage.last().is_none_or(|(_, tick)| *tick != e.tick) {
                    damage.push((amount, e.tick));
                }
            }
        }
    }
    assert_eq!(
        damage.iter().map(|(amount, _)| *amount).collect::<Vec<_>>(),
        vec![116., 139., 162., 186.]
    );
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000. - 603.
    );
    assert!(
        (b.active[&StateId(1)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier
            - 1.)
            .abs()
            < 1e-9
    );
    assert!(b.active[&StateId(1)]
        .unit()
        .unwrap()
        .modifiers
        .bird_flocks
        .is_empty());
}
#[test]
fn control_immune_carrot_attacks_air_with_independent_dynamic_speed() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 50.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 50., y: 80. };
    p.data.deck[0].kind = "control_immune_carrot".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.dynamic.position = Point { x: 85., y: 80. };
    enemy.height = Height::Air;
    enemy
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let attached = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.as_any()
                .is::<crate::cards::control_immune_carrot::ControlImmuneCarrot>()
        })
        .unwrap()
        .0;
    let mut hits = Vec::new();
    for _ in 0..420 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if matches!(e.event, crate::cards::CardEvent::DamageResolved { emitter, target: StateId(2), before, after, .. } if emitter == attached && (before-after-8.).abs()<1e-8)
                && hits.last() != Some(&e.tick)
            {
                hits.push(e.tick);
            }
        }
    }
    assert!(
        hits.len() >= 3,
        "attached attack should hit airborne enemy: {hits:?}"
    );
    assert!(
        (hits[1] as i32 - hits[0] as i32 - 132).abs() <= 1,
        "{hits:?}"
    );
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(997), 0, Modifier::AttackSpeed(1.4), false);
    let last_before = hits.last().copied();
    hits.clear();
    for _ in 0..320 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if Some(e.tick) != last_before
                && matches!(e.event, crate::cards::CardEvent::DamageResolved { emitter, target: StateId(2), before, after, .. } if emitter == attached && (before-after-8.).abs()<1e-8)
                && hits.last() != Some(&e.tick)
            {
                hits.push(e.tick);
            }
        }
    }
    assert!(hits.len() >= 3, "{hits:?}");
    assert!(
        (hits[2] as i32 - hits[1] as i32 - 94).abs() <= 2,
        "{hits:?}"
    );
}
#[test]
fn control_immune_carrot_real_duo_rescue_uses_persistent_effective_max_health() {
    struct Lethal;
    impl State for Lethal {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: StateId(1),
                    operation: Modification::Damage {
                        amount: 100_000.,
                        source: Some(StateId(2)),
                    },
                }],
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    for (base, level, count, max, first, second) in [
        (6000., 15, 0, 6000., 1800., 1200.),
        (6000., 15, 2, 6740., 2022., 1348.),
        (4029., 18, 0, 4029., 1208., 805.),
        (4029., 18, 1, 4483., 1344., 896.),
    ] {
        let mut cfg = BattleConfig::default();
        cfg.player_max_health = base;
        cfg.duo.health_multiplier = 1.;
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 20.;
        cfg.mana_max = 20.;
        cfg.mana_regen_interval = 1e12;
        let deck = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| deck.clone())).unwrap();
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        for c in p.data.deck.iter_mut().take(count) {
            c.kind = "control_immune_carrot".into();
            c.level = level;
            c.cost = 4.;
        }
        let cards: Vec<_> = p.data.deck.iter().take(count).map(|c| c.id).collect();
        b.advance_inputs(
            cards
                .into_iter()
                .map(|card_id| Input::Cast {
                    player: 1,
                    card_id,
                    target: Point { x: 40., y: 50. },
                })
                .collect(),
            1. / 60.,
        );
        for _ in 0..5 {
            b.advance(vec![], 1. / 60.);
        }
        assert_eq!(b.active[&StateId(1)].unit().unwrap().base.max_health, max);
        for expected in [first, second] {
            b.insert_initial(Box::new(Lethal));
            for _ in 0..4 {
                b.advance(vec![], 1. / 60.);
            }
            assert!(b.active[&StateId(1)].is_dead());
            assert_eq!(b.active[&StateId(1)].unit().unwrap().base.max_health, max);
            b.advance_inputs(
                vec![Input::Rescue {
                    player: 3,
                    target_player: 1,
                }],
                1. / 60.,
            );
            for _ in 0..242 {
                b.advance(vec![], 1. / 60.);
            }
            let u = b.active[&StateId(1)].unit().unwrap();
            assert_eq!(u.dynamic.health, expected);
            assert_eq!(u.base.max_health, max);
            for _ in 0..245 {
                b.advance(vec![], 1. / 60.);
            }
        }
    }
}
#[test]
fn control_immune_carrot_real_cast_owner_cap_health_and_clone_inheritance() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 50.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 35., y: 80. };
    for c in p.data.deck.iter_mut().take(3) {
        c.kind = "control_immune_carrot".into();
        c.level = 18;
        c.cost = 4.;
    }
    p.data.deck[3].kind = "player_clone".into();
    p.data.deck[3].level = 18;
    p.data.deck[3].cost = 4.;
    let ids: Vec<_> = p.data.deck.iter().take(4).map(|c| c.id).collect();
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 200., y: 80. };
    b.advance_inputs(
        ids[..3]
            .iter()
            .map(|&card_id| Input::Cast {
                player: 1,
                card_id,
                target: Point { x: 35., y: 80. },
            })
            .collect(),
        1. / 60.,
    );
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let owner = b.active[&StateId(1)].unit().unwrap();
    assert_eq!(owner.base.max_health, 6362.);
    assert_eq!(owner.dynamic.health, 6362.);
    assert!(owner.effective().control_immune);
    let owner = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    owner
        .data
        .deck
        .iter_mut()
        .find(|c| c.id == ids[3])
        .unwrap()
        .kind = "control_immune_carrot".into();
    let mana_before = owner.data.mana;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: ids[3],
            target: Point { x: 35., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let owner = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    assert!(
        (owner.data.mana - mana_before).abs() < 1e-9,
        "fourth attached attacker must be rejected before payment"
    );
    assert_eq!(owner.unit.base.max_health, 6362.);
    owner
        .data
        .deck
        .iter_mut()
        .find(|c| c.id == ids[3])
        .unwrap()
        .kind = "player_clone".into();
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: ids[3],
            target: Point { x: 75., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..8 {
        b.advance(vec![], 1. / 60.);
    }
    let clone = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some_and(|u| u.kind == UnitKind::Clone))
        .unwrap()
        .0;
    assert_eq!(
        b.active[&clone].unit().unwrap().base.max_health,
        570.,
        "clones must not inherit max HP bonuses"
    );
    assert!(!b.active[&clone].unit().unwrap().effective().control_immune);
    let inherited = b
        .active
        .values()
        .filter(|s| {
            s.as_any()
                .is::<crate::cards::control_immune_carrot::ControlImmuneCarrot>()
                && s.effect_context().is_none()
        })
        .count();
    assert_eq!(
        inherited, 3,
        "clone snapshots the three independent attacks"
    );
    let snapshot = serde_json::to_value(b.snapshot().for_player(1)).unwrap();
    assert_eq!(
        snapshot["players"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == 1)
            .unwrap()["control_immune_carrot_count"],
        3
    );
    assert_eq!(
        snapshot["units"]
            .as_array()
            .unwrap()
            .iter()
            .find(|u| u["id"] == clone.0)
            .unwrap()["control_immune_carrot_count"],
        3
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 105., y: 80. };
    for _ in 0..145 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health < 5000. - 22.,
        "inherited attached attacks must apply real damage"
    );
}
#[test]
fn player_clone_inherits_only_remaining_swell_and_expires_independently() {
    for refresh in [false, true] {
        let mut cfg = test_config();
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 20.;
        cfg.mana_max = 20.;
        cfg.mana_regen_interval = 1e12;
        let mut b = Battle::new(cfg);
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x: 40., y: 80. };
        p.data.deck[0].kind = "strengthen_liquid".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 2.;
        p.data.deck[1].kind = "player_clone".into();
        p.data.deck[1].level = 18;
        p.data.deck[1].cost = 4.;
        let swell = p.data.deck[0].id;
        let turner = p.data.deck[1].id;
        p.unit
            .modifiers
            .register(StateId(998), 0, Modifier::AttackSpeed(1.2), false);
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: swell,
                target: Point { x: 40., y: 80. },
            }],
            1. / 60.,
        );
        for _ in 0..120 {
            b.advance(vec![], 1. / 60.);
        }
        assert!(
            (b.active[&StateId(1)]
                .unit()
                .unwrap()
                .effective()
                .attack_speed_multiplier
                - 1.6)
                .abs()
                < 1e-8
        );
        b.active
            .get_mut(&StateId(1))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 30., y: 30. };
        for _ in 0..30 {
            b.advance(vec![], 1. / 60.);
        }
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: turner,
                target: if refresh {
                    Point { x: 40., y: 80. }
                } else {
                    Point { x: 100., y: 30. }
                },
            }],
            1. / 60.,
        );
        for _ in 0..7 {
            b.advance(vec![], 1. / 60.);
        }
        let clone = *b
            .active
            .iter()
            .find(|(_, s)| s.unit().is_some_and(|u| u.kind == UnitKind::Clone))
            .unwrap()
            .0;
        let cloned = b.active[&clone].unit().unwrap();
        assert!(
            (cloned.effective().attack_speed_multiplier - 1.4).abs() < 1e-8,
            "unrelated source attack modifier must not be cloned"
        );
        assert!((cloned.effective().move_speed_multiplier - 1.3).abs() < 1e-8);
        assert!((cloned.modifiers.collision_scale() - 1.2).abs() < 1e-8);
        if refresh {
            for _ in 0..120 {
                b.advance(vec![], 1. / 60.);
            }
            assert!(
                (b.active[&clone]
                    .unit()
                    .unwrap()
                    .effective()
                    .attack_speed_multiplier
                    - 1.4)
                    .abs()
                    < 1e-8,
                "overlapping sources must not stack"
            );
            b.active
                .get_mut(&clone)
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position = Point { x: 100., y: 30. };
        }
        let mut expiry = [None, None];
        for tick in 0..700 {
            b.advance(vec![], 1. / 60.);
            for (idx, id) in [StateId(1), clone].into_iter().enumerate() {
                let baseline = if idx == 0 { 1.2 } else { 1. };
                if expiry[idx].is_none()
                    && (b.active[&id]
                        .unit()
                        .unwrap()
                        .effective()
                        .attack_speed_multiplier
                        - baseline)
                        .abs()
                        < 1e-8
                {
                    expiry[idx] = Some(tick);
                }
            }
            if expiry.iter().all(Option::is_some) {
                break;
            }
        }
        let [Some(owner_expiry), Some(clone_expiry)] = expiry else {
            panic!("swell should expire on both independent units: {expiry:?}")
        };
        if refresh {
            assert!(clone_expiry > owner_expiry + 100, "independently refreshed clone must outlast owner, owner={owner_expiry}, clone={clone_expiry}");
        } else {
            assert!(
                (clone_expiry as i32 - owner_expiry as i32).abs() <= 5,
                "remaining time must be inherited, owner={owner_expiry}, clone={clone_expiry}"
            );
        }
    }
}
#[test]
fn player_clone_spell_copier_copy_inherits_actual_caster_attack_cycle() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 50.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 40., y: 80. };
    p.data.companion_elapsed = p.data.companion_duration;
    p.data.deck[0].kind = "player_clone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    let companion = p.data.companions[0].id;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 220., y: 80. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 55., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..8 {
        b.advance(vec![], 1. / 60.);
    }
    let spell_copier = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.active
        .get_mut(&spell_copier)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(998), 0, Modifier::BlockMove, false);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
    }
    let clones: Vec<_> = b
        .active
        .iter()
        .filter(|(_, s)| s.unit().is_some_and(|u| u.kind == UnitKind::Clone))
        .map(|(&id, s)| (id, s.effect_context().unwrap().source))
        .collect();
    assert_eq!(
        clones.len(),
        2,
        "normal cast and SpellCopier copy must each create a clone"
    );
    let player_clone = clones
        .iter()
        .find(|(_, source)| *source == StateId(1))
        .unwrap()
        .0;
    let spell_copier_clone = clones
        .iter()
        .find(|(_, source)| *source == spell_copier)
        .unwrap()
        .0;
    let p_timing = b.active[&player_clone].basic_attack_timing().unwrap();
    let h_timing = b.active[&spell_copier_clone].basic_attack_timing().unwrap();
    assert!(
        (p_timing.fixed_recovery + p_timing.variable_recovery + p_timing.windup - 1.1).abs() < 1e-8
    );
    assert!(
        (h_timing.fixed_recovery + h_timing.variable_recovery + h_timing.windup - 2.1).abs() < 1e-8
    );
    for id in [player_clone, spell_copier_clone] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point {
            x: 85.,
            y: if id == player_clone { 65. } else { 95. },
        };
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 110., y: 80. };
    let mut hits: std::collections::BTreeMap<StateId, Vec<usize>> =
        std::collections::BTreeMap::new();
    let mut prev: std::collections::BTreeMap<_, _> = [player_clone, spell_copier_clone]
        .into_iter()
        .map(|id| (id, b.active[&id].unit().unwrap().dynamic.health))
        .collect();
    for tick in 0..240 {
        b.advance(vec![], 1. / 60.);
        for id in [player_clone, spell_copier_clone] {
            let hp = b.active[&id].unit().unwrap().dynamic.health;
            if hp < prev[&id] {
                hits.entry(id).or_default().push(tick);
                prev.insert(id, hp);
            }
        }
    }
    assert!(hits[&player_clone].len() >= 2 && hits[&spell_copier_clone].len() >= 2);
    let p_interval = hits[&player_clone][1] - hits[&player_clone][0];
    let h_interval = hits[&spell_copier_clone][1] - hits[&spell_copier_clone][0];
    assert!(
        (p_interval as i32 - 66).abs() <= 2,
        "player clone interval: {p_interval}"
    );
    assert!(
        (h_interval as i32 - 126).abs() <= 2,
        "SpellCopier clone interval: {h_interval}"
    );
    for id in [player_clone, spell_copier_clone] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(997), 0, Modifier::AttackSpeed(1.4), false);
    }
    hits.clear();
    for tick in 0..240 {
        b.advance(vec![], 1. / 60.);
        for id in [player_clone, spell_copier_clone] {
            let hp = b.active[&id].unit().unwrap().dynamic.health;
            if hp < prev[&id] {
                hits.entry(id).or_default().push(tick);
                prev.insert(id, hp);
            }
        }
    }
    assert!(hits[&player_clone].len() >= 3 && hits[&spell_copier_clone].len() >= 3);
    let p_interval = hits[&player_clone][2] - hits[&player_clone][1];
    let h_interval = hits[&spell_copier_clone][2] - hits[&spell_copier_clone][1];
    assert!(
        (p_interval as i32 - 54).abs() <= 2,
        "accelerated player clone interval: {p_interval}"
    );
    assert!(
        (h_interval as i32 - 90).abs() <= 2,
        "accelerated SpellCopier clone interval: {h_interval}"
    );
}
#[test]
fn player_clone_copies_normal_attack_striker_phase_at_spawn_then_owns_it() {
    let mut cfg = test_config();
    cfg.player_attack_damage = 43.;
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 50.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("normal_attack_striker".into());
    p.attack.normal_attack_striker_commits = 1;
    p.unit.dynamic.position = Point { x: 40., y: 80. };
    p.unit
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    p.data.deck[0].kind = "player_clone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.dynamic.position = Point { x: 125., y: 80. };
    enemy
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let clone = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some_and(|u| u.kind == UnitKind::Clone))
        .unwrap()
        .0;
    assert_eq!(b.active[&clone].unit().unwrap().base.attack_damage, 34.);
    assert_eq!(b.active[&clone].unit().unwrap().base.attack_range, 60.);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .attack
        .normal_attack_striker_commits = 0;
    let mut blue = false;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        blue |= b.active.values().any(|s| {
            s.as_any()
                .downcast_ref::<crate::cards::normal_attack_striker::Shot>()
                .is_some_and(|shot| shot.source == clone && shot.damage == 34.)
        });
        if blue {
            break;
        }
    }
    assert!(
        blue,
        "clone retains copied odd phase despite owner phase changing"
    );
}
#[test]
fn player_clone_virtual_move_does_not_inherit_existing_move_or_spend_resources() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.move_window = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 30., y: 80. };
    p.data.deck[0].kind = "player_clone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 180., y: 80. };
    b.advance_inputs(
        vec![
            Input::Move(Command {
                player: 1,
                target: Point { x: 65., y: 80. },
            }),
            Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 70., y: 120. },
            },
        ],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let clone = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some_and(|u| u.kind == UnitKind::Clone))
        .unwrap()
        .0;
    let start = b.active[&clone].unit().unwrap().dynamic.position;
    for _ in 0..12 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        b.active[&clone]
            .unit()
            .unwrap()
            .dynamic
            .position
            .distance(start)
            < 1e-6,
        "a new clone must not inherit the ongoing task"
    );
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    let before = p.data.move_cards;
    let requested = p.unit.dynamic.position + Point { x: 0., y: 30. };
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: requested,
        })],
        1. / 60.,
    );
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    let interrupted = b.active[&clone].unit().unwrap().dynamic.position;
    b.insert_initial(Box::new(
        crate::movement::ForcedMove::new(
            clone,
            interrupted,
            interrupted + Point { x: 10., y: 0. },
            0.3,
        )
        .unwrap()
        .relative()
        .with_source(2, "test"),
    ));
    for _ in 0..110 {
        b.advance(vec![], 1. / 60.);
    }
    let after = b.active[&clone].unit().unwrap().dynamic.position;
    assert!(
        (after.y - start.y - 30.).abs() < 1. && (after.x - start.x - 10.).abs() < 1.,
        "clone must retain remaining path after forced movement {start:?} -> {after:?}"
    );
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .move_cards,
        before - 1,
        "only the owner's completed movement consumes a card"
    );
}
#[test]
fn player_clone_uses_per_owner_limit_and_independent_attack_cost() {
    for duo in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.mana_initial = 100.;
        cfg.mana_max = 100.;
        cfg.mana_regen_interval = 1e12;
        cfg.player_attack_range = 50.;
        cfg.player_attack_damage = 43.;
        cfg.player_max_health = 5000.;
        let deck = setup(
            &[
                "player_clone",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b = if duo {
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| deck.clone())).unwrap()
        } else {
            Battle::with_loadouts(cfg, [deck.clone(), deck]).unwrap()
        };
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x: 40., y: 50. };
        p.unit
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        for card in p.data.deck.iter_mut().take(4) {
            card.kind = "player_clone".into();
            card.level = 18;
            card.cost = 4.;
        }
        let cards: Vec<_> = p.data.deck.iter().take(4).map(|c| c.id).collect();
        let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
        enemy.dynamic.position = Point { x: 105., y: 50. };
        enemy
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        b.advance_inputs(
            cards
                .into_iter()
                .map(|card_id| Input::Cast {
                    player: 1,
                    card_id,
                    target: Point { x: 85., y: 50. },
                })
                .collect(),
            1. / 60.,
        );
        for _ in 0..4 {
            b.advance(vec![], 1. / 60.);
        }
        let clones: Vec<_> = b
            .active
            .iter()
            .filter(|(_, s)| s.unit().is_some_and(|u| u.kind == UnitKind::Clone))
            .map(|(&id, _)| id)
            .collect();
        assert_eq!(clones.len(), 3, "fourth summon must be rejected");
        assert!(
            (b.active[&StateId(1)]
                .as_any()
                .downcast_ref::<PlayerState>()
                .unwrap()
                .data
                .mana
                - 88.)
                .abs()
                < 1e-8
        );
        let hp = if duo { 627. } else { 570. };
        assert!(clones
            .iter()
            .all(|id| b.active[id].unit().unwrap().base.max_health == hp));
        assert!(clones
            .iter()
            .all(|id| b.active[id].unit().unwrap().base.attack_damage == 22.));
        let mut hits = std::collections::BTreeSet::new();
        for _ in 0..180 {
            b.advance(vec![], 1. / 60.);
            for e in &b.events {
                if let crate::cards::CardEvent::DamageResolved {
                    emitter,
                    source: Some(source),
                    target: StateId(2),
                    before,
                    after,
                    ..
                } = e.event
                {
                    if clones.contains(&source) && before - after == 22. {
                        hits.insert(source);
                        let _ = emitter;
                    }
                }
            }
            if hits.len() == 3 {
                break;
            }
        }
        assert_eq!(hits.len(), 3, "each clone attacks independently");
        assert!(
            clones
                .iter()
                .all(|id| b.active[id].unit().unwrap().dynamic.health == hp - 14.),
            "each attack pays its own health cost"
        );
    }
}
#[test]
fn healer_keeps_heal_lock_then_retargets_and_respects_healing_reduction() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_damage = 43.;
    cfg.player_max_health = 5000.;
    cfg.duo.health_multiplier = 1.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    let mut deck = setup(
        &[
            "troll",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    deck.echo = Some("healer".into());
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| deck.clone())).unwrap();
    for (id, pos) in [
        (1, Point { x: 75., y: 50. }),
        (2, Point { x: 200., y: 50. }),
        (3, Point { x: 115., y: 50. }),
        (4, Point { x: 210., y: 130. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = pos;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p.data.deck.iter().position(|c| c.kind == "troll").unwrap();
    p.data.deck.swap(0, i);
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 95., y: 50. },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let troll = *b
        .active
        .iter()
        .find(|(_, s)| s.effect_context().is_some_and(|c| c.kind == "troll") && s.unit().is_some())
        .unwrap()
        .0;
    let u = b.active.get_mut(&troll).unwrap().unit_mut().unwrap();
    u.dynamic.health = 800.;
    u.modifiers
        .register(StateId(999), 0, Modifier::BlockMove, false);
    u.modifiers
        .register(StateId(999), 1, Modifier::BlockAttack, false);
    let ally = b.active.get_mut(&StateId(3)).unwrap().unit_mut().unwrap();
    ally.dynamic.health = 4900.;
    ally.modifiers
        .register(StateId(998), 0, Modifier::HealingTaken(0.5), false);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(999));
    b.advance(vec![], 1. / 60.);
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .attack
            .target,
        Some(troll)
    );
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 65. };
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        if b.active[&troll].unit().unwrap().dynamic.health > 800. {
            break;
        }
    }
    assert_eq!(b.active[&troll].unit().unwrap().dynamic.health, 864.);
    assert_eq!(b.active[&StateId(3)].unit().unwrap().dynamic.health, 4900.);
    let max = b.active[&troll].unit().unwrap().base.max_health;
    b.active
        .get_mut(&troll)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = max;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(3)].unit().unwrap().dynamic.health > 4900. {
            break;
        }
    }
    assert_eq!(
        b.active[&StateId(3)].unit().unwrap().dynamic.health,
        4918.5,
        "healing uses the existing 50% reduction"
    );
}
#[test]
fn healer_summon_healing_uses_attack_count_at_commit() {
    for (initial, expected) in [(0, 64.), (49, 68.), (249, 82.)] {
        let mut cfg = test_config();
        cfg.player_attack_damage = 43.;
        cfg.player_attack_range = 50.;
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 20.;
        cfg.mana_max = 20.;
        let mut b = Battle::new(cfg);
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.echo = Some("healer".into());
        p.attack.healer_commits = initial;
        p.unit
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        p.data.deck[0].kind = "troll".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        let card = p.data.deck[0].id;
        let pos = p.unit.dynamic.position;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: pos + Point { x: 20., y: 0. },
            }],
            1. / 60.,
        );
        for _ in 0..4 {
            b.advance(vec![], 1. / 60.);
        }
        let troll = *b
            .active
            .iter()
            .find(|(_, s)| {
                s.effect_context().is_some_and(|c| c.kind == "troll") && s.unit().is_some()
            })
            .unwrap()
            .0;
        let u = b.active.get_mut(&troll).unwrap().unit_mut().unwrap();
        u.dynamic.health = 800.;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
        u.modifiers
            .register(StateId(999), 1, Modifier::BlockAttack, false);
        b.active
            .get_mut(&StateId(1))
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .remove_source(StateId(999));
        for _ in 0..180 {
            b.advance(vec![], 1. / 60.);
            if b.active[&troll].unit().unwrap().dynamic.health > 800. {
                break;
            }
        }
        assert_eq!(
            b.active[&troll].unit().unwrap().dynamic.health,
            800. + expected,
            "initial commits {initial}"
        );
    }
}
#[test]
fn healer_heals_wounded_ally_not_self_then_resumes_enemy_attack() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_damage = 43.;
    cfg.player_max_health = 5000.;
    cfg.duo.health_multiplier = 1.;
    let mut loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    loadout.echo = Some("healer".into());
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, pos) in [
        (1, Point { x: 85., y: 50. }),
        (2, Point { x: 135., y: 50. }),
        (3, Point { x: 100., y: 50. }),
        (4, Point { x: 210., y: 130. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = pos;
        if id != 1 {
            u.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
    }
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 4900.;
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 4900.;
    let mut saw_heal = false;
    let mut damaged_enemy = false;
    for _ in 0..300 {
        b.advance(vec![], 1. / 60.);
        saw_heal |= b.active[&StateId(3)].unit().unwrap().dynamic.health >= 4937.;
        damaged_enemy |= b.active[&StateId(2)].unit().unwrap().dynamic.health < 5000.;
        if saw_heal {
            break;
        }
    }
    assert!(saw_heal);
    assert!(!damaged_enemy);
    assert_eq!(b.active[&StateId(3)].unit().unwrap().dynamic.health, 4937.);
    assert_eq!(
        b.active[&StateId(1)].unit().unwrap().dynamic.health,
        4900.,
        "own wounds do not make self a healing target"
    );
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 5000.;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < 5000. {
            break;
        }
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        4957.,
        "attack={:?}, pos={:?}, target={:?}",
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .attack,
        b.active[&StateId(1)].unit().unwrap().dynamic.position,
        b.active[&StateId(2)].unit().unwrap().dynamic.position
    );
    assert!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .attack
            .healer_commits
            >= 2
    );
    let snapshot = b.snapshot();
    assert!(
        snapshot
            .for_player(1)
            .private
            .unwrap()
            .healer_attacks
            .unwrap()
            >= 2
    );
    assert_eq!(
        snapshot.for_player(2).private.unwrap().healer_attacks,
        Some(0)
    );
}
#[test]
fn normal_attack_striker_bounce_selects_among_multiple_legal_enemies() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 100.;
    cfg.mana_max = 100.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let enemy = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    enemy.unit.dynamic.position = Point { x: 120., y: 80. };
    for card in enemy.data.deck.iter_mut().take(2) {
        card.kind = "troll".into();
        card.level = 18;
        card.cost = 5.;
    }
    let cards = [enemy.data.deck[0].id, enemy.data.deck[1].id];
    b.advance_inputs(
        cards
            .into_iter()
            .enumerate()
            .map(|(i, card_id)| Input::Cast {
                player: 2,
                card_id,
                target: Point {
                    x: 125.,
                    y: 65. + 30. * i as f64,
                },
            })
            .collect(),
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let trolls: Vec<_> = b
        .active
        .iter()
        .filter(|(_, s)| {
            s.effect_context().is_some_and(|c| c.kind == "troll") && s.unit().is_some()
        })
        .map(|(&id, _)| id)
        .collect();
    assert_eq!(trolls.len(), 2);
    for id in &trolls {
        let u = b.active.get_mut(id).unwrap().unit_mut().unwrap();
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
        u.modifiers
            .register(StateId(999), 1, Modifier::BlockAttack, false);
    }
    let mut chosen = std::collections::BTreeSet::new();
    for seed in 0..10 {
        let before: Vec<_> = trolls
            .iter()
            .map(|id| b.active[id].unit().unwrap().dynamic.health)
            .collect();
        b.insert_initial(Box::new(crate::cards::normal_attack_striker::Shot {
            position: Point { x: 110., y: 80. },
            target: StateId(2),
            source: StateId(1),
            team: Team::A,
            damage: 68.,
            speed: 200.,
            bounce_speed: 165.,
            bounce_range: 65.,
            remaining: 5.,
            bounced: false,
            seed,
        }));
        for _ in 0..40 {
            b.advance(vec![], 1. / 60.);
        }
        let changed: Vec<_> = trolls
            .iter()
            .enumerate()
            .filter(|(i, id)| b.active[id].unit().unwrap().dynamic.health < before[*i])
            .map(|(_, id)| *id)
            .collect();
        assert_eq!(changed.len(), 1, "one bounce for seed {seed}");
        chosen.insert(changed[0]);
    }
    assert_eq!(
        chosen.len(),
        2,
        "different seeds can choose either legal target"
    );
}
#[test]
fn normal_attack_striker_tracks_moving_target_after_source_death_at_multiple_tick_rates() {
    struct Kill(StateId);
    impl State for Kill {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: self.0,
                    operation: Modification::Damage {
                        amount: 6000.,
                        source: Some(StateId(2)),
                    },
                }],
                finish: true,
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    for hz in [20., 30., 60.] {
        let dt = 1. / hz;
        let mut cfg = test_config();
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 5000.;
        let mut b = Battle::new(cfg);
        b.active
            .get_mut(&StateId(1))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 30., y: 60. };
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 150., y: 60. };
        b.insert_initial(Box::new(crate::cards::normal_attack_striker::Shot {
            position: Point { x: 30., y: 60. },
            target: StateId(2),
            source: StateId(1),
            team: Team::A,
            damage: 68.,
            speed: 200.,
            bounce_speed: 165.,
            bounce_range: 65.,
            remaining: 5.,
            bounced: false,
            seed: 1,
        }));
        b.insert_initial(Box::new(Kill(StateId(1))));
        let mut observed = false;
        for _ in 0..(2. * hz) as usize {
            b.active
                .get_mut(&StateId(2))
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position
                .y += 10. * dt;
            b.advance(vec![], dt);
            observed |= b.events.iter().any(|e|matches!(e.event,crate::cards::CardEvent::DamageResolved{source:Some(StateId(1)),target:StateId(2),before,after,..} if before-after==68.));
        }
        assert!(b.active[&StateId(1)].is_dead(), "source must die at {hz}Hz");
        assert!(
            observed,
            "projectile must track and damage after source death at {hz}Hz"
        );
        assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4932.);
    }
}
#[test]
fn normal_attack_striker_single_target_cannot_bounce_to_itself() {
    let mut cfg = test_config();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    let target = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    b.insert_initial(Box::new(crate::cards::normal_attack_striker::Shot {
        position: target + Point { x: -10., y: 0. },
        target: StateId(2),
        source: StateId(1),
        team: Team::A,
        damage: 68.,
        speed: 200.,
        bounce_speed: 165.,
        bounce_range: 65.,
        remaining: 5.,
        bounced: false,
        seed: 1,
    }));
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4932.);
    assert!(!b
        .active
        .values()
        .any(|s| s.as_any().is::<crate::cards::normal_attack_striker::Shot>()));
}
#[test]
fn normal_attack_striker_loadout_crystal_uses_effective_attack_damage_once() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_damage = 43.;
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut first = setup(
        &[
            "crystal_ball",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    first.echo = Some("normal_attack_striker".into());
    let second = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_loadouts(cfg, [first, second]).unwrap();
    for id in [1, 2] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let index = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "crystal_ball")
        .unwrap();
    p.data.deck.swap(0, index);
    let card = p.data.deck[0].id;
    let pos = p.unit.dynamic.position;
    assert_eq!(crate::attack::player_damage(p, &b.config), 68.);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: pos,
        }],
        1. / 60.,
    );
    for _ in 0..45 {
        b.advance(vec![], 1. / 60.);
    }
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(999));
    let mut hits = std::collections::BTreeSet::new();
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                emitter,
                source: Some(StateId(1)),
                target: StateId(2),
                before,
                after,
                ..
            } = e.event
            {
                if before - after == 137. {
                    hits.insert(emitter);
                }
            }
        }
        if hits.len() == 3 {
            break;
        }
    }
    assert_eq!(hits.len(), 3, "each crystal uses 68 * 2.01 exactly once");
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000. - 3. * 137.
    );
}
#[test]
fn normal_attack_striker_alternates_extended_range_basic_attack_and_one_bounce() {
    let mut cfg = test_config();
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.player_attack_range = 50.;
    cfg.player_attack_damage = 43.;
    cfg.player_max_health = 5000.;
    cfg.battle_seed = Some(7);
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 40., y: 80. };
    p.data.echo = Some("normal_attack_striker".into());
    p.unit
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    let e = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    e.unit.dynamic.position = Point { x: 98., y: 80. };
    e.unit
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    e.data.deck[0].kind = "troll".into();
    e.data.deck[0].level = 18;
    e.data.deck[0].cost = 5.;
    let card = e.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: card,
            target: Point { x: 120., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let troll = *b
        .active
        .iter()
        .find(|(_, s)| s.effect_context().is_some_and(|c| c.kind == "troll") && s.unit().is_some())
        .unwrap()
        .0;
    let u = b.active.get_mut(&troll).unwrap().unit_mut().unwrap();
    u.modifiers
        .register(StateId(999), 0, Modifier::BlockMove, false);
    u.modifiers
        .register(StateId(999), 1, Modifier::BlockAttack, false);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(999));
    let mut hits = std::collections::BTreeSet::new();
    let mut saw_blue = false;
    let mut saw_normal = false;
    for _ in 0..300 {
        b.advance(vec![], 1. / 60.);
        for s in b.active.values() {
            saw_blue |= s
                .as_any()
                .downcast_ref::<crate::cards::normal_attack_striker::Shot>()
                .is_some_and(|p| p.source == StateId(1));
            saw_normal |= s
                .as_any()
                .downcast_ref::<crate::projectile::Projectile>()
                .is_some_and(|p| p.source == Some(StateId(1)) && p.visual.starts_with("normal_"));
        }
        for event in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                emitter,
                source: Some(StateId(1)),
                target,
                before,
                after,
                ..
            } = event.event
            {
                if before - after == 68. {
                    hits.insert((emitter, target));
                }
            }
        }
        if hits.len() >= 3 {
            break;
        }
    }
    assert!(saw_normal && saw_blue);
    assert_eq!(
        hits.iter()
            .filter(|(_, target)| *target == StateId(2))
            .count(),
        2
    );
    assert_eq!(
        hits.iter().filter(|(_, target)| *target == troll).count(),
        1
    );
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000. - 2. * 68.
    );
    assert_eq!(b.active[&troll].unit().unwrap().dynamic.health, 1014. - 68.);
}
#[test]
fn crystal_player_cast_triggers_spell_copier_copy_without_extra_player_payment() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(998), 0, Modifier::Invisible, false);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    p.data.deck[0].kind = "crystal_ball".into();
    p.data.deck[0].level = 17;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    let pos = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point {
                x: pos.x + 20.,
                y: pos.y,
            },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let spell_copier = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: pos,
        }],
        1. / 60.,
    );
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
    }
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(p.unit.modifiers.crystal_groups.len(), 1);
    assert_eq!(p.unit.modifiers.crystal_groups[0].level, 17);
    assert!((p.data.mana - 16.).abs() < 1e-8);
    assert_eq!(p.data.deck.iter().filter(|c| c.id == card).count(), 1);
    assert!(!p.data.deck.iter().take(4).any(|c| c.id == card));
    let h = b.active[&spell_copier].unit().unwrap();
    assert_eq!(h.modifiers.crystal_groups.len(), 1);
    assert_eq!(
        h.modifiers.crystal_groups[0].level, 18,
        "copied effect uses the companion level"
    );
}
#[test]
fn crystal_prefers_wizard_over_nearer_enemy_and_falls_back_when_hidden() {
    for hide_wizard in [false, true] {
        let mut cfg = test_config();
        cfg.mana_initial = 100.;
        cfg.mana_max = 100.;
        cfg.mana_regen_interval = 1e12;
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 5000.;
        cfg.player_attack_damage = 43.;
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 40.), (2, 120.)] {
            let p = b
                .active
                .get_mut(&StateId(id))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            p.unit.dynamic.position = Point { x, y: 80. };
            p.unit
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let enemy = b
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        enemy.data.deck[0].kind = "troll".into();
        enemy.data.deck[0].level = 18;
        enemy.data.deck[0].cost = 5.;
        let troll_card = enemy.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 2,
                card_id: troll_card,
                target: Point { x: 90., y: 80. },
            }],
            1. / 60.,
        );
        for _ in 0..4 {
            b.advance(vec![], 1. / 60.);
        }
        let troll = *b
            .active
            .iter()
            .find(|(_, s)| {
                s.effect_context().is_some_and(|c| c.kind == "troll") && s.unit().is_some()
            })
            .unwrap()
            .0;
        b.active
            .get_mut(&troll)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(998), 0, Modifier::BlockMove, false);
        if hide_wizard {
            b.active
                .get_mut(&StateId(2))
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(997), 0, Modifier::Invisible, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "crystal_ball".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        let card = p.data.deck[0].id;
        let origin = p.unit.dynamic.position;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: origin,
            }],
            1. / 60.,
        );
        for _ in 0..45 {
            b.advance(vec![], 1. / 60.);
        }
        b.active
            .get_mut(&StateId(1))
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .remove_source(StateId(999));
        let expected = if hide_wizard { troll } else { StateId(2) };
        let mut seen = 0;
        for _ in 0..180 {
            b.advance(vec![], 1. / 60.);
            let shots: Vec<_> = b
                .active
                .values()
                .filter_map(|s| s.as_any().downcast_ref::<crate::projectile::Projectile>())
                .filter(|p| p.source == Some(StateId(1)) && p.visual == "crystal_ball")
                .collect();
            if !shots.is_empty() {
                seen = shots.len();
                assert!(shots.iter().all(|p| matches!(p.movement, crate::projectile::Movement::Tracking(id) if id == expected)));
                break;
            }
        }
        assert_eq!(seen, 3, "three shots select the legal priority target");
        for _ in 0..120 {
            b.advance(vec![], 1. / 60.);
        }
        assert_eq!(
            b.active[&expected].unit().unwrap().dynamic.health,
            if hide_wizard { 1014. } else { 5000. } - 3. * 86.
        );
    }
}
#[test]
fn crystal_independent_spell_copier_source_owns_groups_and_damage() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let owner = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    owner.unit.dynamic.position = Point { x: 30., y: 80. };
    owner.data.companion_elapsed = owner.data.companion_duration;
    let card = owner.data.companions[0].id;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 180., y: 80. };
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 55., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let spell_copier = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.active
        .get_mut(&spell_copier)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(998), 0, Modifier::BlockMove, false);
    let def = &b.config.card_definitions["crystal_ball"];
    let ctx = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "crystal_ball".into(),
        played_kind: "crystal_ball".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "crystal_ball".into(),
        values: def.parameters.clone(),
        level: 18,
        source: spell_copier,
        owner: 1,
        team: Team::A,
        target: Point { x: 55., y: 80. },
        origin: Some(Point { x: 55., y: 80. }),
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    let mana = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .mana;
    let deck = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck
        .iter()
        .map(|c| c.id)
        .collect::<Vec<_>>();
    b.insert_initial(crate::cards::execute(ctx).unwrap());
    b.advance(vec![], 1. / 60.);
    assert_eq!(
        b.active[&spell_copier]
            .unit()
            .unwrap()
            .modifiers
            .crystal_groups
            .len(),
        1
    );
    assert!(b.active[&StateId(1)]
        .unit()
        .unwrap()
        .modifiers
        .crystal_groups
        .is_empty());
    assert_eq!(
        b.snapshot()
            .units
            .iter()
            .find(|u| u.id == spell_copier.0)
            .unwrap()
            .crystal_count,
        Some(3)
    );
    let damage = (b.active[&spell_copier].unit().unwrap().base.attack_damage * 2.01).round();
    let mut hits = std::collections::BTreeSet::new();
    for _ in 0..360 {
        b.advance(vec![], 1. / 60.);
        for event in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                emitter,
                source: Some(source),
                target: StateId(2),
                before,
                after,
                ..
            } = event.event
            {
                if source == spell_copier && before - after == damage {
                    hits.insert(emitter);
                }
            }
        }
        if hits.len() == 3 {
            break;
        }
    }
    assert_eq!(
        hits.len(),
        3,
        "actual companion is source even outside its normal range"
    );
    let owner = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!((owner.data.mana - mana).abs() < 0.1);
    assert_eq!(
        owner.data.deck.iter().map(|c| c.id).collect::<Vec<_>>(),
        deck
    );
}
#[test]
fn crystal_throw_locks_movement_and_queues_inputs_at_multiple_tick_rates() {
    for hz in [20., 30., 60.] {
        let dt = 1. / hz;
        let mut cfg = test_config();
        cfg.mana_initial = 20.;
        cfg.mana_max = 20.;
        cfg.mana_regen_interval = 1e12;
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 5000.;
        let mut b = Battle::new(cfg);
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "crystal_ball".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        p.data.deck[1].kind = "exploding_sand".into();
        p.data.deck[1].level = 18;
        p.data.deck[1].cost = 3.;
        let crystal = p.data.deck[0].id;
        let sand = p.data.deck[1].id;
        let origin = p.unit.dynamic.position;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: crystal,
                target: origin,
            }],
            dt,
        );
        let mut fired = false;
        for _ in 0..(hz as usize * 5) {
            b.advance(vec![], dt);
            if b.active[&StateId(1)]
                .as_any()
                .downcast_ref::<PlayerState>()
                .unwrap()
                .data
                .soft_action_remaining
                > 0.
            {
                fired = true;
                break;
            }
        }
        assert!(fired, "crystal attack did not commit at {hz}Hz");
        let start = b.active[&StateId(1)].unit().unwrap().dynamic.position;
        let destination = Point {
            x: if start.x > 20. {
                start.x - 15.
            } else {
                start.x + 15.
            },
            y: start.y,
        };
        b.advance_inputs(
            vec![
                Input::Move(Command {
                    player: 1,
                    target: destination,
                }),
                Input::Cast {
                    player: 1,
                    card_id: sand,
                    target: origin,
                },
            ],
            dt,
        );
        for _ in 0..((0.15 * hz) as usize) {
            b.advance(vec![], dt);
        }
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert_eq!(
            p.unit.dynamic.position, start,
            "movement during throw at {hz}Hz"
        );
        assert_eq!(
            p.data.queued_casts.len(),
            2,
            "both inputs must remain queued at {hz}Hz"
        );
        for _ in 0..(hz as usize) {
            b.advance(vec![], dt);
        }
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!(
            p.unit.dynamic.position.distance(start) > 0.,
            "queued movement must resume at {hz}Hz"
        );
        assert!(
            p.data.queued_casts.is_empty(),
            "queued cast must resume at {hz}Hz"
        );
        assert!(
            (p.data.mana - 13.).abs() < 1e-8,
            "queued spell pays once at {hz}Hz"
        );
    }
}
#[test]
fn crystal_accumulates_groups_and_replaces_one_basic_attack() {
    let mut cfg = test_config();
    cfg.mana_initial = 100.;
    cfg.mana_max = 100.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_max_health = 5000.;
    cfg.player_attack_damage = 43.;
    let mut b = Battle::new(cfg);
    for id in [1, 2] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, true);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    for (index, card) in p.data.deck.iter_mut().take(2).enumerate() {
        card.kind = "crystal_ball".into();
        card.level = if index == 0 { 18 } else { 17 };
        card.cost = 4.;
    }
    let cards = [p.data.deck[0].id, p.data.deck[1].id];
    let target = p.unit.dynamic.position;
    for card_id in cards {
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id,
                target,
            }],
            1. / 60.,
        );
        for _ in 0..45 {
            b.advance(vec![], 1. / 60.);
        }
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    assert_eq!(p.unit.modifiers.crystal_groups.len(), 2);
    assert!((p.data.mana - 92.).abs() < 1e-8);
    p.unit.modifiers.remove_source(StateId(999));
    assert_eq!(
        b.snapshot()
            .players
            .iter()
            .find(|p| p.id == 1)
            .unwrap()
            .crystal_count,
        Some(6)
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(998), 0, Modifier::Invisible, false);
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .unit
            .modifiers
            .crystal_groups
            .len(),
        2,
        "no eligible target must retain all groups"
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(998));
    let mut hits = std::collections::BTreeMap::new();
    let mut normal_shot = false;
    for _ in 0..100 {
        b.advance(vec![], 1. / 60.);
        for state in b.active.values() {
            if let Some(shot) = state
                .as_any()
                .downcast_ref::<crate::projectile::Projectile>()
            {
                normal_shot |=
                    shot.source == Some(StateId(1)) && shot.visual.starts_with("normal_");
            }
        }
        for event in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                emitter,
                source: Some(StateId(1)),
                target: StateId(2),
                before,
                after,
                ..
            } = event.event
            {
                if before - after == 86. || before - after == 85. {
                    hits.insert(emitter, (before - after) as u32);
                }
            }
        }
        if hits.len() == 6 {
            break;
        }
    }
    assert_eq!(hits.len(), 6);
    assert_eq!(hits.values().filter(|&&amount| amount == 86).count(), 3);
    assert_eq!(hits.values().filter(|&&amount| amount == 85).count(), 3);
    assert!(
        !normal_shot,
        "the triggering ordinary attack is replaced, not added"
    );
    assert!(b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .unit
        .modifiers
        .crystal_groups
        .is_empty());
    assert_eq!(
        b.snapshot()
            .players
            .iter()
            .find(|p| p.id == 1)
            .unwrap()
            .crystal_count,
        None
    );
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000. - 3. * (86. + 85.)
    );
}
#[test]
fn feline_splits_into_independent_stages_and_lethal_damage_does_not_split() {
    struct Hit(StateId, f64);
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: self.0,
                    operation: Modification::Damage {
                        amount: self.1,
                        source: Some(StateId(2)),
                    },
                }],
                finish: true,
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    for lethal in [false, true] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 5000.;
        let mut b = Battle::new(cfg);
        for (id, p) in [
            (1, Point { x: 40., y: 80. }),
            (2, Point { x: 180., y: 140. }),
        ] {
            b.active
                .get_mut(&StateId(id))
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position = p;
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "splitting_cat".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 70., y: 80. },
            }],
            1. / 60.,
        );
        for _ in 0..135 {
            b.advance(vec![], 1. / 60.);
        }
        let big = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("大猫"))
            .unwrap()
            .0;
        assert_eq!(b.active[&big].unit().unwrap().base.max_health, 402.);
        let origin = b.active[&big].unit().unwrap().dynamic.position;
        let facing = b.active[&big].unit().unwrap().dynamic.facing;
        b.insert_initial(Box::new(Hit(big, if lethal { 500. } else { 222. })));
        for _ in 0..3 {
            b.advance(vec![], 1. / 60.);
        }
        let mids: Vec<_> = b
            .active
            .iter()
            .filter(|(_, s)| s.unit_visual_name() == Some("中猫"))
            .map(|(&id, _)| id)
            .collect();
        if lethal {
            assert!(mids.is_empty());
            assert!(!b.active.contains_key(&big));
            continue;
        }
        assert_eq!(mids.len(), 2);
        for sign in [-1., 1.] {
            let angle = facing + std::f64::consts::PI + sign * std::f64::consts::FRAC_PI_8;
            let expected = b.config.battlefield_bounds().clamp(
                origin
                    + Point {
                        x: angle.cos(),
                        y: angle.sin(),
                    } * 50.,
            );
            assert!(
                mids.iter()
                    .any(|id| b.active[id].position().unwrap().distance(expected) < 0.2),
                "split position {expected:?}"
            );
        }
        assert!(!b.active.contains_key(&big));
        assert!(mids
            .iter()
            .all(|id| b.active[id].unit().unwrap().base.max_health == 216.));
        b.insert_initial(Box::new(Hit(mids[0], 108.)));
        for _ in 0..3 {
            b.advance(vec![], 1. / 60.);
        }
        let small: Vec<_> = b
            .active
            .values()
            .filter(|s| s.unit_visual_name() == Some("小猫"))
            .collect();
        assert_eq!(small.len(), 2);
        assert!(small
            .iter()
            .all(|s| s.unit().unwrap().base.max_health == 126.));
        assert!(!b.active.contains_key(&mids[0]));
        assert!(b.active.contains_key(&mids[1]));
    }
}
#[test]
fn feline_split_children_count_toward_own_team_summon_limit() {
    struct Hit(StateId);
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: self.0,
                    operation: Modification::Damage {
                        amount: 222.,
                        source: Some(StateId(2)),
                    },
                }],
                finish: true,
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.mana_initial = 100.;
    cfg.mana_max = 100.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 0.;
    cfg.card_definitions
        .get_mut("splitting_cat")
        .unwrap()
        .parameters
        .insert("summon_team_limit".into(), 2.);
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    for card in p.data.deck.iter_mut().take(2) {
        card.kind = "splitting_cat".into();
        card.level = 18;
        card.cost = 4.;
    }
    let first = p.data.deck[0].id;
    let second = p.data.deck[1].id;
    let point = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: first,
            target: point,
        }],
        1. / 60.,
    );
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
    }
    let parent = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("大猫"))
        .unwrap()
        .0;
    b.insert_initial(Box::new(Hit(parent)));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active
            .values()
            .filter(|s| s.unit_visual_name() == Some("中猫"))
            .count(),
        2
    );
    let mana = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .mana;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: second,
            target: point,
        }],
        1. / 60.,
    );
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(
        (p.data.mana - mana).abs() < 1e-8,
        "the two split children must block the new cast without payment"
    );
    assert!(p.data.deck.iter().take(4).any(|card| card.id == second));
    let enemy = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    enemy.data.deck[0].kind = "splitting_cat".into();
    enemy.data.deck[0].level = 18;
    enemy.data.deck[0].cost = 4.;
    let enemy_card = enemy.data.deck[0].id;
    let enemy_point = enemy.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: enemy_card,
            target: enemy_point,
        }],
        1. / 60.,
    );
    assert!(
        (b.active[&StateId(2)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .mana
            - 96.)
            .abs()
            < 1e-8,
        "opposing teams have independent limits"
    );
}
#[test]
fn feline_real_attack_is_tracking_and_not_interceptable() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 110.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "splitting_cat".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    let mut saw_shot = false;
    let mut saw_damage = false;
    for _ in 0..260 {
        b.advance(vec![], 1. / 60.);
        saw_shot |= b.active.values().chain(b.pending.values()).any(|s| {
            s.as_any()
                .downcast_ref::<crate::projectile::Projectile>()
                .is_some_and(|p| {
                    p.visual == "feline_attack"
                        && p.interception == crate::projectile::Interception::None
                        && matches!(
                            p.movement,
                            crate::projectile::Movement::Tracking(StateId(2))
                        )
                })
        });
        saw_damage |= b.events.iter().any(|e|matches!(e.event,crate::cards::CardEvent::DamageResolved{target:StateId(2),before,after,..} if before-after==77.));
    }
    assert!(saw_shot && saw_damage);
}
#[test]
fn frey_each_brother_uses_shared_attack_timing_and_interceptible_projectiles() {
    for speed in [1.0, 1.4] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["twin_fighters".into()];
        cfg.test_card_levels.insert("twin_fighters".into(), 18);
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 5000.;
        let mut b = Battle::new(cfg);
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x: 40., y: 80. };
        p.data.companion_elapsed = p.data.companion_duration;
        let card = p.data.companions[0].id;
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 100., y: 80. };
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: card,
                target: Point { x: 70., y: 80. },
            }],
            1. / 60.,
        );
        for _ in 0..40 {
            b.advance(vec![], 1. / 60.);
        }
        let brothers: Vec<_> = b
            .active
            .iter()
            .filter(|(_, s)| s.unit_visual_name() == Some("双子"))
            .map(|(&id, _)| id)
            .collect();
        assert_eq!(brothers.len(), 2);
        for id in &brothers {
            b.active
                .get_mut(id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::AttackSpeed(speed), false);
        }
        let mut hits = [Vec::new(), Vec::new()];
        let mut projectiles = [false, false];
        for _ in 0..420 {
            b.advance(vec![], 1. / 60.);
            for (i, id) in brothers.iter().enumerate() {
                projectiles[i] |= b.active.values().any(|s| {
                    s.as_any()
                        .downcast_ref::<crate::projectile::Projectile>()
                        .is_some_and(|p| {
                            p.source == Some(*id)
                                && p.basic_attack
                                && p.interception == crate::projectile::Interception::NormalAttack
                        })
                });
                if let Some(e) = b.events.iter().find(|e| matches!(&e.event, crate::cards::CardEvent::DamageResolved { source: Some(source), target: StateId(2), before, after, .. } if source == id && before - after == 72.) && hits[i].last() != Some(&e.tick)) { hits[i].push(e.tick); }
            }
        }
        assert_eq!(projectiles, [true, true]);
        for hit in hits {
            assert!(hit.len() >= 2, "speed {speed}: {hit:?}");
            let interval = (hit[1] - hit[0]) as f64 / 60.;
            assert!(
                (interval - (0.1 + 1.7 / speed)).abs() <= 2. / 60.,
                "speed {speed}: interval {interval}"
            );
        }
    }
}
#[test]
fn frey_pair_death_recovers_survivor_through_healing_and_enrages() {
    struct Hit(StateId, f64);
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: self.0,
                    operation: Modification::Damage {
                        amount: self.1,
                        source: Some(StateId(2)),
                    },
                }],
                finish: true,
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.test_companions = vec!["twin_fighters".into()];
    cfg.test_card_levels.insert("twin_fighters".into(), 18);
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 40., y: 80. };
    p.data.companion_elapsed = p.data.companion_duration;
    let card = p.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
    }
    let brothers: Vec<_> = b
        .active
        .iter()
        .filter(|(_, s)| s.unit_visual_name() == Some("双子"))
        .map(|(&id, _)| id)
        .collect();
    assert_eq!(brothers.len(), 2);
    assert!(brothers
        .iter()
        .all(|id| b.active[id].unit().unwrap().base.max_health == 516.));
    b.active
        .get_mut(&brothers[1])
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::HealingTaken(0.5), false);
    b.active
        .get_mut(&brothers[1])
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(998), 0, Modifier::BlockCast, true);
    b.insert_initial(Box::new(Hit(brothers[0], 1000.)));
    b.insert_initial(Box::new(Hit(brothers[1], 100.)));
    for _ in 0..70 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active.contains_key(&brothers[0]));
    assert_eq!(
        b.active[&brothers[1]].unit().unwrap().dynamic.health,
        416.,
        "control delays recovery"
    );
    assert!(b.active[&brothers[1]].combat_target().is_some());
    b.active
        .get_mut(&brothers[1])
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(998));
    for _ in 0..70 {
        b.advance(vec![], 1. / 60.);
    }
    let survivor = &b.active[&brothers[1]];
    assert_eq!(survivor.unit().unwrap().dynamic.health, 466.);
    assert!(survivor.combat_target().is_none() && !survivor.can_be_auto_target());
    assert!(survivor.collision_profile(b.config.collision).is_none());
    b.insert_initial(Box::new(Hit(brothers[1], 100.)));
    b.advance(vec![], 1. / 60.);
    assert_eq!(b.active[&brothers[1]].unit().unwrap().dynamic.health, 466.);
    for _ in 0..200 {
        b.advance(vec![], 1. / 60.);
    }
    let survivor = &b.active[&brothers[1]];
    assert!(survivor.combat_target().is_some());
    assert_eq!(
        survivor.unit().unwrap().effective().attack_speed_multiplier,
        2.
    );
    assert_eq!(survivor.unit().unwrap().dynamic.health, 466.);
}
#[test]
fn frey_opposing_pairs_recover_independently() {
    struct Hit(StateId);
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: self.0,
                    operation: Modification::Damage {
                        amount: 1000.,
                        source: Some(StateId(2)),
                    },
                }],
                finish: true,
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.test_companions = vec!["twin_fighters".into()];
    cfg.test_card_levels.insert("twin_fighters".into(), 18);
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    let mut inputs = Vec::new();
    for (player, x) in [(1, 35.), (2, 125.)] {
        let p = b
            .active
            .get_mut(&StateId(player as u64))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x, y: 80. };
        p.data.companion_elapsed = p.data.companion_duration;
        inputs.push(Input::Companion {
            player,
            card_id: p.data.companions[0].id,
            target: Point { x, y: 80. },
        });
    }
    b.advance_inputs(inputs, 1. / 60.);
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
    }
    let owned = |b: &Battle, owner| {
        b.active
            .iter()
            .filter(|(_, s)| {
                s.unit_visual_name() == Some("双子")
                    && s.effect_context().is_some_and(|c| c.owner == owner)
            })
            .map(|(&id, _)| id)
            .collect::<Vec<_>>()
    };
    let first = owned(&b, 1);
    let second = owned(&b, 2);
    assert_eq!((first.len(), second.len()), (2, 2));
    b.insert_initial(Box::new(Hit(first[0])));
    for _ in 0..65 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active.contains_key(&first[0]));
    assert!(b.active[&first[1]].combat_target().is_none());
    for id in second {
        assert!(b.active[&id].combat_target().is_some());
        assert_eq!(
            b.active[&id]
                .unit()
                .unwrap()
                .effective()
                .attack_speed_multiplier,
            1.
        );
    }
}
#[test]
fn stone_taunt_interrupts_spell_copier_copy_without_resetting_cooldown() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.card_definitions
        .get_mut("spell_copier")
        .unwrap()
        .parameters
        .insert("spawn_windup".into(), 0.);
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    for (id, position) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 145., y: 55. }),
    ] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = position;
    }
    let (companion, birds) = {
        let p = b
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        p.data.deck[0].kind = "circling_birds".into();
        p.data.deck[0].level = 18;
        (p.data.companions[0].id, p.data.deck[0].id)
    };
    b.advance_inputs(
        vec![Input::Companion {
            player: 2,
            card_id: companion,
            target: Point { x: 120., y: 55. },
        }],
        1. / 60.,
    );
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let spell_copier = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: birds,
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active[&spell_copier].unit_visual_status().unwrap().1);
    let card = {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "self_protecting_statue".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 6.;
        p.data.deck[0].id
    };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 90., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..6 {
        b.advance(vec![], 1. / 60.);
    }
    let h = &b.active[&spell_copier];
    assert!(h.unit().unwrap().effective().block_cast);
    assert!(h.unit().unwrap().modifiers.forced_attack_target().is_some());
    let (cooldown, copying) = h.unit_visual_status().unwrap();
    assert!(!copying && cooldown > 7.);
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b
        .active
        .values()
        .chain(b.pending.values())
        .filter_map(|s| s.effect_context())
        .any(|c| c.source == spell_copier && c.effect_id == "circling_birds"));
}
#[test]
fn stone_taunt_uses_center_radius_and_respects_control_immunity() {
    for (x, immune, expected) in [
        (140., false, true),
        (140.01, false, false),
        (120., true, false),
    ] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 0.;
        cfg.card_definitions
            .get_mut("self_protecting_statue")
            .unwrap()
            .parameters
            .insert("move_speed".into(), 0.);
        let mut b = Battle::new(cfg);
        b.active
            .get_mut(&StateId(1))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 50., y: 80. };
        let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
        enemy.dynamic.position = Point { x, y: 55. };
        if immune {
            enemy
                .modifiers
                .register(StateId(999), 0, Modifier::ControlImmune, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "self_protecting_statue".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 6.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 90., y: 80. },
            }],
            1. / 60.,
        );
        for _ in 0..5 {
            b.advance(vec![], 1. / 60.);
        }
        let target = b.active[&StateId(2)].unit().unwrap();
        assert_eq!(
            target.modifiers.forced_attack_target().is_some(),
            expected,
            "x={x}, immune={immune}"
        );
        assert_eq!(
            target.effective().block_cast,
            expected,
            "x={x}, immune={immune}"
        );
    }
}
#[test]
fn breakable_control_consumes_only_qualifying_damage() {
    struct Hit {
        target: StateId,
        source: StateId,
        basic: bool,
    }
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn is_basic_attack_effect(&self) -> bool {
            self.basic
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: self.target,
                    operation: Modification::Damage {
                        amount: 82.,
                        source: Some(self.source),
                    },
                }],
                finish: true,
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    let mut b = Battle::new(cfg);
    let target = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    target.modifiers.register(
        StateId(900),
        0,
        Modifier::BreakableVulnerability {
            group: "bouncing_control",
            cap: 114.,
            bonus_multiplier: 2.,
            bonus_scale: 1.,
            remove_source_on_hit: true,
        },
        true,
    );
    target
        .modifiers
        .register(StateId(900), 1, Modifier::BlockMove, true);
    b.insert_initial(Box::new(Hit {
        target: StateId(2),
        source: StateId(1),
        basic: true,
    }));
    b.advance(vec![], 1. / 60.);
    let target = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(target.dynamic.health, 4918.);
    assert!(target.effective().block_move);
    b.insert_initial(Box::new(Hit {
        target: StateId(2),
        source: StateId(1),
        basic: false,
    }));
    b.advance(vec![], 1. / 60.);
    let target = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(target.dynamic.health, 4722.);
    assert!(!target.effective().block_move);
    b.insert_initial(Box::new(Hit {
        target: StateId(2),
        source: StateId(1),
        basic: false,
    }));
    b.advance(vec![], 1. / 60.);
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4640.);
}
#[test]
fn reverse_target_control_applies_at_authoritative_move_and_cast() {
    for movement in [true, false] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 0.;
        let mut b = Battle::new(cfg);
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x: 50., y: 80. };
        p.unit
            .modifiers
            .register(StateId(999), 0, Modifier::ReverseTargets, true);
        p.data.deck[0].kind = "exploding_sand".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        let card = p.data.deck[0].id;
        let input = if movement {
            Input::Move(Command {
                player: 1,
                target: Point { x: 70., y: 80. },
            })
        } else {
            Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 70., y: 80. },
            }
        };
        b.advance_inputs(vec![input], 1. / 60.);
        if movement {
            let p = b.active[&StateId(1)]
                .as_any()
                .downcast_ref::<PlayerState>()
                .unwrap();
            assert_eq!(p.target, Point { x: 30., y: 80. });
        } else {
            let context = b
                .events
                .iter()
                .find_map(|e| match &e.event {
                    crate::cards::CardEvent::PlayerCardAccepted(c, _)
                        if c.instance_id == Some(card) =>
                    {
                        Some(c)
                    }
                    _ => None,
                })
                .expect("cast accepted");
            assert_eq!(context.target, Point { x: 30., y: 80. });
        }
    }
}
#[test]
fn reverse_target_is_applied_once_when_queued_cast_executes() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 0.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 50., y: 80. };
    p.unit
        .modifiers
        .register(StateId(999), 0, Modifier::ReverseTargets, true);
    for (i, kind) in ["disarming", "exploding_sand"].into_iter().enumerate() {
        p.data.deck[i].kind = kind.into();
        p.data.deck[i].level = 18;
        p.data.deck[i].cost = 3.;
    }
    let first = p.data.deck[0].id;
    let second = p.data.deck[1].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: first,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: second,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    let mut accepted = None;
    for _ in 0..150 {
        b.advance(vec![], 1. / 60.);
        if let Some(target) = b.events.iter().find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.instance_id == Some(second) => {
                Some(c.target)
            }
            _ => None,
        }) {
            accepted = Some(target);
            break;
        }
    }
    assert_eq!(accepted, Some(Point { x: 30., y: 80. }));
}
#[test]
fn confusion_real_cast_reverses_move_and_keeps_control_after_bonus() {
    struct Hit;
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: StateId(2),
                    operation: Modification::Damage {
                        amount: 82.,
                        source: Some(StateId(1)),
                    },
                }],
                finish: true,
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 130.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "cast_reverser".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::AutoCard {
            player: 1,
            card_id: card,
        }],
        1. / 60.,
    );
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .reverse_targets
    );
    b.insert_initial(Box::new(Hit));
    b.advance(vec![], 1. / 60.);
    let enemy = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(enemy.dynamic.health, 4802.);
    assert!(enemy.effective().reverse_targets);
    assert!(!enemy.modifiers.has_breakable_vulnerability());
    let x = enemy.dynamic.position.x;
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 2,
            target: Point { x: x + 20., y: 80. },
        })],
        1. / 60.,
    );
    let p = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!((p.target.x - (x - 20.)).abs() < 1e-9);
    for _ in 0..220 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        !b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .reverse_targets
    );
}
#[test]
fn confusion_same_caster_refreshes_duration_and_bonus() {
    struct Hit;
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: StateId(2),
                    operation: Modification::Damage {
                        amount: 10.,
                        source: Some(StateId(1)),
                    },
                }],
                finish: true,
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    for consumed in [false, true] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 5000.;
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 40.), (2, 130.)] {
            b.active
                .get_mut(&StateId(id))
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position = Point { x, y: 80. };
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        for card in p.data.deck.iter_mut().take(2) {
            card.kind = "cast_reverser".into();
            card.level = 18;
            card.cost = 2.;
        }
        let first = p.data.deck[0].id;
        let second = p.data.deck[1].id;
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: first,
            }],
            1. / 60.,
        );
        for _ in 0..90 {
            b.advance(vec![], 1. / 60.);
        }
        if consumed {
            b.insert_initial(Box::new(Hit));
            b.advance(vec![], 1. / 60.);
            assert!(!b.active[&StateId(2)]
                .unit()
                .unwrap()
                .modifiers
                .has_breakable_vulnerability());
        }
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: second,
            }],
            1. / 60.,
        );
        for _ in 0..195 {
            b.advance(vec![], 1. / 60.);
        }
        let enemy = b.active[&StateId(2)].unit().unwrap();
        assert!(
            enemy.effective().reverse_targets,
            "second hit must outlive first status"
        );
        assert!(
            enemy.modifiers.has_breakable_vulnerability(),
            "refresh restores one damage bonus"
        );
        for _ in 0..120 {
            b.advance(vec![], 1. / 60.);
        }
        assert!(
            !b.active[&StateId(2)]
                .unit()
                .unwrap()
                .effective()
                .reverse_targets
        );
    }
}
#[test]
fn breakable_control_same_grade_is_deterministic_and_consumed_once() {
    struct Hit(f64);
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: StateId(2),
                    operation: Modification::Damage {
                        amount: self.0,
                        source: Some(StateId(1)),
                    },
                }],
                finish: true,
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut results = Vec::new();
    for amounts in [[40., 82.], [82., 40.]] {
        let mut cfg = test_config();
        cfg.player_max_health = 5000.;
        cfg.player_attack_range = 0.;
        let mut b = Battle::new(cfg);
        let target = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
        target.modifiers.register(
            StateId(900),
            0,
            Modifier::BreakableVulnerability {
                group: "bouncing_control",
                cap: 114.,
                bonus_multiplier: 2.,
                bonus_scale: 1.,
                remove_source_on_hit: true,
            },
            true,
        );
        for amount in amounts {
            b.insert_initial(Box::new(Hit(amount)));
        }
        b.advance(vec![], 1. / 60.);
        results.push(b.active[&StateId(2)].unit().unwrap().dynamic.health);
    }
    assert_eq!(results, vec![4798., 4798.]);
}
#[test]
fn polymorph_real_cast_applies_control_and_breaks_on_spell_damage() {
    struct Hit;
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: StateId(2),
                    operation: Modification::Damage {
                        amount: 82.,
                        source: Some(StateId(1)),
                    },
                }],
                finish: true,
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 80.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "bouncing_control".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..50 {
        b.advance(vec![], 1. / 60.);
    }
    let target = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(target.dynamic.health, 5000.);
    assert_eq!(target.effective().move_speed_multiplier, 0.5);
    assert!(target.modifiers.has_breakable_vulnerability());
    b.insert_initial(Box::new(Hit));
    b.advance(vec![], 1. / 60.);
    let target = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(target.dynamic.health, 4804.);
    assert_eq!(target.effective().move_speed_multiplier, 1.);
    assert!(!target.modifiers.has_breakable_vulnerability());
}
#[test]
fn polymorph_breaks_on_target_shield_absorption() {
    struct Hit;
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: StateId(2),
                    operation: Modification::Damage {
                        amount: 82.,
                        source: Some(StateId(1)),
                    },
                }],
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 80.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "bouncing_control".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..50 {
        b.advance(vec![], 1. / 60.);
    }
    let u = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    assert!(u.modifiers.has_breakable_vulnerability());
    u.modifiers.grant_shield(StateId(999), 1000.);
    b.insert_initial(Box::new(Hit));
    b.advance(vec![], 1. / 60.);
    let u = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(u.dynamic.health, 5000.);
    assert_eq!(u.modifiers.shield_total(), 804.);
    assert!(!u.modifiers.has_breakable_vulnerability());
}
#[test]
fn polymorph_is_not_broken_when_dome_intercepts_damage() {
    struct Hit;
    impl State for Hit {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: StateId(2),
                    operation: Modification::Damage {
                        amount: 82.,
                        source: Some(StateId(1)),
                    },
                }],
                ..Outcome::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 140.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "big_shield".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 0.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id,
            target: Point { x: 140., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..50 {
        b.advance(vec![], 1. / 60.);
    }
    let dome = *b
        .active
        .iter()
        .find(|(_, s)| s.barrier().is_some())
        .unwrap()
        .0;
    let before = b.active[&dome].barrier().unwrap().3;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(
            StateId(900),
            0,
            Modifier::BreakableVulnerability {
                group: "bouncing_control",
                cap: 114.,
                bonus_multiplier: 2.,
                bonus_scale: 1.,
                remove_source_on_hit: true,
            },
            true,
        );
    b.insert_initial(Box::new(Hit));
    b.advance(vec![], 1. / 60.);
    assert!(b.active[&StateId(2)]
        .unit()
        .unwrap()
        .modifiers
        .has_breakable_vulnerability());
    assert_eq!(b.active[&dome].barrier().unwrap().3, before - 82.);
}
#[test]
fn linked_damage_shield_absorption_still_grants_target_stack() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 100.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .grant_shield(StateId(999), 5000.);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "linked_damage".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 100., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..300 {
        b.advance(vec![], 1. / 60.);
    }
    let target = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(target.dynamic.health, 5000.);
    assert_eq!(target.modifiers.linked_damage_stacks(), 1);
    assert!(target.modifiers.shield_total() < 5000.);
}
#[test]
fn linked_damage_real_battle_two_channels_use_target_owned_stack() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 0.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 100.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    for card in p.data.deck.iter_mut().take(2) {
        card.kind = "linked_damage".into();
        card.level = 18;
        card.cost = 5.;
    }
    let ids = [p.data.deck[0].id, p.data.deck[1].id];
    for (round, expected) in [
        [25., 50., 75., 100., 100., 100., 100., 100.],
        [34., 68., 101., 135., 135., 135., 135., 135.],
    ]
    .into_iter()
    .enumerate()
    {
        let cast_tick = b.tick;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: ids[round],
                target: Point { x: 100., y: 80. },
            }],
            1. / 60.,
        );
        let mut hits = Vec::new();
        let mut hit_ticks = Vec::new();
        for _ in 0..290 {
            b.advance(vec![], 1. / 60.);
            hit_ticks.extend(b.events.iter().filter_map(|e| match e.event {
                crate::cards::CardEvent::DamageResolved {
                    source: Some(StateId(1)),
                    target: StateId(2),
                    before,
                    after,
                    ..
                } if e.tick + 1 == b.tick && before > after => Some(e.tick - cast_tick),
                _ => None,
            }));
            hits.extend(b.events.iter().filter_map(|e| match e.event {
                crate::cards::CardEvent::DamageResolved {
                    source: Some(StateId(1)),
                    target: StateId(2),
                    before,
                    after,
                    ..
                } if e.tick + 1 == b.tick && before > after => Some(before - after),
                _ => None,
            }));
        }
        assert_eq!(hits, expected, "round {round}");
        assert_eq!(
            hit_ticks,
            [18, 54, 90, 126, 162, 198, 234, 270],
            "round {round}"
        );
        assert_eq!(
            b.active[&StateId(2)]
                .unit()
                .unwrap()
                .modifiers
                .linked_damage_stacks(),
            (round + 1) as u8
        );
    }
}
#[test]
fn linked_damage_without_eligible_aim_circle_target_is_not_paid() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 0.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 180.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "linked_damage".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 180., y: 80. },
        }],
        1. / 60.,
    );
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(p.data.mana, 10.);
    assert_eq!(p.data.deck[0].id, card);
    assert!(!b.events.iter().any(|e| matches!(&e.event, crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.instance_id == Some(card))));
}
#[test]
fn linked_damage_controls_animal_allows_caster_move_and_clears_control_at_end() {
    struct Dummy(Unit);
    impl State for Dummy {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome::default()
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    for immune in [false, true] {
        let mut cfg = test_config();
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 0.;
        let mut b = Battle::new(cfg);
        b.active
            .get_mut(&StateId(1))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 40., y: 80. };
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 180., y: 140. };
        let base = b.active[&StateId(2)].unit().unwrap().base;
        let animal = b.insert_initial(Box::new(Dummy(Unit {
            base,
            dynamic: UnitDynamic {
                position: Point { x: 100., y: 80. },
                facing: 0.,
                health: 5000.,
            },
            modifiers: Modifiers::default(),
            team: Team::B,
            kind: UnitKind::Animal,
            height: Height::Ground,
            hit_radius: 5.,
        })));
        if immune {
            b.active
                .get_mut(&animal)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::ControlImmune, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "linked_damage".into();
        p.data.deck[0].level = 12;
        p.data.deck[0].cost = 5.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 100., y: 80. },
            }],
            1. / 60.,
        );
        for _ in 0..25 {
            b.advance(vec![], 1. / 60.);
        }
        let target = b.active[&animal].unit().unwrap();
        assert_eq!(target.dynamic.health, 4967.);
        assert_eq!(target.effective().block_attack, !immune);
        assert_eq!(target.effective().block_move, !immune);
        assert_eq!(target.effective().block_cast, !immune);
        b.advance_inputs(
            vec![Input::Move(Command {
                player: 1,
                target: Point { x: 55., y: 80. },
            })],
            1. / 60.,
        );
        for _ in 0..260 {
            b.advance(vec![], 1. / 60.);
        }
        assert!(b.active[&StateId(1)].position().unwrap().x > 40.);
        let target = b.active[&animal].unit().unwrap();
        assert_eq!(target.dynamic.health, 5000. - 33. * 26.);
        assert_eq!(target.modifiers.linked_damage_stacks(), 1);
        assert!(
            !target.effective().block_attack
                && !target.effective().block_move
                && !target.effective().block_cast
        );
    }
}
#[test]
fn linked_damage_edge_range_breaks_after_boundary_and_commits_stack() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 0.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 100.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "linked_damage".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 100., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..22 {
        b.advance(vec![], 1. / 60.);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 140., y: 80. };
    for _ in 0..36 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        4925.,
        "edge distance 90 stays connected"
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 140.01, y: 80. };
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    let target = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(
        target.dynamic.health, 4925.,
        "beyond edge distance 90 stops the channel"
    );
    assert_eq!(target.modifiers.linked_damage_stacks(), 1);
}
#[test]
fn linked_damage_duo_simultaneous_channels_share_pregrade_stack() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 0.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, position) in [
        (1, Point { x: 40., y: 50. }),
        (2, Point { x: 100., y: 80. }),
        (3, Point { x: 40., y: 110. }),
        (4, Point { x: 220., y: 150. }),
    ] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = position;
    }
    let mut inputs = Vec::new();
    for id in [1, 3] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "linked_damage".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        inputs.push(Input::Cast {
            player: id as usize,
            card_id: p.data.deck[0].id,
            target: Point { x: 100., y: 80. },
        });
    }
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.advance_inputs(inputs, 1. / 60.);
    let mut hits = [Vec::new(), Vec::new()];
    for _ in 0..290 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if e.tick + 1 != b.tick {
                continue;
            }
            if let crate::cards::CardEvent::DamageResolved {
                source: Some(source),
                target: StateId(2),
                before,
                after,
                ..
            } = e.event
            {
                if before > after {
                    if let Some(i) = [StateId(1), StateId(3)].iter().position(|id| *id == source) {
                        hits[i].push(before - after);
                    }
                }
            }
        }
    }
    for hit in hits {
        assert_eq!(hit, [25., 50., 75., 100., 100., 100., 100., 100.]);
    }
    let target = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(target.dynamic.health, hp - 1300.);
    assert_eq!(target.modifiers.linked_damage_stacks(), 2);
}
#[test]
fn linked_damage_forced_move_interrupts_unless_source_is_control_immune() {
    for immune in [false, true] {
        let mut cfg = test_config();
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 0.;
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 40.), (2, 100.)] {
            b.active
                .get_mut(&StateId(id))
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position = Point { x, y: 80. };
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        if immune {
            p.unit
                .modifiers
                .register(StateId(999), 0, Modifier::ControlImmune, false);
        }
        p.data.deck[0].kind = "linked_damage".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 100., y: 80. },
            }],
            1. / 60.,
        );
        for _ in 0..22 {
            b.advance(vec![], 1. / 60.);
        }
        assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4975.);
        b.insert_initial(Box::new(
            crate::movement::ForcedMove::new(
                StateId(1),
                Point { x: 40., y: 80. },
                Point { x: 45., y: 80. },
                0.5,
            )
            .unwrap(),
        ));
        for _ in 0..290 {
            b.advance(vec![], 1. / 60.);
        }
        let target = b.active[&StateId(2)].unit().unwrap();
        assert_eq!(target.dynamic.health, if immune { 4350. } else { 4975. });
        assert_eq!(target.modifiers.linked_damage_stacks(), 1);
    }
}
#[test]
fn linked_damage_accepted_new_card_interrupts_after_first_pulse_and_adds_one_stack() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 100.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "linked_damage".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    p.data.deck[1].kind = "circling_birds".into();
    p.data.deck[1].level = 18;
    p.data.deck[1].cost = 2.;
    let first = p.data.deck[0].id;
    let second = p.data.deck[1].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: first,
            target: Point { x: 100., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..22 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4975.);
    let channel = *b
        .active
        .iter()
        .find(|(_, state)| {
            state
                .effect_context()
                .is_some_and(|ctx| ctx.effect_id == "linked_damage")
        })
        .unwrap()
        .0;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: second,
            target: Point { x: 100., y: 80. },
        }],
        1. / 60.,
    );
    let mut later_channel_hits = 0;
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
        later_channel_hits += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(e.event,
                crate::cards::CardEvent::DamageResolved { emitter, target: StateId(2), before, after, .. } if emitter == channel && before > after)).count();
    }
    let enemy = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(later_channel_hits, 0, "no subsequent channel pulse");
    assert_eq!(
        enemy.modifiers.linked_damage_stacks(),
        1,
        "one effective interrupted channel adds one stack"
    );
}
#[test]
fn linked_damage_auto_flashback_and_spell_copier_copy_hit_real_target() {
    for flash in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 1.;
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let loadout = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        for (id, x) in [(1, 40.), (2, 100.), (3, 20.), (4, 180.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x, y: 50. };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = if flash {
            "spell_copy".into()
        } else {
            "linked_damage".into()
        };
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        p.data.last_spell = Some(player::SpellRecord {
            kind: "linked_damage".into(),
            level: 18,
            base_cost: 5.,
            echo_bonus: 0,
        });
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 55., y: 50. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        let spell_copier = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .unwrap()
            .0;
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: card,
            }],
            0.05,
        );
        let mut copied = false;
        let mut damage = false;
        for _ in 0..120 {
            b.advance(vec![], 0.05);
            copied |= b.events.iter().any(|e| matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.effect_id=="linked_damage" && c.source==spell_copier && c.target_unit==Some(StateId(2)) && c.values["damage"]==50.));
            damage |= b.events.iter().any(|e| matches!(&e.event,crate::cards::CardEvent::DamageResolved{source:Some(s),target:StateId(2),before,after,..} if *s==spell_copier && before>after));
        }
        assert!(copied && damage, "flash={flash}");
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!((p.data.mana - if flash { 4. } else { 5. }).abs() < 1e-8);
    }
}
#[test]
fn polymorph_respects_target_control_immunity() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 80.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::ControlImmune, false);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "bouncing_control".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    let mut saw_projectile = false;
    for _ in 0..80 {
        b.advance(vec![], 1. / 60.);
        saw_projectile |= b.active.values().any(|s| {
            s.moving_visual()
                .is_some_and(|(_, _, name)| name == "bouncing_control")
        });
    }
    let target = b.active[&StateId(2)].unit().unwrap();
    assert!(saw_projectile);
    assert_eq!(target.dynamic.health, 5000.);
    assert_eq!(target.effective().move_speed_multiplier, 1.);
    assert!(!target.modifiers.has_breakable_vulnerability());
}
#[test]
fn polymorph_bounces_without_stacking_and_control_duration_depends_on_kind() {
    struct Dummy(Unit);
    impl State for Dummy {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome::default()
        }
        fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
    }
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 80.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let base = b.active[&StateId(2)].unit().unwrap().base;
    let animal = b.insert_initial(Box::new(Dummy(Unit {
        base,
        dynamic: UnitDynamic {
            position: Point { x: 105., y: 80. },
            facing: 0.,
            health: 5000.,
        },
        modifiers: Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    })));
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "bouncing_control".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..70 {
        b.advance(vec![], 1. / 60.);
    }
    let wizard = b.active[&StateId(2)].unit().unwrap();
    let creature = b.active[&animal].unit().unwrap();
    assert_eq!(wizard.effective().move_speed_multiplier, 0.5);
    assert!(!wizard.effective().block_attack);
    assert_eq!(creature.effective().move_speed_multiplier, 0.5);
    assert!(creature.effective().block_attack && creature.effective().block_move);
    for _ in 0..135 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier,
        1.
    );
    assert!(b.active[&animal].unit().unwrap().effective().block_attack);
    for _ in 0..100 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active[&animal].unit().unwrap().effective().block_attack);
}
#[test]
fn polymorph_simultaneous_controls_do_not_stack() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 160.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "bouncing_control".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 160., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..22 {
        b.advance(vec![], 1. / 60.);
    }
    let ctx = b
        .active
        .values()
        .filter_map(|s| s.effect_context())
        .find(|c| c.kind == "bouncing_control")
        .unwrap()
        .clone();
    b.insert_initial(Box::new(crate::cards::bouncing_control::Control::new(
        ctx.clone(),
        StateId(2),
    )));
    b.insert_initial(Box::new(crate::cards::bouncing_control::Control::new(
        ctx,
        StateId(2),
    )));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier,
        0.5
    );
}
#[test]
fn stone_taunt_interrupts_real_player_cast_and_prevents_release() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    for (id, position) in [
        (1, Point { x: 50., y: 80. }),
        (2, Point { x: 120., y: 55. }),
    ] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = position;
    }
    let mut cards = Vec::new();
    for (id, kind, cost) in [(1, "self_protecting_statue", 6.), (2, "disarming", 3.)] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = cost;
        cards.push(p.data.deck[0].id);
    }
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: cards[1],
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    assert!(b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .casting
        .is_some());
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: cards[0],
            target: Point { x: 90., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..6 {
        b.advance(vec![], 1. / 60.);
    }
    let enemy = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(enemy.data.casting.is_none());
    assert!(enemy.unit.effective().block_cast);
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&StateId(1)].unit().unwrap().dynamic.health, 5000.);
}
#[test]
fn troll_real_battle_spawn_and_three_attack_cycle() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 105.)] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y: 80. };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "troll".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let troll = b
        .active
        .iter()
        .find(|(_, s)| {
            s.effect_context()
                .is_some_and(|ctx| ctx.effect_id == "troll")
        })
        .map(|(id, _)| *id)
        .expect("troll spawned");
    let unit = b.active[&troll].unit().unwrap();
    assert_eq!(unit.base.max_health, 1014.);
    assert!(
        (unit.dynamic.position.x - 80.).abs() < 1e-6,
        "manual summon anchor clamps to 30"
    );
    assert!(!b.snapshot().units.iter().any(|u| u.name == "巨怪"));
    for _ in 0..10 {
        b.advance(vec![], 0.05);
    }
    assert!(b.snapshot().units.iter().any(|u| u.name == "巨怪"));
    for _ in 0..260 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        5000. - 221. - 221. - 354.
    );
}
#[test]
fn troll_attack_rate_changes_live_complete_cycle() {
    for (multiplier, expected) in [(1., 4.4), (1.4, 0.1 + 4.3 / 1.4)] {
        let mut cfg = test_config();
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 1.;
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 50.), (2, 105.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x, y: 80. };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "troll".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 80., y: 80. },
            }],
            1. / 60.,
        );
        b.advance(vec![], 1. / 60.);
        let troll = b
            .active
            .iter()
            .find(|(_, state)| {
                state
                    .effect_context()
                    .is_some_and(|ctx| ctx.effect_id == "troll")
            })
            .map(|(id, _)| *id)
            .unwrap();
        b.active
            .get_mut(&troll)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(998), 0, Modifier::AttackSpeed(multiplier), false);
        let mut hits = Vec::new();
        for _ in 0..700 {
            b.advance(vec![], 1. / 60.);
            if let Some(hit) = b.events.iter().find(|e| matches!(&e.event,
                    crate::cards::CardEvent::DamageResolved { source: Some(source), target, before, after, .. }
                    if *source == troll && *target == StateId(2) && after < before) && hits.last() != Some(&e.tick)) {
                    hits.push(hit.tick);
                }
            if hits.len() >= 2 {
                break;
            }
        }
        assert_eq!(hits.len(), 2, "two committed troll attacks");
        let interval = (hits[1] - hits[0]) as f64 / 60.;
        assert!(
            (interval - expected).abs() <= 2. / 60.,
            "rate={multiplier} interval={interval}"
        );
    }
}
#[test]
fn troll_ignores_airborne_enemy_and_retargets_on_landing() {
    let mut cfg = test_config();
    cfg.player_max_health = 5000.;
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 105.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        if id == 2 {
            unit.height = Height::Air;
        }
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "troll".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        0.05,
    );
    for _ in 0..120 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 5000.);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .height = Height::Ground;
    for _ in 0..40 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 4779.);
}
#[test]
fn forced_puller_auto_flashback_and_spell_copier_use_same_effect_without_extra_cost() {
    for flash in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 1.;
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let loadout = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        for (id, x) in [(1, 40.), (2, 150.), (3, 20.), (4, 180.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x, y: 50. };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = if flash {
            "spell_copy".into()
        } else {
            "forced_puller".into()
        };
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        p.data.last_spell = Some(player::SpellRecord {
            kind: "forced_puller".into(),
            level: 18,
            base_cost: 4.,
            echo_bonus: 0,
        });
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 55., y: 50. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: card,
            }],
            0.05,
        );
        let accepted = b
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _)
                    if c.instance_id == Some(card) =>
                {
                    Some(c)
                }
                _ => None,
            })
            .expect("auto cast accepted");
        assert_eq!(accepted.kind, "forced_puller");
        assert_eq!(
            accepted.played_kind,
            if flash { "spell_copy" } else { "forced_puller" }
        );
        assert_eq!(accepted.values["damage"], 505.);
        let mut copied = false;
        for _ in 0..100 {
            b.advance(vec![], 0.05);
            copied |= b.events.iter().any(|e| {
                matches!(&e.event,
                    crate::cards::CardEvent::EffectExecuted(c) if c.effect_id == "forced_puller"
                    && c.invocation == crate::cards::Invocation::Effect
                    && c.source != StateId(1) && c.owner == 1 && c.values["damage"] == 505.)
            });
        }
        assert!(
            copied,
            "SpellCopier must execute the copied effective definition"
        );
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!((p.data.mana - if flash { 5. } else { 6. }).abs() < 1e-8);
    }
}
#[test]
fn inflate_auto_flashback_and_spell_copier_use_same_effect_without_extra_cost() {
    for flash in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 1.;
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let loadout = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        for (id, x) in [(1, 40.), (2, 150.), (3, 20.), (4, 180.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x, y: 50. };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let initial_health = b.active[&StateId(2)].unit().unwrap().dynamic.health;
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = if flash {
            "spell_copy".into()
        } else {
            "local_control".into()
        };
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        p.data.last_spell = Some(player::SpellRecord {
            kind: "local_control".into(),
            level: 18,
            base_cost: 3.,
            echo_bonus: 0,
        });
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 55., y: 50. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: card,
            }],
            0.05,
        );
        let accepted = b
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _)
                    if c.instance_id == Some(card) =>
                {
                    Some(c)
                }
                _ => None,
            })
            .expect("auto cast accepted");
        assert_eq!(accepted.kind, "local_control");
        assert_eq!(
            accepted.played_kind,
            if flash { "spell_copy" } else { "local_control" }
        );
        assert_eq!(accepted.values["damage"], 152.);
        let mut copied = false;
        for _ in 0..100 {
            b.advance(vec![], 0.05);
            copied |= b.events.iter().any(|e| {
                matches!(&e.event,
                    crate::cards::CardEvent::EffectExecuted(c) if c.effect_id == "local_control"
                    && c.invocation == crate::cards::Invocation::Effect
                    && c.source != StateId(1) && c.owner == 1 && c.values["damage"] == 152.)
            });
        }
        assert!(
            copied,
            "SpellCopier must execute the copied effective definition"
        );
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!((p.data.mana - if flash { 6. } else { 7. }).abs() < 1e-8);
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            initial_health - 304.,
            "both the actual cast and SpellCopier copy must deal damage"
        );
    }
}
#[test]
fn polymorph_auto_flashback_and_spell_copier_use_effective_context() {
    for flash in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 1.;
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let loadout = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        for (id, x) in [(1, 40.), (2, 150.), (3, 20.), (4, 180.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x, y: 50. };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = if flash {
            "spell_copy".into()
        } else {
            "bouncing_control".into()
        };
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 2.;
        p.data.last_spell = Some(player::SpellRecord {
            kind: "bouncing_control".into(),
            level: 18,
            base_cost: 2.,
            echo_bonus: 0,
        });
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 55., y: 50. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: card,
            }],
            0.05,
        );
        let accepted = b
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _)
                    if c.instance_id == Some(card) =>
                {
                    Some(c)
                }
                _ => None,
            })
            .expect("auto cast accepted");
        assert_eq!(accepted.kind, "bouncing_control");
        assert_eq!(
            accepted.played_kind,
            if flash {
                "spell_copy"
            } else {
                "bouncing_control"
            }
        );
        assert_eq!(accepted.values["damage_cap"], 114.);
        let mut copied = false;
        let mut slowed = false;
        for _ in 0..100 {
            b.advance(vec![], 0.05);
            copied |= b.events.iter().any(|e| matches!(&e.event, crate::cards::CardEvent::EffectExecuted(c)
                    if c.effect_id == "bouncing_control" && c.invocation == crate::cards::Invocation::Effect
                    && c.source != StateId(1) && c.owner == 1 && c.values["damage_cap"] == 114.));
            slowed |= b.active[&StateId(2)]
                .unit()
                .unwrap()
                .effective()
                .move_speed_multiplier
                == 0.5;
        }
        assert!(
            copied,
            "SpellCopier must execute polymorph with its effective definition"
        );
        assert!(
            slowed,
            "at least one actual projectile must apply its control"
        );
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!((p.data.mana - if flash { 7. } else { 8. }).abs() < 1e-8);
    }
}
#[test]
fn freeze_auto_flashback_and_spell_copier_use_same_effect_without_extra_cost() {
    for flash in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 1.;
        cfg.player_max_health = 5000.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let loadout = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        for (id, x) in [(1, 40.), (2, 150.), (3, 20.), (4, 180.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point {
                x,
                y: if id == 4 { 130. } else { 50. },
            };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let initial_health = b.active[&StateId(2)].unit().unwrap().dynamic.health;
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = if flash {
            "spell_copy".into()
        } else {
            "freezing_zone".into()
        };
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        p.data.last_spell = Some(player::SpellRecord {
            kind: "freezing_zone".into(),
            level: 18,
            base_cost: 5.,
            echo_bonus: 0,
        });
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 55., y: 50. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        let spell_copier = b
            .active
            .iter()
            .find_map(|(&id, state)| {
                (state.unit_visual_name() == Some("spell_copier")).then_some(id)
            })
            .unwrap();
        let unit = b.active.get_mut(&spell_copier).unwrap().unit_mut().unwrap();
        unit.base.attack_range = 0.;
        unit.base.move_speed = 0.;
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: card,
            }],
            0.05,
        );
        let accepted = b
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _)
                    if c.instance_id == Some(card) =>
                {
                    Some(c)
                }
                _ => None,
            })
            .expect("auto cast accepted");
        assert_eq!(accepted.kind, "freezing_zone");
        assert_eq!(
            accepted.played_kind,
            if flash { "spell_copy" } else { "freezing_zone" }
        );
        assert_eq!(accepted.values["initial_damage"], 68.);
        let mut copied = false;
        for _ in 0..160 {
            b.advance(vec![], 0.05);
            copied |= b.events.iter().any(|e| {
                matches!(&e.event,
                    crate::cards::CardEvent::EffectExecuted(c) if c.effect_id == "freezing_zone"
                    && c.invocation == crate::cards::Invocation::Effect
                    && c.source != StateId(1) && c.owner == 1 && c.values["initial_damage"] == 68.)
            });
        }
        assert!(
            copied,
            "SpellCopier must execute the copied effective definition"
        );
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!((p.data.mana - if flash { 4. } else { 5. }).abs() < 1e-8);
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            initial_health - 680.,
            "both the actual cast and SpellCopier copy must deal damage"
        );
    }
}
#[test]
fn spell_copier_copy_uses_effect_policy_not_manual_target() {
    for (kind, manual_x, expected_x) in [
        ("disarming", 145., 180.),
        ("explosive_firework", 180., 145.),
        ("exploding_sand", 145., 180.),
    ] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 1.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let loadout = setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        );
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        for (id, pos, hp) in [
            (2, Point { x: 145., y: 50. }, 5000.),
            (4, Point { x: 180., y: 50. }, 2000.),
        ] {
            let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            u.dynamic.position = pos;
            u.dynamic.health = hp;
        }
        let cost = b.config.card_definitions[kind].base_cost;
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = cost;
        let card = p.data.deck[0].id;
        let visible = b.snapshot().for_player(1);
        assert!(
            visible
                .private
                .unwrap()
                .hand
                .iter()
                .any(|c| c.id == card && c.spell_copier_copyable),
            "{kind}"
        );
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 55., y: 50. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point {
                    x: manual_x,
                    y: 50.,
                },
            }],
            0.05,
        );
        let mut target = None;
        for _ in 0..80 {
            b.advance(vec![], 0.05);
            for e in &b.events {
                if let crate::cards::CardEvent::EffectExecuted(c) = &e.event {
                    if c.effect_id == kind
                        && c.invocation == crate::cards::Invocation::Effect
                        && c.owner == 1
                    {
                        target = Some(c.target);
                    }
                }
            }
        }
        assert_eq!(
            target,
            Some(Point {
                x: expected_x,
                y: 50.
            }),
            "{kind}"
        );
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!(
            (p.data.mana - (10. - cost)).abs() < 1e-8,
            "copy must not charge owner: {kind}"
        );
    }
}
#[test]
fn spell_copier_heal_copy_targets_her_own_low_health_and_heals() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 30., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let spell_copier = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.active
        .get_mut(&spell_copier)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 100.;
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "healing_drip".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::CastSelf {
            player: 1,
            card_id: card,
            target: Point { x: 0., y: 0. },
        }],
        0.05,
    );
    let mut copied = false;
    for _ in 0..80 {
        b.advance(vec![], 0.05);
        copied|=b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.effect_id=="healing_drip"&&c.invocation==crate::cards::Invocation::Effect&&c.source==spell_copier&&c.target_unit==Some(spell_copier)));
    }
    assert!(copied, "copy must select the actual low-health caster");
    assert!(b.active[&spell_copier].unit().unwrap().dynamic.health > 100.);
}
#[test]
fn duo_spell_copier_snapshot_owner_distinguishes_allied_companions() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let mut summons = vec![];
    for (id, y) in [(1, 50.), (3, 130.)] {
        let player = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        player.data.companion_elapsed = player.data.companion_duration;
        summons.push(Input::Companion {
            player: id as usize,
            card_id: player.data.companions[0].id,
            target: Point { x: 60., y },
        });
    }
    b.advance_inputs(summons, 0.05);
    b.advance(vec![], 0.05);
    let snapshot = serde_json::to_value(b.snapshot().for_player(1)).unwrap();
    let mut owners: Vec<_> = snapshot["units"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|u| u["name"] == "spell_copier")
        .map(|u| u["owner"].as_u64().unwrap())
        .collect();
    owners.sort_unstable();
    assert_eq!(owners, vec![1, 3]);
}
#[test]
fn duo_mode_level_override_is_used_by_spell_copier_copy() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    cfg.duo.card_level_overrides.insert(
        "speed_increasing_spell".into(),
        BTreeMap::from([(18, BTreeMap::from([("heal".into(), 250.)]))]),
    );
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let player = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.companion_elapsed = player.data.companion_duration;
    let companion = player.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 60., y: 50. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let spell_copier = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.active
        .get_mut(&spell_copier)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 100.;
    let player = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let index = player
        .data
        .deck
        .iter()
        .position(|c| c.kind == "speed_increasing_spell")
        .unwrap();
    player.data.deck.swap(0, index);
    let card_id = player.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 40., y: 50. },
        }],
        0.05,
    );
    let mut copied = false;
    for _ in 0..60 {
        b.advance(vec![], 0.05);
        copied|=b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.kind=="speed_increasing_spell"&&c.source==spell_copier&&c.level==18&&c.values.get("heal")==Some(&250.)));
    }
    assert!(copied);
    assert_eq!(b.active[&spell_copier].unit().unwrap().dynamic.health, 350.);
}
#[test]
fn duo_disarm_hits_both_enemies_but_not_allies() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, x) in [(1, 40.), (3, 65.), (2, 150.), (4, 175.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 50. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let index = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "disarming")
        .unwrap();
    p.data.deck.swap(0, index);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 200., y: 50. },
        }],
        0.05,
    );
    for _ in 0..25 {
        b.advance(vec![], 0.05);
    }
    let ally = b.active[&StateId(3)].unit().unwrap();
    assert_eq!(ally.dynamic.health, ally.base.max_health);
    assert!(!ally.effective().block_cast);
    for (id, damage) in [(2, 300.), (4, 225.)] {
        let u = b.active[&StateId(id)].unit().unwrap();
        assert_eq!(u.dynamic.health, u.base.max_health - damage);
        assert!(u.effective().block_cast);
    }
}
#[test]
fn duo_healing_channel_targets_living_ally_and_stops_on_knockdown() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "healing_drip",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 1000.;
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let index = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "healing_drip")
        .unwrap();
    p.data.deck.swap(0, index);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 40., y: 120. },
        }],
        0.05,
    );
    for _ in 0..20 {
        b.advance(vec![], 0.05);
    }
    assert!(b.active[&StateId(3)].unit().unwrap().dynamic.health > 1000.);
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    assert!(b.active[&StateId(3)].is_dead());
    for _ in 0..30 {
        b.advance(vec![], 0.05);
    }
    assert!(b.active[&StateId(3)].is_dead());
    assert!(b.active[&StateId(3)].unit().unwrap().dynamic.health <= 0.);
}
#[test]
fn duo_essence_heals_both_allies_and_excludes_enemies_in_same_area() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "area_heal",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, x, y) in [
        (1, 115., 50.),
        (3, 115., 70.),
        (2, 135., 50.),
        (4, 135., 70.),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x, y };
        u.dynamic.health = 1000.;
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "area_heal")
        .unwrap();
    p.data.deck.swap(0, i);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 125., y: 60. },
        }],
        0.05,
    );
    for _ in 0..25 {
        b.advance(vec![], 0.05);
    }
    for id in [1, 3] {
        assert!(b.active[&StateId(id)].unit().unwrap().dynamic.health > 1000.);
    }
    for id in [2, 4] {
        assert_eq!(b.active[&StateId(id)].unit().unwrap().dynamic.health, 1000.);
    }
}
#[test]
fn duo_mist_hides_both_allies_from_enemies_but_not_teammates() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "hiding_fog",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 50., y: 50. };
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "hiding_fog")
        .unwrap();
    p.data.deck.swap(0, i);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 45., y: 50. },
        }],
        0.05,
    );
    for _ in 0..30 {
        b.advance(vec![], 0.05);
    }
    for id in [1, 3] {
        assert!(b.active[&StateId(id)].unit().unwrap().effective().invisible);
    }
    let friend = b.snapshot().for_player(3);
    assert!(friend.players.iter().any(|p| p.id == 1));
    assert!(friend.players.iter().any(|p| p.id == 3));
    for id in [2, 4] {
        let enemy = b.snapshot().for_player(id);
        assert!(!enemy.players.iter().any(|p| p.id == 1 || p.id == 3));
    }
}
#[test]
fn duo_mind_read_can_select_either_living_enemy() {
    let mut observed = std::collections::BTreeSet::new();
    for seed in 0..24 {
        let mut cfg = BattleConfig::default();
        cfg.battle_seed = Some(seed);
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 1.;
        let loadouts = std::array::from_fn(|_| {
            setup(
                &[
                    "disarming",
                    "spell_copy",
                    "circling_birds",
                    "biting_cat",
                    "random_lightning",
                    "flying_broomstick",
                    "exploding_sand",
                    "speed_increasing_spell",
                ],
                18,
                "resource_painter",
            )
        });
        let mut b = Battle::with_duo_loadouts(cfg, loadouts).unwrap();
        for (id, kind) in [(2, "explosive_firework"), (4, "area_heal")] {
            let p = b
                .active
                .get_mut(&StateId(id))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            for c in p.data.deck.iter_mut().take(4) {
                c.kind = kind.into();
                c.level = 18;
            }
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "card_stealer".into();
        p.data.deck[0].cost = 4.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 40., y: 50. },
            }],
            0.05,
        );
        for _ in 0..15 {
            b.advance(vec![], 0.05);
        }
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        observed.insert(p.data.deck[4].kind.clone());
        let chosen = if p.data.deck[4].kind == "explosive_firework" {
            2
        } else {
            4
        };
        assert_eq!(p.data.card_notices.len(), 1);
        assert_eq!(
            b.active[&StateId(chosen)]
                .as_any()
                .downcast_ref::<PlayerState>()
                .unwrap()
                .data
                .card_notices
                .len(),
            1
        );
        assert!(b.active[&StateId(3)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .card_notices
            .is_empty());
        assert!(b.active[&StateId(if chosen == 2 { 4 } else { 2 })]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .card_notices
            .is_empty());
    }
    assert_eq!(
        observed,
        ["area_heal".to_string(), "explosive_firework".to_string()]
            .into_iter()
            .collect()
    );
}
#[test]
fn duo_chain_spells_bounce_between_enemies_without_hitting_ally() {
    for kind in ["bouncing_dart", "bouncing_aoe"] {
        let mut cfg = BattleConfig::default();
        cfg.battle_seed = Some(7);
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 1.;
        let loadouts = std::array::from_fn(|_| {
            setup(
                &[
                    "disarming",
                    "spell_copy",
                    "circling_birds",
                    "biting_cat",
                    "random_lightning",
                    "flying_broomstick",
                    "exploding_sand",
                    "speed_increasing_spell",
                ],
                18,
                "resource_painter",
            )
        });
        let mut b = Battle::with_duo_loadouts(cfg, loadouts).unwrap();
        for (id, x) in [(1, 40.), (2, 150.), (3, 100.), (4, 185.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x, y: 50. };
            unit.modifiers
                .register(StateId(900 + id), 0, Modifier::BlockAttack, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].cost = if kind == "bouncing_dart" { 4. } else { 5. };
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 200., y: 50. },
            }],
            0.05,
        );
        for _ in 0..200 {
            b.advance(vec![], 0.05);
        }
        for id in [2, 4] {
            let u = b.active[&StateId(id)].unit().unwrap();
            assert!(
                u.dynamic.health < u.base.max_health,
                "{kind} missed enemy {id}"
            );
        }
        let ally = b.active[&StateId(3)].unit().unwrap();
        assert_eq!(ally.dynamic.health, ally.base.max_health, "{kind} hit ally");
    }
}
#[test]
fn duo_rescue_survives_rejected_cast_but_stops_on_accepted_cast() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    let before = serde_json::to_value(b.snapshot().for_player(3)).unwrap();
    assert_eq!(
        before["players"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == 3)
            .unwrap()["rescue_available"],
        true
    );
    let enemy_view = serde_json::to_value(b.snapshot().for_player(2)).unwrap();
    assert!(enemy_view["players"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == 3)
        .unwrap()
        .get("rescue_available")
        .is_none());
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        0.5,
    );
    b.advance_inputs(
        vec![Input::Cast {
            player: 3,
            card_id: u64::MAX,
            target: Point { x: 40., y: 120. },
        }],
        0.1,
    );
    let rescuer = b.active[&StateId(3)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(rescuer.rescue_target, Some(1));
    let during = serde_json::to_value(b.snapshot().for_player(3)).unwrap();
    assert_eq!(
        during["players"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == 3)
            .unwrap()["rescue_available"],
        false
    );
    assert_eq!(rescuer.data.mana, 10.);
    let p = b
        .active
        .get_mut(&StateId(3))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "speed_increasing_spell")
        .unwrap();
    p.data.deck.swap(0, i);
    let card_id = p.data.deck[0].id;
    let before = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .rescue_progress;
    b.advance_inputs(
        vec![Input::Cast {
            player: 3,
            card_id,
            target: Point { x: 40., y: 120. },
        }],
        0.1,
    );
    let rescuer = b.active[&StateId(3)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(rescuer.rescue_target.is_none());
    assert!(rescuer.data.mana < 10.);
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .rescue_progress,
        before
    );
}
#[test]
fn duo_sand_hits_enemies_not_allies_and_keeps_enemy_players_in_half() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, x, y) in [
        (1, 90., 90.),
        (3, 115., 90.),
        (2, 130., 85.),
        (4, 140., 95.),
    ] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let index = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "exploding_sand")
        .unwrap();
    p.data.deck.swap(0, index);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 145., y: 90. },
        }],
        0.05,
    );
    for _ in 0..40 {
        b.advance(vec![], 0.05);
    }
    let ally = b.active[&StateId(3)].unit().unwrap();
    assert_eq!(ally.dynamic.health, ally.base.max_health);
    for id in [2, 4] {
        let u = b.active[&StateId(id)].unit().unwrap();
        assert!(u.dynamic.health < u.base.max_health);
        assert!(u.dynamic.position.x >= 125.);
    }
}
#[test]
fn duo_rescue_continues_after_real_ordinary_attack_damage() {
    let cfg = BattleConfig::default();
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 120., y: 120. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 135., y: 120. };
    b.advance(vec![], 0.05);
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        0.05,
    );
    for _ in 0..50 {
        b.advance(vec![], 0.05);
        let u = b.active[&StateId(3)].unit().unwrap();
        if u.dynamic.health < u.base.max_health {
            break;
        }
    }
    let rescuer = b.active[&StateId(3)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(rescuer.unit.dynamic.health < rescuer.unit.base.max_health);
    assert_eq!(rescuer.rescue_target, Some(1));
    assert!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .rescue_progress
            > 0.
    );
}
#[test]
fn duo_cat_damage_and_pull_do_not_interrupt_rescue() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    cfg.duo.rescue_seconds = 20.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        0.05,
    );
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "biting_cat")
        .unwrap();
    p.data.deck.swap(0, i);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id,
            target: Point { x: 35., y: 120. },
        }],
        0.05,
    );
    for _ in 0..75 {
        b.advance(vec![], 0.05);
    }
    let rescuer = b.active[&StateId(3)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(rescuer.unit.dynamic.health < rescuer.unit.base.max_health);
    assert_eq!(rescuer.rescue_target, Some(1));
    assert!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .rescue_progress
            > 3.
    );
}
#[test]
fn duo_cat_hits_both_enemies_and_excludes_ally() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadouts = std::array::from_fn(|_| {
        setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "resource_painter",
        )
    });
    let mut b = Battle::with_duo_loadouts(cfg, loadouts).unwrap();
    for (id, position) in [
        (2, Point { x: 150., y: 80. }),
        (4, Point { x: 170., y: 80. }),
        (3, Point { x: 125., y: 80. }),
    ] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = position;
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "biting_cat")
        .unwrap();
    p.data.deck.swap(0, i);
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        0.05,
    );
    for _ in 0..75 {
        b.advance(vec![], 0.05);
    }
    for id in [2, 4] {
        let u = b.active[&StateId(id)].unit().unwrap();
        assert!(u.dynamic.health < u.base.max_health, "enemy {id}");
        assert!(u.dynamic.position.x >= 125.);
    }
    let ally = b.active[&StateId(3)].unit().unwrap();
    assert_eq!(ally.dynamic.health, ally.base.max_health);
}
#[test]
fn duo_sand_interrupts_rescue_but_knockback_does_not_prevent_restart() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    cfg.duo.rescue_seconds = 20.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        0.1,
    );
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "exploding_sand")
        .unwrap();
    p.data.deck.swap(0, i);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id,
            target: Point { x: 35., y: 120. },
        }],
        0.05,
    );
    for _ in 0..35 {
        b.advance(vec![], 0.05);
        if b.active[&StateId(3)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .rescue_target
            .is_none()
        {
            break;
        }
    }
    let p = b.active[&StateId(3)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(p.rescue_target.is_none());
    assert!(p.unit.dynamic.health < p.unit.base.max_health);
    let before = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .rescue_progress;
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        0.05,
    );
    assert_eq!(
        b.active[&StateId(3)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .rescue_target,
        Some(1)
    );
    assert!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .rescue_progress
            > before
    );
    assert!(b.active.values().chain(b.pending.values()).any(|s| s
        .as_any()
        .downcast_ref::<crate::movement::ForcedMove>()
        .is_some_and(|m| m.target() == StateId(3))));
}
#[test]
fn duo_independent_book_effect_still_updates_owners_hand_after_knockdown() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "randomized_book",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "randomized_book")
        .unwrap();
    p.data.deck.swap(0, i);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 40., y: 50. },
        }],
        0.05,
    );
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    assert!(b.active[&StateId(1)].is_dead());
    for _ in 0..90 {
        b.advance(vec![], 0.05);
    }
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(p.dead);
    assert!(p
        .data
        .deck
        .iter()
        .take(4)
        .all(|card| card.flags.get("from_book") == Some(&true)));
}
#[test]
fn duo_book_gift_selects_living_enemy_instead_of_downed_enemy() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "randomized_book",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "randomized_book")
        .unwrap();
    p.data.deck.swap(0, i);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 40., y: 50. },
        }],
        0.05,
    );
    for _ in 0..90 {
        b.advance(vec![], 0.05);
    }
    let down = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(down.dead);
    assert_eq!(down.data.deck.len(), 8);
    let alive = b.active[&StateId(4)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(alive.data.deck[4].flags.get("from_book"), Some(&true));
    assert_eq!(alive.data.card_notices.len(), 1);
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .card_notices
            .len(),
        1
    );
    assert!(b.active[&StateId(3)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .card_notices
        .is_empty());
    assert!(down.data.card_notices.is_empty());
}
#[test]
fn duo_independent_cat_rewards_downed_owner_after_hitting_enemy() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "biting_cat")
        .unwrap();
    p.data.deck.swap(0, i);
    let card_id = p.data.deck[0].id;
    let before = p.data.move_cards;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 210., y: 50. },
        }],
        0.05,
    );
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    for _ in 0..70 {
        b.advance(vec![], 0.05);
    }
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(p.dead);
    assert!(p.data.move_cards > before);
}
#[test]
fn duo_rescuer_knocked_down_on_completion_tick_does_not_revive_ally() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        3.9,
    );
    let saved = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .rescue_progress;
    assert!(saved > 3.8 && saved < 4.);
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.2);
    assert!(b.active[&StateId(1)].is_dead());
    assert!(b.active[&StateId(3)].is_dead());
    assert_eq!(b.result, Some(BattleResult::TeamWinner { team: Team::B }));
}
#[test]
fn duo_revive_protection_blocks_enemy_sand_but_allows_ally_heal_and_own_broom() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    cfg.duo.rescue_seconds = 0.1;
    let loadout = setup(
        &[
            "healing_drip",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    b.advance_inputs(
        vec![Input::Rescue {
            player: 3,
            target_player: 1,
        }],
        0.1,
    );
    let revived = b.active[&StateId(1)].unit().unwrap();
    let initial = revived.dynamic.position;
    let hp = revived.dynamic.health;
    assert!(revived.effective().control_immune);
    let enemy = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = enemy
        .data
        .deck
        .iter()
        .position(|c| c.kind == "exploding_sand")
        .unwrap();
    enemy.data.deck.swap(0, i);
    let sand = enemy.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: sand,
            target: initial,
        }],
        0.05,
    );
    for _ in 0..32 {
        b.advance(vec![], 0.05);
    }
    let protected = b.active[&StateId(1)].unit().unwrap();
    assert_eq!(protected.dynamic.health, hp);
    assert_eq!(protected.dynamic.position, initial);
    assert!(protected.effective().control_immune);
    let ally = b
        .active
        .get_mut(&StateId(3))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = ally
        .data
        .deck
        .iter()
        .position(|c| c.kind == "healing_drip")
        .unwrap();
    ally.data.deck.swap(0, i);
    let heal = ally.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 3,
            card_id: heal,
            target: initial,
        }],
        0.05,
    );
    for _ in 0..12 {
        b.advance(vec![], 0.05);
    }
    assert!(b.active[&StateId(1)].unit().unwrap().dynamic.health > hp);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "flying_broomstick")
        .unwrap();
    p.data.deck.swap(0, i);
    let broom = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: broom,
            target: Point { x: 100., y: 50. },
        }],
        0.05,
    );
    for _ in 0..12 {
        b.advance(vec![], 0.05);
    }
    let p = b.active[&StateId(1)].unit().unwrap();
    assert!(p.dynamic.position.x > initial.x);
    assert!(p.effective().control_immune);
}
#[test]
fn duo_same_team_spell_copiers_only_copy_their_own_players_casts() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "spell_copier",
    );
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (player, target) in [
        (1, Point { x: 60., y: 50. }),
        (3, Point { x: 60., y: 120. }),
    ] {
        let p = b
            .active
            .get_mut(&StateId(player))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        let card_id = p.data.companions[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: player as usize,
                card_id,
                target,
            }],
            0.05,
        );
    }
    b.advance(vec![], 0.05);
    let mut companions: Vec<_> = b
        .active
        .iter()
        .filter(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .map(|(&id, s)| (id, s.unit().unwrap().dynamic.position.y))
        .collect();
    companions.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert_eq!(companions.len(), 2);
    let (first, second) = (companions[0].0, companions[1].0);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "speed_increasing_spell")
        .unwrap();
    p.data.deck.swap(0, i);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 40., y: 50. },
        }],
        0.05,
    );
    let mut first_copied = false;
    let mut second_copied = false;
    for _ in 0..60 {
        b.advance(vec![], 0.05);
        for e in &b.events {
            if let crate::cards::CardEvent::EffectExecuted(c) = &e.event {
                if c.kind == "speed_increasing_spell"
                    && c.invocation == crate::cards::Invocation::Effect
                {
                    first_copied |= c.source == first;
                    second_copied |= c.source == second;
                }
            }
        }
    }
    assert!(first_copied);
    assert!(!second_copied);
}
#[test]
fn duo_summoned_spell_copier_keeps_moving_after_owner_knockdown() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    let loadouts = std::array::from_fn(|_| {
        setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "spell_copier",
        )
    });
    let mut b = Battle::with_duo_loadouts(cfg, loadouts).unwrap();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let card = p.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 60., y: 50. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.1);
    assert!(b.active[&StateId(1)].is_dead());
    let before = b.active[&id].unit().unwrap().dynamic.position;
    for _ in 0..20 {
        b.advance(vec![], 0.05);
    }
    let unit = b.active[&id].unit().unwrap();
    assert_eq!(unit.team, Team::A);
    assert!(unit.dynamic.position.distance(before) > 1.);
}
#[test]
fn duo_knockdown_during_broom_returns_to_authoritative_start() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let loadouts = std::array::from_fn(|_| {
        setup(
            &[
                "disarming",
                "spell_copy",
                "circling_birds",
                "biting_cat",
                "random_lightning",
                "flying_broomstick",
                "exploding_sand",
                "speed_increasing_spell",
            ],
            18,
            "resource_painter",
        )
    });
    let mut b = Battle::with_duo_loadouts(cfg, loadouts).unwrap();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let card = p
        .data
        .deck
        .iter()
        .find(|c| c.kind == "flying_broomstick")
        .unwrap()
        .clone();
    // Bring the selected instance into a usable slot without duplicating it.
    let index = p.data.deck.iter().position(|c| c.id == card.id).unwrap();
    p.data.deck.swap(0, index);
    let origin = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card.id,
            target: Point { x: 90., y: 50. },
        }],
        0.05,
    );
    for _ in 0..5 {
        b.advance(vec![], 0.05);
    }
    let position = b.active[&StateId(1)].unit().unwrap().dynamic.position;
    assert!(position.distance(origin) > 1.);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(p.dead);
    assert_eq!(p.unit.dynamic.position, origin);
    assert_eq!(p.unit.height, Height::Ground);
    assert_eq!(p.target, origin);
    b.advance(vec![], 0.05);
    assert_eq!(
        b.active[&StateId(1)].unit().unwrap().dynamic.position,
        origin
    );
}
#[test]
fn duo_knockdown_during_windup_keeps_committed_echo_cost_and_rotation() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut deck = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    deck.echo = Some("expensive_spell_caster".into());
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| deck.clone())).unwrap();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo_cast_count = 2;
    let i = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "disarming")
        .unwrap();
    p.data.deck.swap(0, i);
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 210., y: 50. },
        }],
        0.05,
    );
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(p.data.casting.is_some());
    assert_eq!(p.data.echo_cast_count, 0);
    assert!(p.data.deck.iter().take(4).all(|c| c.id != card));
    let mana = p.data.mana;
    let boosted: Vec<_> = p
        .data
        .deck
        .iter()
        .filter(|c| c.flags.get("expensive_spell_caster") == Some(&true))
        .map(|c| c.id)
        .collect();
    assert!(!boosted.is_empty());
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    for _ in 0..30 {
        b.advance(vec![], 0.05);
    }
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(p.dead);
    assert!(p.data.casting.is_none());
    assert!((p.data.mana - mana).abs() < 1e-8);
    assert_eq!(p.data.echo_cast_count, 0);
    assert!(boosted.iter().all(|id| p
        .data
        .deck
        .iter()
        .any(|c| c.id == *id && c.flags.get("expensive_spell_caster") == Some(&true))));
    let enemy = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(enemy.dynamic.health, enemy.base.max_health);
}
#[test]
fn new_battle_resets_echo_counter_and_instance_enhancements() {
    let cfg = BattleConfig::default();
    let mut loadout = setup(
        &[
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ],
        18,
        "resource_painter",
    );
    loadout.echo = Some("expensive_spell_caster".into());
    let mut first = Battle::with_loadouts(cfg.clone(), [loadout.clone(), loadout.clone()]).unwrap();
    let p = first
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo_cast_count = 2;
    p.data.deck[0].parameters.insert("echo_bonus".into(), 2.);
    p.data.deck[0]
        .flags
        .insert("expensive_spell_caster".into(), true);
    let second = Battle::with_loadouts(cfg, [loadout.clone(), loadout]).unwrap();
    let snapshot = second.snapshot().for_player(1).private.unwrap();
    assert_eq!(snapshot.echo.as_deref(), Some("expensive_spell_caster"));
    assert_eq!(snapshot.echo_cast_count, 0);
    assert!(snapshot.hand.iter().all(|c| !c.expensive_spell_caster_bonus));
    let other = first.snapshot().for_player(2).private.unwrap();
    assert_eq!(other.echo_cast_count, 0);
    assert!(other.hand.iter().all(|c| !c.expensive_spell_caster_bonus));
}
