use super::*;

#[test]
fn gobstones_shadow_uses_shared_effect_and_scaled_damage_without_a_second_play() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 60.), (2, 105.)] {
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
    player.data.deck[0].kind = "bouncing_marble".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 3.;
    let card_id = player.data.deck[0].id;
    let before = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 0., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = battle
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "bouncing_marble" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    let accepted_tick = battle
        .events
        .iter()
        .find_map(|e| {
            matches!(e.event, crate::cards::CardEvent::PlayerCardAccepted(_, _)).then_some(e.tick)
        })
        .unwrap();
    battle.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    let mut hits = Vec::new();
    for _ in 0..60 {
        battle.advance(vec![], 1. / 60.);
        for e in &battle.events {
            if e.tick + 1 != battle.tick {
                continue;
            }
            match &e.event {
                crate::cards::CardEvent::DamageResolved {
                    target: StateId(2),
                    before,
                    after,
                    ..
                } => hits.push(before - after),
                crate::cards::CardEvent::PlayerCardAccepted(_, _) if e.tick != accepted_tick => {
                    panic!("shadow execution must not emit another player-card acceptance")
                }
                _ => {}
            }
        }
        if hits.len() >= 3 {
            break;
        }
    }
    assert_eq!(hits, vec![55., 55., 55.]);
    assert_eq!(
        before - battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        3. * 55.
    );
}

#[test]
fn gobstones_cast_spawns_three_independent_stones_and_deals_damage() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 30.), (2, 85.)] {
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
    player.data.deck[0].kind = "bouncing_marble".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 3.;
    let card_id = player.data.deck[0].id;
    let before = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 150., y: 80. },
        }],
        1. / 60.,
    );
    let mut max_stones = 0;
    for _ in 0..60 {
        battle.advance(vec![], 1. / 60.);
        max_stones = max_stones.max(
            battle
                .active
                .values()
                .filter(|s| s.moving_visual().is_some_and(|(_, _, v)| v == "gobstone"))
                .count(),
        );
    }
    assert_eq!(max_stones, 3);
    let after = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
    assert_eq!(before - after, 3. * 72.);
}

#[test]
fn gobstones_third_bounce_arms_instead_of_exploding() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    for (id, x, y) in [(1, 100., 80.), (2, 100., 10.)] {
        battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y };
    }
    let player = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "bouncing_marble".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 3.;
    let card_id = player.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 180., y: 80. },
        }],
        1. / 60.,
    );
    let mut armed = false;
    let mut saw_explosion = false;
    for _ in 0..600 {
        battle.advance(vec![], 1. / 60.);
        armed |= battle.active.values().any(|s| {
            s.moving_visual()
                .is_some_and(|(_, _, v)| v == "gobstone_unstable")
        });
        saw_explosion |= battle
            .snapshot()
            .visual_effects
            .iter()
            .any(|v| v.kind == "sand_impact");
        if saw_explosion {
            break;
        }
    }
    assert!(
        armed,
        "the third bounce must first create an unstable projectile"
    );
    assert!(saw_explosion, "a later collision must explode");
}

#[test]
fn gobstones_auto_without_enemy_does_not_spend_or_rotate() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    battle.active.remove(&StateId(2));
    let player = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "bouncing_marble".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 3.;
    let card_id = player.data.deck[0].id;
    let mana = player.data.mana;
    battle.advance_inputs(vec![Input::AutoCard { player: 1, card_id }], 0.);
    let player = battle.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(player.data.mana, mana);
    assert_eq!(player.data.deck[0].id, card_id);
}
