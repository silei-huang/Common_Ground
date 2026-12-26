use super::*;

#[test]
fn snail_movement_cost_only_affects_hand_and_resets_on_rotation() {
    let cfg = BattleConfig::default();
    let mut player = PlayerData::new(&cfg, 1);
    for index in [0, 4] {
        player.deck[index].kind = "cost_reducing_snail".into();
        player.deck[index].level = 18;
        player.deck[index].cost = 16.;
    }
    for _ in 0..6 {
        assert!(player.spend_move(&cfg));
    }
    assert_eq!(
        player.resolve_card(&player.deck[0], &cfg).unwrap().cost,
        10.
    );
    assert_eq!(
        player.resolve_card(&player.deck[4], &cfg).unwrap().cost,
        16.
    );
    for _ in 0..10 {
        assert!(player.spend_move(&cfg));
    }
    assert_eq!(player.resolve_card(&player.deck[0], &cfg).unwrap().cost, 0.);
    let old_id = player.deck[0].id;
    assert!(player.rotate(0));
    let old = player.deck.iter().find(|card| card.id == old_id).unwrap();
    assert_eq!(player.resolve_card(old, &cfg).unwrap().cost, 16.);
    assert_eq!(
        player.resolve_card(&player.deck[0], &cfg).unwrap().cost,
        16.
    );
}

#[test]
fn snail_fatal_self_damage_does_not_cancel_committed_shot() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 30.), (2, 150.)] {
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
    player.data.deck[0].kind = "cost_reducing_snail".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 16.;
    let card_id = player.data.deck[0].id;
    let hp = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    let mut snail_id = None;
    for _ in 0..10 {
        battle.advance(vec![], 1. / 60.);
        snail_id = battle.active.iter().find_map(|(&id, s)| {
            s.effect_context()
                .is_some_and(|ctx| ctx.effect_id == "cost_reducing_snail")
                .then_some(id)
        });
        if snail_id.is_some() {
            break;
        }
    }
    let snail = snail_id.expect("summon exists");
    battle
        .active
        .get_mut(&snail)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 40.;
    for _ in 0..720 {
        battle.advance(vec![], 1. / 60.);
    }
    assert!(
        !battle.active.contains_key(&snail),
        "self-damage killed the summon"
    );
    assert_eq!(
        hp - battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        114.,
        "the committed shot must survive the source"
    );
}

#[test]
fn snail_waits_ready_without_targets_and_spends_health_only_when_firing() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 30.), (2, 150.)] {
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
        .modifiers
        .register(
            StateId(9999),
            0,
            crate::attributes::Modifier::Invisible,
            false,
        );
    let player = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "cost_reducing_snail".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 16.;
    let card_id = player.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..720 {
        battle.advance(vec![], 1. / 60.);
    }
    let snail = battle
        .active
        .iter()
        .find_map(|(&id, s)| {
            s.effect_context()
                .is_some_and(|ctx| ctx.effect_id == "cost_reducing_snail")
                .then_some(id)
        })
        .unwrap();
    assert_eq!(battle.active[&snail].unit().unwrap().dynamic.health, 443.);
    let hp = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(9999));
    for _ in 0..120 {
        battle.advance(vec![], 1. / 60.);
    }
    assert_eq!(battle.active[&snail].unit().unwrap().dynamic.health, 399.);
    assert_eq!(
        hp - battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        114.
    );
}

#[test]
fn snail_summon_uses_authoritative_range_and_radius() {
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
    player.unit.dynamic.position = Point { x: 20., y: 80. };
    player.data.deck[0].kind = "cost_reducing_snail".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 16.;
    let card_id = player.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 190., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..6 {
        battle.advance(vec![], 1. / 60.);
    }
    let unit = battle
        .active
        .values()
        .find(|s| {
            s.effect_context()
                .is_some_and(|ctx| ctx.effect_id == "cost_reducing_snail")
        })
        .unwrap()
        .unit()
        .unwrap();
    assert!((unit.dynamic.position.x - 80.).abs() < 1e-9);
    assert_eq!(unit.hit_radius, 8.);
}
