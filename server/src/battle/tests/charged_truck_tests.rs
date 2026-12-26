use super::*;
fn setup(hz: f64) -> (Battle, StateId) {
    let mut cfg = BattleConfig::default();
    cfg.battle_seed = Some(9);
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    cfg.card_definitions
        .get_mut("troll")
        .unwrap()
        .parameters
        .insert("spawn_windup".into(), 60.);
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(2))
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
            player: 2,
            card_id: card,
            target: Point { x: 130., y: 80. },
        }],
        1. / hz,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / hz);
    }
    let troll = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|c| c.kind == "troll" && c.owner == 2)
        })
        .unwrap()
        .0;
    b.active
        .get_mut(&troll)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 64. };
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 25., y: 80. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
    (b, troll)
}
fn cast(b: &mut Battle, hz: f64) {
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "charged_truck".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 110., y: 80. },
        }],
        1. / hz,
    );
}
#[test]
fn storm_car_wizard_initial_only_nonwizard_periodic_damage_and_push() {
    for hz in [20., 30., 60.] {
        let (mut b, troll) = setup(hz);
        let whp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
        let thp = b.active[&troll].unit().unwrap().dynamic.health;
        cast(&mut b, hz);
        let mut wizard_hits = BTreeSet::new();
        let mut troll_hits = BTreeSet::new();
        let mut visual = false;
        let mut dot_visual = false;
        for _ in 0..(hz * 3.7) as usize {
            b.advance(vec![], 1. / hz);
            visual |= b
                .snapshot()
                .projectiles
                .iter()
                .any(|p| p.visual == "charged_truck");
            dot_visual |= b
                .snapshot()
                .area_visuals
                .iter()
                .any(|a| a.visual == "storm_dot");
            for event in &b.events {
                match event.event {
                    crate::cards::CardEvent::DamageResolved {
                        target: StateId(2),
                        before,
                        after,
                        ..
                    } if before - after == 472. => {
                        wizard_hits.insert(event.tick);
                    }
                    crate::cards::CardEvent::DamageResolved {
                        target,
                        before,
                        after,
                        ..
                    } if target == troll && before - after == 22. => {
                        troll_hits.insert(event.tick);
                    }
                    _ => {}
                }
            }
        }
        assert!(visual, "{hz}");
        assert!(dot_visual, "{hz}");
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            whp - 472.,
            "wizard {hz}"
        );
        assert!(b.active[&StateId(2)].unit().unwrap().dynamic.position.x >= 80.);
        assert!(b.active[&StateId(2)].unit().unwrap().dynamic.position.y > 80.);
        assert_eq!(wizard_hits.len(), 1, "{hz}");
        assert!(troll_hits.len() >= 2, "{hz}, {troll_hits:?}");
        assert_eq!(
            b.active[&troll].unit().unwrap().dynamic.health,
            thp - 22. * troll_hits.len() as f64,
            "{hz}"
        );
    }
}
#[test]
fn storm_car_multiple_sources_have_independent_dots_and_survive_caster_death() {
    let hz = 60.;
    let (mut b, troll) = setup(hz);
    b.active
        .get_mut(&troll)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(9999), 0, Modifier::ControlImmune, false);
    cast(&mut b, hz);
    for _ in 0..80 {
        b.advance(vec![], 1. / hz);
    }
    b.active
        .get_mut(&troll)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 64. };
    cast(&mut b, hz);
    let mut damage_emitters = BTreeSet::new();
    let mut death_tick = None;
    let mut after_death = false;
    for step in 0..180 {
        if step == 80 {
            death_tick = Some(b.tick);
            b.active
                .get_mut(&StateId(1))
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .health = 0.;
        }
        b.advance(vec![], 1. / hz);
        for e in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                emitter,
                target,
                before,
                after,
                ..
            } = e.event
            {
                if target == troll && before - after == 22. {
                    damage_emitters.insert(emitter);
                    if death_tick.is_some_and(|tick| e.tick > tick) {
                        after_death = true;
                    }
                }
            }
        }
    }
    assert!(
        damage_emitters.len() >= 2,
        "each cast must own its own periodic damage"
    );
    assert!(b.result.is_some(), "caster death should settle normally");
    assert!(
        after_death,
        "the existing DoT must keep settling after death"
    );
    assert_eq!(
        b.active[&troll].unit().unwrap().dynamic.position,
        Point { x: 80., y: 64. },
        "control immunity prevents displacement"
    );
    assert!(b.active.contains_key(&troll));
}
#[test]
fn storm_car_invisible_target_does_not_leak_dot_position() {
    let (mut b, troll) = setup(60.);
    cast(&mut b, 60.);
    for _ in 0..80 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b
        .snapshot()
        .area_visuals
        .iter()
        .any(|a| a.visual == "storm_dot"));
    let target = b.active.get_mut(&troll).unwrap().unit_mut().unwrap();
    target
        .modifiers
        .register(StateId(9998), 0, Modifier::Invisible, false);
    let hp = target.dynamic.health;
    assert!(!b
        .snapshot()
        .area_visuals
        .iter()
        .any(|a| a.visual == "storm_dot"));
    for _ in 0..65 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active[&troll].unit().unwrap().dynamic.health < hp);
    assert!(!b
        .snapshot()
        .area_visuals
        .iter()
        .any(|a| a.visual == "storm_dot"));
}
#[test]
fn storm_car_red_echo_applies_to_initial_and_each_periodic_damage() {
    let (mut b, troll) = setup(60.);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("three_colored".into());
    p.data.red_synergy = true;
    p.data.red_pending = true;
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let before_troll = b.active[&troll].unit().unwrap().dynamic.health;
    cast(&mut b, 60.);
    let mut ticks = BTreeSet::new();
    for _ in 0..210 {
        b.advance(vec![], 1. / 60.);
        for event in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                target,
                before,
                after,
                ..
            } = event.event
            {
                if target == troll && before - after == 28. {
                    ticks.insert(event.tick);
                }
            }
        }
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        before - 590.
    );
    assert!(ticks.len() >= 2);
    assert_eq!(
        b.active[&troll].unit().unwrap().dynamic.health,
        before_troll - 28. * ticks.len() as f64
    );
}
#[test]
fn storm_car_auto_flashback_and_spell_copier_use_actual_caster() {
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
        p.data.deck[0].kind = if flash { "spell_copy" } else { "charged_truck" }.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        p.data.last_spell = Some(player::SpellRecord {
            kind: "charged_truck".into(),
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
            copied|=b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.effect_id=="charged_truck" && c.source==spell_copier && c.values["initial_damage"]==472.));
            damage|=b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::DamageResolved{source:Some(s),target:StateId(2),before,after,..} if *s==spell_copier && before-after==472.));
        }
        assert!(
            copied && damage,
            "flash={flash} copied={copied} damage={damage}"
        );
    }
}
#[test]
fn storm_car_exact_tables_and_independent_extrapolation() {
    let cfg = BattleConfig::default();
    let d = &cfg.card_definitions["charged_truck"];
    for (level, initial, dot) in [
        (9, 256., 13.),
        (10, 274., 14.),
        (18, 472., 22.),
        (21, 578., 28.),
        (22, 618., 30.),
    ] {
        let v = d.effect_level_values(level).unwrap();
        assert_eq!((v["initial_damage"], v["dot_damage"]), (initial, dot));
    }
}
