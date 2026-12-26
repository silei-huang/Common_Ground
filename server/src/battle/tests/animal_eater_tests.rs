use super::*;
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.test_companions = vec!["animal_eater".into()];
    cfg.test_card_levels.insert("animal_eater".into(), 18);
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 20.), (2, 120.)] {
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
    p.data.companion_elapsed = p.data.companion_duration;
    b
}
fn cast(b: &mut Battle, target: Point) {
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    let card_id = p.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id,
            target,
        }],
        1. / 60.,
    );
}
fn animal_eater(b: &Battle) -> Option<StateId> {
    b.active.iter().find_map(|(&id, s)| {
        s.unit()
            .filter(|_| {
                s.effect_context()
                    .is_some_and(|c| c.kind == "animal_eater" && c.owner == 1)
            })
            .map(|_| id)
    })
}
#[test]
fn animal_eater_can_select_and_defeat_independent_dome() {
    let mut b = setup();
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.mana = 10.;
    p.data.deck[0].kind = "big_shield".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 0.;
    let card_id = p.data.deck[0].id;
    let position = Point { x: 150., y: 80. };
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id,
            target: position,
        }],
        1. / 60.,
    );
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    let dome = *b
        .active
        .iter()
        .find(|(_, state)| state.barrier().is_some())
        .expect("enemy dome")
        .0;
    cast(&mut b, position);
    for _ in 0..240 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        animal_eater(&b).is_some(),
        "companion card must be accepted against the dome"
    );
    assert!(
        b.active.get(&dome).is_none_or(|s| s.barrier().is_none()),
        "the independent barrier must be defeated"
    );
}
#[test]
fn animal_eater_does_not_instantly_defeat_player_clone_clone() {
    let mut b = setup();
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.mana = 10.;
    p.data.deck[0].kind = "player_clone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 0.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id,
            target: Point { x: 90., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..8 {
        b.advance(vec![], 1. / 60.);
    }
    let (clone, position, before) = b
        .active
        .iter()
        .find_map(|(&id, s)| {
            let u = s.unit()?;
            (u.kind == UnitKind::Clone && u.team == Team::B).then_some((
                id,
                u.dynamic.position,
                u.dynamic.health,
            ))
        })
        .expect("enemy player-clone clone");
    cast(&mut b, position);
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
    }
    let u = b
        .active
        .get(&clone)
        .and_then(|s| s.unit())
        .expect("player-clone clone must not be instantly defeated");
    assert!(
        u.dynamic.health < before && u.dynamic.health > 0.,
        "clone receives damage but survives the non-execution path"
    );
}
#[test]
fn animal_eater_rejects_no_target_without_consuming_companion() {
    let mut b = setup();
    cast(&mut b, Point { x: 20., y: 130. });
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(animal_eater(&b).is_none());
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .companions
            .len(),
        1
    );
}
#[test]
fn animal_eater_wizard_uses_entry_geometry_and_three_timed_hits() {
    let mut b = setup();
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    // The click may be off-center; entry geometry uses the locked unit, not the click.
    cast(&mut b, Point { x: 130., y: 80. });
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let id = animal_eater(&b).expect("animal_eater created");
    let unit = b.active[&id].unit().unwrap();
    assert_eq!(unit.kind, UnitKind::Companion);
    assert_eq!(unit.dynamic.position, Point { x: 40., y: 80. });
    assert_eq!(unit.base.max_health, 693.);
    let mut hits = BTreeSet::new();
    for _ in 0..250 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if matches!(&e.event, crate::cards::CardEvent::DamageResolved { emitter, target: StateId(2), before, after, .. } if *emitter != id && before-after == 32.)
            {
                hits.insert(e.tick);
            }
        }
    }
    let hits: Vec<_> = hits.into_iter().collect();
    assert_eq!(
        hits.len(),
        3,
        "skill has three separate 32 damage events: {hits:?}"
    );
    assert!((hits[1] - hits[0]).abs_diff(48) <= 1 && (hits[2] - hits[1]).abs_diff(48) <= 1);
    assert!(b.active[&StateId(2)].unit().unwrap().dynamic.health <= before - 96.);
}
#[test]
fn animal_eater_control_interrupts_entry_without_suppressing_later_ai() {
    let mut b = setup();
    cast(&mut b, Point { x: 120., y: 80. });
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let id = animal_eater(&b).expect("animal_eater created");
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(777), 0, Modifier::BlockCast, true);
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(777), 1, Modifier::BlockAttack, true);
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        b.config.player_max_health
    );
    assert!(!b.active.values().any(|s| s.action_lock_owner() == Some(id)));
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(777));
    for _ in 0..240 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health < b.config.player_max_health,
        "ordinary attacks resume"
    );
}
#[test]
fn animal_eater_nonwizard_takes_damage_then_is_defeated_through_common_lifecycle() {
    let mut b = setup();
    b.config
        .card_definitions
        .get_mut("troll")
        .unwrap()
        .parameters
        .insert("spawn_windup".into(), 60.);
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "troll".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 0.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id,
            target: Point { x: 90., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let victim = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.effect_context()
                .is_some_and(|c| c.kind == "troll" && c.owner == 2)
                && s.unit().is_some()
        })
        .unwrap()
        .0;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 150. };
    let before = b.active[&victim].unit().unwrap().dynamic.health;
    cast(&mut b, Point { x: 90., y: 80. });
    let mut damage_tick = None;
    let mut death_tick = None;
    let mut vanish = false;
    for tick in 0_u32..180 {
        b.advance(vec![], 1. / 60.);
        vanish |= b
            .snapshot()
            .visual_effects
            .iter()
            .any(|v| v.kind == "animal_eater_vanish");
        if damage_tick.is_none()
            && b.active
                .get(&victim)
                .and_then(|s| s.unit())
                .is_some_and(|u| u.dynamic.health == before - 126.)
        {
            damage_tick = Some(tick);
        }
        if death_tick.is_none() && !b.active.contains_key(&victim) {
            death_tick = Some(tick);
        }
    }
    let delta = death_tick.unwrap() - damage_tick.unwrap();
    assert!(
        (5..=8).contains(&delta),
        "defeat follows ordinary damage by about 0.1 s: {delta} ticks"
    );
    assert!(
        vanish,
        "confirmed defeat publishes an independent visual event"
    );
}
#[test]
fn animal_eater_duo_uses_independent_values_and_auto_selects_enemy() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    let loadout = PlayerLoadout {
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
        companions: vec![LoadoutCard {
            kind: "animal_eater".into(),
            level: 18,
        }],
        echo: None,
    };
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, point) in [
        (1, Point { x: 20., y: 80. }),
        (2, Point { x: 120., y: 80. }),
        (3, Point { x: 20., y: 150. }),
        (4, Point { x: 180., y: 150. }),
    ] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = point;
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let card_id = p.data.companions[0].id;
    b.advance_inputs(vec![Input::AutoCompanion { player: 1, card_id }], 1. / 60.);
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let id = animal_eater(&b).expect("auto animal_eater");
    let unit = b.active[&id].unit().unwrap();
    assert_eq!(unit.base.max_health, 762.);
    assert_eq!(unit.base.attack_damage, 69.);
    let mut hit = false;
    for _ in 0..130 {
        b.advance(vec![], 1. / 60.);
        hit |= b.events.iter().any(|e| matches!(&e.event, crate::cards::CardEvent::DamageResolved { source: Some(source), target: StateId(2), before, after, .. } if *source == id && before-after == 35.));
    }
    assert!(hit, "duo first wizard hit uses round(69/2)=35");
}
