use super::*;
struct Clearer(StateId);
impl State for Clearer {
    fn grade(&self) -> Grade {
        Grade(3)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.0,
                operation: Modification::Clear,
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
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 90.)] {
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
    p.data.deck[0].kind = "blowing_wind".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 140., y: 80. },
        }],
        1. / 60.,
    );
    b
}
#[test]
fn blowing_wind_damages_teleport_afterimage_once_without_displacing_it() {
    let mut b = setup();
    let ghost = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        Point { x: 80., y: 80. },
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        3.5,
    )));
    let ally = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        Point { x: 70., y: 80. },
        Team::A,
        StateId(1),
        54.,
        4.,
        350.,
        3.5,
    )));
    let mut defeats = 0;
    for _ in 0..150 {
        b.advance(vec![], 1. / 60.);
        defeats += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(e.event, crate::cards::CardEvent::AuxiliaryTargetDefeated { target, .. } if target == ghost)).count();
        assert!(!b.active.values().any(|state| state
            .as_any()
            .downcast_ref::<crate::movement::ForcedMove>()
            .is_some_and(|motion| motion.target() == ghost)));
    }
    assert_eq!(defeats, 1);
    assert!(!b.active.contains_key(&ghost));
    assert!(
        b.active[&ally].auxiliary_target().is_some(),
        "friendly auxiliary targets must not be damaged"
    );
}
#[test]
fn blowing_wind_continuous_push_one_second_damage_and_leaving_area() {
    let mut b = setup();
    let initial = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    for _ in 0..45 {
        b.advance(vec![], 1. / 60.);
    }
    let x1 = b.active[&StateId(2)].unit().unwrap().dynamic.position.x;
    assert!(b
        .snapshot()
        .area_visuals
        .iter()
        .any(|a| a.visual == "blowing_wind"));
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let x2 = b.active[&StateId(2)].unit().unwrap().dynamic.position.x;
    assert!((x2 - x1 - 20.).abs() < 1., "continuous speed: {x1} -> {x2}");
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        initial - 39.
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position
        .y = 140.;
    let outside = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    let u = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(u.dynamic.position, outside);
    assert_eq!(u.dynamic.health, initial - 39.);
}
#[test]
fn blowing_wind_shield_multiplier_only_applies_to_absorbed_portion() {
    let mut b = setup();
    let u = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    u.modifiers
        .register(StateId(900), 0, Modifier::ControlImmune, false);
    u.modifiers.grant_shield(StateId(901), 50.);
    let before = u.dynamic.health;
    for _ in 0..65 {
        b.advance(vec![], 1. / 60.);
    }
    let u = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(u.modifiers.shield_total(), 0.);
    assert!((u.dynamic.health - (before - (39. - 50. / 3.))).abs() < 1e-8);
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let u = b.active[&StateId(2)].unit().unwrap();
    assert!((u.dynamic.health - (before - (39. - 50. / 3.) - 39.)).abs() < 1e-8);
}
#[test]
fn blowing_wind_dome_takes_triple_damage_and_protects_inside() {
    let mut b = setup();
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit
        .modifiers
        .register(StateId(900), 0, Modifier::ControlImmune, false);
    p.data.mana = 10.;
    p.data.deck[0].kind = "big_shield".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    let hp = p.unit.dynamic.health;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: card,
            target: Point { x: 90., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..38 {
        b.advance(vec![], 1. / 60.);
    }
    let (id, shield_before) = b
        .active
        .iter()
        .find_map(|(&id, s)| s.barrier().map(|(_, _, _, hp)| (id, hp)))
        .unwrap();
    for _ in 0..35 {
        b.advance(vec![], 1. / 60.);
    }
    let shield_after = b.active[&id].barrier().unwrap().3;
    assert_eq!(shield_before - shield_after, 117.);
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, hp);
}
#[test]
fn blowing_wind_ten_ticks_then_expires_without_refreshing_control() {
    let mut b = setup();
    let u = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    u.modifiers
        .register(StateId(900), 0, Modifier::ControlImmune, false);
    let initial = u.dynamic.health;
    let mut hits = BTreeSet::new();
    for _ in 0..630 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                target: StateId(2),
                before,
                after,
                ..
            } = e.event
            {
                if before - after == 39. {
                    hits.insert(e.tick);
                }
            }
        }
    }
    assert_eq!(hits.len(), 10);
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        initial - 390.
    );
    assert!(!b
        .snapshot()
        .area_visuals
        .iter()
        .any(|a| a.visual == "blowing_wind"));
}
#[test]
fn blowing_wind_control_ends_when_its_region_is_removed() {
    let mut b = setup();
    for _ in 0..45 {
        b.advance(vec![], 1. / 60.);
    }
    let id = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.effect_context()
                .is_some_and(|c| c.effect_id == "blowing_wind")
        })
        .unwrap()
        .0;
    let after = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    b.enqueue(Box::new(Clearer(id)));
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.position,
        after
    );
    assert!(!b.active.values().any(|s| s
        .as_any()
        .downcast_ref::<crate::movement::ForcedMove>()
        .is_some_and(|m| m.target() == StateId(2))));
}
#[test]
fn blowing_wind_air_units_are_affected_but_friendly_units_are_not() {
    for friendly in [false, true] {
        let mut b = setup();
        let u = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
        u.height = Height::Air;
        if friendly {
            u.team = Team::A;
        }
        let hp = u.dynamic.health;
        for _ in 0..75 {
            b.advance(vec![], 1. / 60.);
        }
        let u = b.active[&StateId(2)].unit().unwrap();
        assert_eq!(u.dynamic.health, if friendly { hp } else { hp - 39. });
        assert_eq!(u.height, Height::Air);
        if friendly {
            assert!((u.dynamic.position.x - 90.).abs() < 1e-9);
        } else {
            assert!(u.dynamic.position.x > 90.);
        }
    }
}
#[test]
fn blowing_wind_overlapping_areas_damage_independently() {
    let mut b = setup();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "blowing_wind".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    let u = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    u.modifiers
        .register(StateId(900), 0, Modifier::ControlImmune, false);
    let before = u.dynamic.health;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 140., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..75 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        before - 78.
    );
    assert_eq!(
        b.snapshot()
            .area_visuals
            .iter()
            .filter(|a| a.visual == "blowing_wind")
            .count(),
        2
    );
}
#[test]
fn blowing_wind_resumes_after_competing_control_without_per_tick_restarts() {
    let mut b = setup();
    for _ in 0..45 {
        b.advance(vec![], 1. / 60.);
    }
    let origin = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    b.enqueue(Box::new(
        crate::movement::ForcedMove::new(StateId(2), origin, origin + Point { x: 0., y: 5. }, 0.5)
            .unwrap()
            .with_source(9, "test"),
    ));
    for _ in 0..38 {
        b.advance(vec![], 1. / 60.);
    }
    let after = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    assert!((after.y - origin.y - 5.).abs() < 1e-6);
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let end = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    assert!(
        end.x - after.x > 17.,
        "wind should resume: {after:?} -> {end:?}"
    );
}
#[test]
fn blowing_wind_resumes_after_temporary_control_immunity() {
    let mut b = setup();
    for _ in 0..30 {
        b.advance(vec![], 1. / 60.);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(900), 0, Modifier::ControlImmune, false);
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    for _ in 0..30 {
        b.advance(vec![], 1. / 60.);
    }
    let during = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    assert_eq!(during, before);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(900));
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let after = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    assert!(
        after.x - during.x > 17.,
        "wind should resume after immunity: {during:?} -> {after:?}"
    );
}
#[test]
fn blowing_wind_expired_control_cannot_block_new_force() {
    let mut b = setup();
    for _ in 0..45 {
        b.advance(vec![], 1. / 60.);
    }
    let id = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.effect_context()
                .is_some_and(|c| c.effect_id == "blowing_wind")
        })
        .unwrap()
        .0;
    b.active.remove(&id);
    let origin = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    b.enqueue(Box::new(
        crate::movement::ForcedMove::new(StateId(2), origin, origin + Point { x: 0., y: 20. }, 1.)
            .unwrap()
            .with_source(9, "test"),
    ));
    for _ in 0..70 {
        b.advance(vec![], 1. / 60.);
    }
    let end = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    assert!(
        (end.y - origin.y - 20.).abs() < 1e-7,
        "{origin:?} -> {end:?}"
    );
}
#[test]
fn blowing_wind_auto_flashback_and_spell_copier_use_actual_caster() {
    for flash in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        cfg.mana_max = 10.;
        cfg.mana_regen_interval = 1e12;
        cfg.test_companions = vec!["spell_copier".into()];
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 40.), (2, 100.)] {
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
        p.data.deck[0].kind = if flash { "spell_copy" } else { "blowing_wind" }.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        p.data.last_spell = Some(player::SpellRecord {
            kind: "blowing_wind".into(),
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
            vec![Input::AutoCard {
                player: 1,
                card_id: card,
            }],
            1. / 60.,
        );
        let mut copied = false;
        let mut damage = false;
        for _ in 0..360 {
            b.advance(vec![], 1. / 60.);
            copied|=b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.effect_id=="blowing_wind" && c.source==spell_copier && c.values["damage"]==39.));
            damage|=b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::DamageResolved{source:Some(s),target:StateId(2),before,after,..} if *s==spell_copier && before-after==39.));
        }
        assert!(
            copied && damage,
            "flash={flash} copied={copied} damage={damage}"
        );
    }
}
#[test]
fn blowing_wind_level_values_are_exact_then_extrapolated() {
    let cfg = BattleConfig::default();
    let def = &cfg.card_definitions["blowing_wind"];
    for (level, damage) in [
        (6, 18.),
        (7, 19.),
        (8, 20.),
        (9, 21.),
        (17, 36.),
        (18, 39.),
        (21, 48.),
        (22, 51.),
    ] {
        assert_eq!(def.effect_level_values(level).unwrap()["damage"], damage);
    }
}
