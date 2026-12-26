use super::*;
#[test]
fn summon_low_levels_follow_the_supplied_working_tables() {
    let cfg = crate::battle::BattleConfig::default();
    for (name, first, hp, damage) in [
        (
            "troll",
            3,
            vec![367., 393., 421., 450., 482., 516.],
            vec![80., 86., 92., 98., 105., 112.],
        ),
        (
            "centaur_archer",
            1,
            vec![108., 116., 124., 133., 142., 152., 163., 174.],
            vec![22., 24., 26., 28., 30., 32., 34., 36.],
        ),
        (
            "six_spiders",
            1,
            vec![28., 30., 32., 34., 36., 39., 42., 45.],
            vec![14., 15., 16., 17., 18., 19., 20., 21.],
        ),
        (
            "one_book",
            3,
            vec![187., 200., 214., 229., 245., 262.],
            vec![8., 9., 10., 11., 12., 13.],
        ),
        (
            "three_books",
            6,
            vec![229., 245., 262.],
            vec![11., 12., 13.],
        ),
    ] {
        for (index, (&health, &attack)) in hp.iter().zip(&damage).enumerate() {
            let level = first + index as u32;
            assert_eq!(
                cfg.card_definitions[name].levels[&level]["max_hp"], health,
                "{name} level {level}"
            );
            assert_eq!(
                cfg.card_definitions[name].levels[&level]["damage"], attack,
                "{name} level {level}"
            );
        }
    }
}
#[test]
fn centaur_definition_and_confirmed_level_table() {
    let config = crate::battle::BattleConfig::default();
    let def = &config.card_definitions["centaur_archer"];
    assert_eq!(def.quality.as_deref(), Some("common"));
    assert_eq!(def.category, "summon");
    assert_eq!(def.base_cost, 3.);
    assert_eq!(def.minimum_level, 1);
    assert_eq!(def.max_cast_distance, Some(60.));
    assert_eq!(
        crate::auto_target::definition_strategy(def),
        Some(crate::auto_target::Strategy::Backward)
    );
    let hp = [
        186., 199., 213., 228., 244., 261., 279., 299., 320., 342., 366., 392., 419.,
    ];
    let damage = [
        38., 41., 44., 47., 50., 53., 57., 61., 65., 70., 75., 80., 86.,
    ];
    for (i, level) in (9..=21).enumerate() {
        assert_eq!(def.levels[&level]["max_hp"], hp[i]);
        assert_eq!(def.levels[&level]["damage"], damage[i]);
    }
}
#[test]
fn configured_effects_are_registered_and_constructible() {
    let config = crate::battle::BattleConfig::default();
    for (kind, definition) in &config.card_definitions {
        let level = 18;
        if !definition.supports_level(level) {
            continue;
        }
        let mut values = definition.parameters.clone();
        if let Some(level_values) = definition.level_values(level) {
            values.extend(level_values.clone());
        }
        assert!(supports(&definition.effect_id), "{kind}: unknown effect");
        assert!(
            valid_effect_values(&definition.effect_id, &values),
            "{kind}: invalid values"
        );
        // The real player-card acceptance path supplies this trusted snapshot.
        values.insert("__player_mana_before".into(), 5.);
        values.insert("__player_moves_before".into(), 30.);
        // Hostile channels require the enemy locked by the casting path;
        // friendly channels use the separately configured allied target.
        let target_unit = if values.get("hostile_channel") == Some(&1.)
            || values.get("hostile_companion") == Some(&1.)
        {
            Some(StateId(2))
        } else {
            definition.friendly_target_range.map(|_| StateId(1))
        };
        let context = CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: kind.clone(),
            played_kind: kind.clone(),
            instance_id: Some(1),
            target_unit,
            effect_id: definition.effect_id.clone(),
            values,
            level,
            source: StateId(1),
            owner: 1,
            team: Team::A,
            target: Point { x: 20., y: 20. },
            origin: Some(Point { x: 10., y: 10. }),
            facing: 0.,
            invocation: Invocation::PlayerCard,
            cost: definition.base_cost,
        }
        .separate_runtime();
        assert!(
            execute(context).is_some(),
            "{kind}: registered effect cannot be constructed"
        );
    }
}
#[test]
fn same_effect_preserves_level_specific_parameters() {
    for (level, amount) in [(1, 3.0), (18, 8.0)] {
        let mut values = std::collections::BTreeMap::new();
        values.insert("amount".into(), amount);
        let effect = execute(
            CastContext {
                runtime: crate::cards::CastRuntime::default(),
                kind: "configured_test".into(),
                played_kind: String::new(),
                instance_id: None,
                target_unit: None,
                effect_id: "virtual".into(),
                values,
                level,
                source: StateId(4),
                owner: 1,
                team: Team::A,
                target: Point { x: 0., y: 0. },
                origin: None,
                facing: 0.,
                invocation: Invocation::Effect,
                cost: 0.,
            }
            .separate_runtime(),
        )
        .unwrap();
        let effect = effect
            .as_any()
            .downcast_ref::<super::virtual_effect::VirtualEffect>()
            .unwrap();
        assert_eq!(effect.0.values["amount"], amount);
        assert_eq!(effect.0.level, level);
    }
}
#[test]
fn dispatcher_preserves_distinct_sources_levels_and_invocations() {
    for (level, source, invocation) in [
        (3, StateId(4), Invocation::PlayerCard),
        (18, StateId(9), Invocation::Effect),
        (5, StateId(12), Invocation::PlayerCompanion),
    ] {
        let kind = if invocation == Invocation::PlayerCompanion {
            "test_fixture_companion"
        } else {
            "test_stop"
        };
        let context = CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: kind.into(),
            played_kind: String::new(),
            instance_id: None,
            target_unit: None,
            effect_id: "virtual".into(),
            values: Default::default(),
            level,
            source,
            owner: 2,
            team: Team::B,
            target: Point { x: 20., y: 30. },
            origin: None,
            facing: 1.,
            invocation: invocation.clone(),
            cost: 2.,
        }
        .separate_runtime();
        let effect = execute(context).unwrap();
        let value = effect
            .as_any()
            .downcast_ref::<super::virtual_effect::VirtualEffect>()
            .unwrap();
        assert_eq!(value.0.level, level);
        assert_eq!(value.0.source, source);
        assert_eq!(value.0.invocation, invocation);
    }
    let context = CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "unknown".into(),
        played_kind: String::new(),
        instance_id: None,
        target_unit: None,
        effect_id: "unknown".into(),
        values: Default::default(),
        level: 1,
        source: StateId(1),
        owner: 1,
        team: Team::A,
        target: Point { x: 0., y: 0. },
        origin: None,
        facing: 0.,
        invocation: Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    assert!(execute(context).is_none());
}
