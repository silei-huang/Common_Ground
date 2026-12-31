use super::*;
#[test]
fn retired_test_companion_is_not_a_card_definition() {
    let config = BattleConfig::default();
    assert!(definition("test_companion", &config).is_none());
    assert!(!config
        .test_companions
        .iter()
        .any(|kind| kind == "test_companion"));
}
fn cfg() -> BattleConfig {
    BattleConfig::default()
}
#[test]
fn spell_copier_counts_and_enhances_only_the_highest_current_cost_instance() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    p.echo = Some("expensive_spell_caster".into());
    for (i, card) in p.deck.iter_mut().take(4).enumerate() {
        card.kind = "test_instant".into();
        card.cost = [2., 3., 5., 8.][i];
    }
    p.deck[3].parameters.insert("hand_discount".into(), 2.);
    p.accepted_spell_for_echo(&c);
    p.accepted_spell_for_echo(&c);
    assert_eq!(p.echo_cast_count, 2);
    assert!(!p
        .deck
        .iter()
        .any(|card| card.flags.get("expensive_spell_caster") == Some(&true)));
    p.accepted_spell_for_echo(&c);
    assert_eq!(p.echo_cast_count, 0);
    assert_eq!(p.resolve_card(&p.deck[3], &c).unwrap().cost, 3.);
    assert!((1..=2).contains(&p.deck[3].echo_bonus().unwrap()));
    assert!(p.snapshot(&c).hand[3].expensive_spell_caster_bonus);
    assert!(!p.snapshot(&c).hand[2].expensive_spell_caster_bonus);
}
#[test]
fn spell_copier_discount_stacks_and_caps_each_application() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    p.echo = Some("expensive_spell_caster".into());
    for card in p.deck.iter_mut().take(4) {
        card.kind = "test_instant".into();
        card.cost = 0.;
    }
    p.deck[0].cost = 11.;
    for _ in 0..3 {
        p.accepted_spell_for_echo(&c);
    }
    assert_eq!(p.resolve_card(&p.deck[0], &c).unwrap().cost, 7.);
    for _ in 0..3 {
        p.accepted_spell_for_echo(&c);
    }
    assert_eq!(p.resolve_card(&p.deck[0], &c).unwrap().cost, 4.);
    assert!(p.deck[0].echo_bonus().unwrap() >= 2);
}
#[test]
fn spell_copier_ties_and_extra_levels_use_server_rng() {
    let mut c = cfg();
    let mut selected = std::collections::BTreeSet::new();
    let mut bonuses = std::collections::BTreeSet::new();
    for seed in 0..64 {
        c.battle_seed = Some(seed);
        let mut p = PlayerData::new(&c, 1);
        p.echo = Some("expensive_spell_caster".into());
        for card in p.deck.iter_mut().take(4) {
            card.kind = "test_instant".into();
            card.cost = 5.;
        }
        for _ in 0..3 {
            p.accepted_spell_for_echo(&c);
        }
        let index = p
            .deck
            .iter()
            .take(4)
            .position(|card| card.flags.get("expensive_spell_caster") == Some(&true))
            .unwrap();
        selected.insert(index);
        bonuses.insert(p.deck[index].echo_bonus().unwrap());
        assert_eq!(p.resolve_card(&p.deck[index], &c).unwrap().cost, 3.);
    }
    assert_eq!(selected.len(), 4);
    assert_eq!(bonuses, std::collections::BTreeSet::from([1, 2]));
}
#[test]
fn spell_copier_at_one_cost_increases_level_without_false_discount_indicator() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    p.echo = Some("expensive_spell_caster".into());
    for card in p.deck.iter_mut().take(4) {
        card.kind = "test_instant".into();
        card.cost = 1.;
    }
    for _ in 0..3 {
        p.accepted_spell_for_echo(&c);
    }
    assert!(p.deck.iter().take(4).any(|c| c.echo_bonus().unwrap() > 0));
    assert!(p
        .snapshot(&c)
        .hand
        .iter()
        .all(|c| c.cost == 1. && !c.expensive_spell_caster_bonus));
}
#[test]
fn spell_copier_cost_formula_applies_to_fractional_costs() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    p.echo = Some("expensive_spell_caster".into());
    for card in p.deck.iter_mut().take(4) {
        card.kind = "test_instant".into();
        card.cost = 0.5;
    }
    for _ in 0..3 {
        p.accepted_spell_for_echo(&c);
    }
    let selected = p
        .deck
        .iter()
        .take(4)
        .find(|card| card.echo_bonus().unwrap() > 0)
        .unwrap();
    assert_eq!(p.resolve_card(selected, &c).unwrap().cost, 1.0);
    assert!(!selected
        .flags
        .get("expensive_spell_caster")
        .copied()
        .unwrap_or(false));
}
#[test]
fn spell_copier_compares_and_enhances_the_current_flashback_effect() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    p.echo = Some("expensive_spell_caster".into());
    p.last_spell = Some(SpellRecord {
        kind: "disarming".into(),
        level: 17,
        base_cost: 3.,
        echo_bonus: 0,
    });
    for card in p.deck.iter_mut().take(4) {
        card.kind = "test_instant".into();
        card.cost = 3.;
        card.level = 18;
    }
    p.deck[1].kind = "spell_copy".into();
    let flash_id = p.deck[1].id;
    assert_eq!(p.resolve_card(&p.deck[1], &c).unwrap().cost, 4.);
    for _ in 0..3 {
        p.accepted_spell_for_echo(&c);
    }
    let flash = &p.deck[1];
    let resolved = p.resolve_card(flash, &c).unwrap();
    assert_eq!(flash.id, flash_id);
    assert_eq!(resolved.definition.kind, "disarming");
    assert_eq!(resolved.cost, 2.);
    assert_eq!(
        resolved.level,
        crate::cards::formulas::copied_level(17, 18, flash.echo_bonus().unwrap(), 0).unwrap()
    );
    let display = p.snapshot(&c).hand[1].clone();
    assert_eq!(display.effect_kind.as_deref(), Some("disarming"));
    assert_eq!(display.effect_level, Some(resolved.level));
    assert!(display.expensive_spell_caster_bonus);
    assert!(p
        .deck
        .iter()
        .take(4)
        .enumerate()
        .all(|(i, card)| i == 1 || card.echo_bonus() == Some(0)));
}
#[test]
fn flashback_preview_tracks_history_without_revealing_full_deck() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    p.deck[4].kind = "spell_copy".into();
    p.deck[4].level = 18;
    p.deck[4].cost = 0.;
    let before = p.snapshot(&c).preview.unwrap();
    assert!(!before.available);
    assert_eq!(before.effect_kind, None);
    p.last_spell = Some(SpellRecord {
        kind: "disarming".into(),
        level: 18,
        base_cost: 3.,
        echo_bonus: 0,
    });
    let after = p.snapshot(&c).preview.unwrap();
    assert_eq!(after.effect_kind.as_deref(), Some("disarming"));
    assert_eq!(after.effect_level, Some(18));
    assert_eq!(after.cost, 4.);
    assert_eq!(after.preview_type, "strip");
}
#[test]
fn flashback_resolution_uses_base_cost_and_distinct_echo_bonuses() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    let card = CardInstance {
        id: 101,
        kind: "spell_copy".into(),
        level: 18,
        cost: 0.,
        flags: BTreeMap::new(),
        parameters: BTreeMap::from([("echo_bonus".into(), 1.)]),
    };
    assert!(p.resolve_card(&card, &c).is_none());
    p.last_spell = Some(SpellRecord {
        kind: "disarming".into(),
        level: 17,
        base_cost: 3.,
        echo_bonus: 2,
    });
    let resolved = p.resolve_card(&card, &c).unwrap();
    assert_eq!(resolved.level, 20);
    assert_eq!(resolved.cost, 4.);
    let modified = p
        .resolve_card_with_modifier(&card, &c, |ctx, value| {
            assert_eq!(ctx.played_kind, "spell_copy");
            assert_eq!(ctx.effect_kind, "disarming");
            value / 2.
        })
        .unwrap();
    assert_eq!(modified.cost, 2.);
}
#[test]
fn effect_levels_preserve_tables_and_extrapolate_each_column_safely() {
    let config = BattleConfig::default();
    for kind in [
        "resource_painter",
        "spell_copier",
        "random_lightning",
        "flying_broomstick",
        "exploding_sand",
        "speed_increasing_spell",
        "area_heal",
        "explosive_firework",
        "hiding_fog",
        "healing_drip",
        "small_shield",
        "bouncing_dart",
        "bouncing_aoe",
        "big_shield",
    ] {
        let definition = &config.card_definitions[kind];
        for (&level, expected) in &definition.levels {
            assert_eq!(
                definition.effect_level_values(level).as_ref(),
                Some(expected),
                "{kind} level {level}"
            );
        }
        let (&last, values) = definition.levels.last_key_value().unwrap();
        let next = definition.effect_level_values(last + 2).unwrap();
        assert!(
            !definition.supports_level(last + 2),
            "loadout must stay exact: {kind}"
        );
        for (key, &value) in values {
            let expected = if key == "uses" {
                value
            } else {
                (value * 1.07_f64.powi(2)).round()
            };
            assert_eq!(next[key], expected, "{kind}.{key}");
        }
        assert!(!definition.supports_effect_level(u32::MAX));
    }
    let mut definition = config.card_definitions["bouncing_dart"].clone();
    let replacement = BTreeMap::from([("damage".to_string(), 999.)]);
    definition.levels.insert(21, replacement.clone());
    assert_eq!(definition.effect_level_values(21), Some(replacement));
    assert_eq!(definition.effect_level_values(22).unwrap()["damage"], 1069.);
    definition.levels.remove(&19);
    assert!(!definition.supports_effect_level(19));
    definition
        .levels
        .get_mut(&21)
        .unwrap()
        .insert("unknown".into(), 1.);
    assert!(!definition.supports_effect_level(22));
}
#[test]
fn configured_definition_uses_explicit_level_values_without_growth() {
    let mut c = cfg();
    let card_definition:CardDefinition=serde_json::from_str(r#"{"kind":"virtual_new","effect_id":"virtual","display_name":"test","category":"spell","base_cost":2.0,"target_mode":"point","preview_type":"circle","windup":0.0,"stop_move":false,"continue_move":true,"allow_new_move":true,"allow_special":false,"levels":{"1":{"amount":3.0},"18":{"amount":8.0}}}"#).unwrap();
    assert!(card_definition.valid("virtual_new"));
    c.card_definitions
        .insert("virtual_new".into(), card_definition);
    let d = definition("virtual_new", &c).unwrap();
    assert_eq!(d.level_values(1).unwrap()["amount"], 3.0);
    assert_eq!(d.level_values(18).unwrap()["amount"], 8.0);
    assert!(!d.supports_level(2));
}
#[test]
fn snapshot_reports_authoritative_progress_and_first_companion_baseline() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    let initial = p.snapshot(&c);
    assert_eq!(initial.companion_remaining, c.companion_initial_cooldown);
    assert_eq!(initial.companion_full, c.companion_initial_cooldown);
    p.move_cards = 0;
    p.update_resources(0.5, 0.0, 1.0, &c);
    let s = p.snapshot(&c);
    assert_eq!(s.move_regen_progress, 0.5);
    assert_eq!(s.move_regen_interval, 1.0);
    p.add_moves(1, &c);
    p.update_resources(0.5, 0.0, 1.0, &c);
    assert_eq!(p.snapshot(&c).move_regen_progress, 0.5);
}
#[test]
fn configured_effect_requires_constructible_level_values() {
    let config = cfg();
    for (kind, key) in [
        ("random_lightning", "damage5"),
        ("flying_broomstick", "damage"),
        ("resource_painter", "max_hp"),
        ("spell_copier", "max_hp"),
    ] {
        let mut definition = config.card_definitions[kind].clone();
        assert!(definition.valid(kind));
        let values = definition.levels.get_mut(&18).unwrap();
        values.remove(key);
        assert!(!definition.valid(kind), "{kind} accepted missing {key}");
        values_for_test(&mut definition, key, -1.0);
        assert!(!definition.valid(kind), "{kind} accepted negative {key}");
    }
}
fn values_for_test(definition: &mut CardDefinition, key: &str, value: f64) {
    definition
        .levels
        .get_mut(&18)
        .unwrap()
        .insert(key.into(), value);
}
#[test]
fn mana_threshold_tolerates_roundoff_but_not_real_shortfall() {
    let c = cfg();
    for hz in [20, 30, 60] {
        let mut p = PlayerData::new(&c, 1);
        p.mana = 0.0;
        for i in 0..hz * 24 / 5 {
            p.update_resources(1.0 / hz as f64, i as f64 / hz as f64, 1.0, &c);
        }
        assert!(p.spend_mana(2.0, &c));
        assert!(p.mana >= 0.0);
        assert!(!p.spend_mana(0.001, &c));
        p.mana = 2.0 - 1e-9;
        assert!(!p.spend_mana(2.0, &c));
    }
}
#[test]
fn mana_limits_and_acceleration() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    assert_eq!(p.mana, 5.);
    assert!(!p.spend_mana(6., &c));
    assert_eq!(p.mana, 5.);
    p.add_mana(100., &c);
    assert_eq!(p.mana, 10.);
    assert!(p.spend_mana(10., &c));
    p.update_resources(2.4, 0., 1., &c);
    assert!((p.mana - 1.).abs() < 1e-9);
    p.update_resources(2.4, 90., 2., &c);
    assert!((p.mana - 4.).abs() < 1e-9);
}
#[test]
fn mana_acceleration_crosses_solo_and_duo_thresholds() {
    let mut c = cfg();
    assert_eq!(c.late_1v1_seconds, 90.);
    assert_eq!(c.late_2v2_seconds, 120.);
    assert_eq!(c.late_mana_multiplier, 1.5);
    for threshold in [c.late_1v1_seconds, c.late_2v2_seconds] {
        c.late_1v1_seconds = threshold;
        let mut p = PlayerData::new(&c, 1);
        p.mana = 0.;
        let dt = 1. / 60.;
        p.update_resources(dt, threshold - dt, 1., &c);
        assert!((p.mana - dt / c.mana_regen_interval).abs() < 1e-9);
        p.mana = 0.;
        p.update_resources(dt, threshold - dt / 2., 1., &c);
        assert!((p.mana - dt * 1.25 / c.mana_regen_interval).abs() < 1e-9);
        p.mana = 0.;
        p.update_resources(dt, threshold, 1., &c);
        assert!((p.mana - dt * 1.5 / c.mana_regen_interval).abs() < 1e-9);
    }
}
#[test]
fn natural_intervals_pause_and_resume() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    p.move_cards = 0;
    for expected in [1., 2., 4., 6., 8., 8.] {
        p.update_resources(expected / 2., 0., 1., &c);
        let saved = p.natural_progress;
        p.add_moves(1, &c);
        p.update_resources(100., 0., 1., &c);
        assert_eq!(p.natural_progress, saved);
        assert!(p.spend_move(&c));
        p.update_resources(expected / 2., 0., 1., &c);
        assert_eq!(p.move_cards, 1);
        p.spend_move(&c);
    }
    assert_eq!(p.natural_count, 6);
}
#[test]
fn deck_rotation_and_instance_mutations() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    p.deck.sort_by_key(|v| v.id);
    let before = p.deck.clone();
    p.deck[1].flags.insert("marked".into(), true);
    assert!(p.rotate(1));
    assert_eq!(p.deck[1].id, before[4].id);
    assert_eq!(p.deck.last().unwrap().id, before[1].id);
    assert!(p.deck.last().unwrap().flags["marked"]);
    p.deck.swap(0, 1);
    let card = p.deck.remove(0);
    p.deck.insert(0, card);
    p.deck.truncate(3);
    let short = p.deck.clone();
    assert!(p.rotate(0));
    assert_eq!(p.deck, short);
}
#[test]
fn five_cost_animal_strengthener_charge_caps_stored_mana_and_refills_a_separate_batch() {
    for seed in 0..100 {
        let config = crate::battle::FiveCostAnimalStrengthenerEchoConfig::default();
        let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
        let mut five_cost_animal_strengthener = FiveCostAnimalStrengthenerProgress::default();
        five_cost_animal_strengthener.stored_mana = 1.;
        five_cost_animal_strengthener.refill(&mut rng, &config);
        let preview = five_cost_animal_strengthener.preview;
        five_cost_animal_strengthener.stored_mana += 1.;
        five_cost_animal_strengthener.refill(&mut rng, &config);
        assert_eq!(
            five_cost_animal_strengthener.preview, preview,
            "preview stays stable until piece selection"
        );
        five_cost_animal_strengthener.stored_mana += 100.;
        five_cost_animal_strengthener.refill(&mut rng, &config);
        assert_eq!(five_cost_animal_strengthener.lit.len(), 3);
        assert_eq!(five_cost_animal_strengthener.stored_mana, 20.);
        assert!(five_cost_animal_strengthener.lit.iter().any(|p| *p != five_cost_animal_strengthener.lit[0]));
        let old = five_cost_animal_strengthener.lit.clone();
        let old_preview = five_cost_animal_strengthener.preview.unwrap();
        let batch = five_cost_animal_strengthener.consume_batch(&mut rng, &config);
        assert_eq!(batch, old);
        assert_eq!(five_cost_animal_strengthener.lit.len(), 3);
        assert_eq!(
            five_cost_animal_strengthener.lit[0], old_preview,
            "the previously shown preview is the next piece"
        );
        assert_eq!(five_cost_animal_strengthener.stored_mana, 5.);
        assert!(five_cost_animal_strengthener.lit.iter().any(|p| *p != five_cost_animal_strengthener.lit[0]));
    }
}
#[test]
fn five_cost_animal_strengthener_distribution_preserves_unique_and_duplicate_pieces() {
    use FiveCostAnimalStrengthenerPiece::{Bishop, Castle, Knight};
    assert_eq!(
        five_cost_animal_strengthener_distribute(&[Bishop, Bishop, Castle], 2),
        vec![vec![Bishop, Castle], vec![Bishop]]
    );
    assert_eq!(
        five_cost_animal_strengthener_distribute(&[Bishop, Bishop, Castle], 1),
        vec![vec![Bishop, Bishop, Castle]]
    );
    assert_eq!(
        five_cost_animal_strengthener_distribute(&[Knight, Bishop, Castle], 3),
        vec![vec![Knight, Bishop, Castle], vec![], vec![]]
    );
    assert!(five_cost_animal_strengthener_distribute(&[Knight], 0).is_empty());
}
#[test]
fn resource_converter_counts_only_successful_spends_and_preserves_remainders() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    p.echo = Some("resource_converter".into());
    p.mana = 2.;
    for expected in 1..=4 {
        assert!(p.spend_move(&c));
        assert_eq!(p.resource_converter_move_count, expected % 4);
    }
    assert!(p.resource_converter_pending_snitch);
    assert_eq!(p.mana, 2.);
    assert!(p.spend_move_with_apparition(&c, true));
    assert!(p.resource_converter_pending_snitch);
    assert_eq!(p.resource_converter_move_count, 1);
    assert_eq!(p.mana, 2.);
    assert!(p.spend_move(&c));
    assert_eq!(p.mana, 3.);
    assert!(!p.resource_converter_pending_snitch);
    assert_eq!(p.resource_converter_move_count, 2);
    assert!(p.spend_move(&c));
    assert_eq!(p.resource_converter_move_count, 3);
    assert!(p.spend_move(&c));
    assert_eq!(p.resource_converter_move_count, 0);
    assert!(p.resource_converter_pending_snitch);
    assert!(p.spend_move(&c));
    assert_eq!(p.resource_converter_move_count, 1);
    assert_eq!(p.mana, 4.);
    p.move_cards = 0;
    assert!(!p.spend_move(&c));
    assert_eq!(p.resource_converter_move_count, 1);
    p.mana = 10.;
    assert!(p.spend_mana(5., &c));
    assert!(!p.spend_mana(6., &c));
    assert_eq!(p.resource_converter_mana_spent, 5.);
    assert!(p.spend_mana(4., &c));
    assert_eq!(p.move_cards, 1);
    assert_eq!(p.resource_converter_mana_spent, 1.);
    p.move_cards = c.move_cards_max;
    p.mana = 10.;
    assert!(p.spend_mana(7., &c));
    assert_eq!(p.move_cards, c.move_cards_max);
    assert_eq!(p.resource_converter_mana_spent, 0.);
    p.move_cards = 0;
    p.mana = 10.;
    for _ in 0..80 {
        assert!(p.spend_mana(0.1, &c));
    }
    assert_eq!(p.move_cards, 1);
    assert!(p.resource_converter_mana_spent < 1e-10);
}
#[test]
fn companion_cooldown_can_change() {
    let mut c = cfg();
    c.test_companions = vec![
        "resource_painter".into(),
        "spell_copier".into(),
        "test_fixture_companion".into(),
    ];
    let mut p = PlayerData::new(&c, 1);
    let id = p.companions[0].id;
    assert!(!p.use_companion(id, &c));
    p.update_resources(c.companion_initial_cooldown, 0., 1., &c);
    assert!(p.use_companion(id, &c));
    assert_eq!(p.companions.len(), 2);
    let second = p.companions[0].id;
    assert!(!p.use_companion(second, &c));
    p.set_companion_cooldown(10., 9.);
    p.update_resources(1., 0., 1., &c);
    assert!(p.use_companion(second, &c));
    let third = p.companions[0].id;
    assert_ne!(third, second);
    assert!(!p.use_companion(third, &c));
    p.update_resources(c.companion_next_cooldown, 0., 1., &c);
    assert!(p.use_companion(third, &c));
    assert!(p.companions.is_empty());
}
#[test]
fn resource_recovery_is_consistent_at_supported_frequencies() {
    let c = cfg();
    for hz in [20, 30, 60] {
        let mut p = PlayerData::new(&c, 1);
        p.mana = 0.;
        p.move_cards = 0;
        for i in 0..hz {
            p.update_resources(1.0 / hz as f64, i as f64 / hz as f64, 1.0, &c);
        }
        assert!((p.mana - 1.0 / 2.4).abs() < 1e-9);
        assert_eq!(p.move_cards, 1);
    }
}
#[test]
fn move_limits() {
    let c = cfg();
    let mut p = PlayerData::new(&c, 1);
    p.add_moves(1000, &c);
    assert_eq!(p.move_cards, 99);
    p.move_cards = 0;
    assert!(!p.spend_move(&c));
}

#[test]
fn placement_metadata_uses_effective_config_and_flashback_identity() {
    let mut c = cfg();
    let troll = c.card_definitions.get_mut("troll").unwrap();
    troll.max_cast_distance = Some(47.);
    troll.parameters.insert("radius".into(), 12.);
    troll
        .levels
        .get_mut(&18)
        .unwrap()
        .insert("radius".into(), 14.);
    let mut p = PlayerData::new(&c, 1);
    p.deck[0].kind = "troll".into();
    p.deck[0].level = 18;
    let view = p.snapshot(&c).hand.remove(0).placement.unwrap();
    assert_eq!(view.effect_id, "troll");
    assert_eq!(view.max_cast_distance, Some(47.));
    assert_eq!(view.parameters["radius"], 14.);
    p.deck[0].kind = "spell_copy".into();
    p.last_spell = Some(SpellRecord {
        kind: "player_clone".into(),
        level: 18,
        base_cost: 3.,
        echo_bonus: 0,
    });
    let view = p.snapshot(&c).hand.remove(0).placement.unwrap();
    assert_eq!(view.effect_id, "player_clone");
    assert_eq!(view.parameters["clamp_target_range"], 1.);
    p.last_spell = Some(SpellRecord {
        kind: "disarming".into(),
        level: 18,
        base_cost: 3.,
        echo_bonus: 0,
    });
    assert!(p.snapshot(&c).hand.remove(0).placement.is_none());
}

#[test]
fn direction_preview_metadata_uses_authoritative_effect_parameters() {
    let mut c = cfg();
    c.card_definitions
        .get_mut("attack_adding_cone")
        .unwrap()
        .parameters
        .insert("half_angle".into(), 0.6);
    c.card_definitions
        .get_mut("attack_adding_cone")
        .unwrap()
        .parameters
        .insert("range".into(), 33.);
    c.card_definitions
        .get_mut("bouncing_marble")
        .unwrap()
        .parameters
        .insert("spread".into(), 0.17);
    let mut p = PlayerData::new(&c, 1);
    p.deck[0].kind = "attack_adding_cone".into();
    p.deck[0].level = 18;
    let geometry = p.snapshot(&c).hand.remove(0).placement.unwrap();
    assert_eq!(geometry.parameters["half_angle"], 0.6);
    assert_eq!(geometry.parameters["range"], 33.);
    p.deck[0].kind = "bouncing_marble".into();
    let geometry = p.snapshot(&c).hand.remove(0).placement.unwrap();
    assert_eq!(geometry.parameters["spread"], 0.17);
}
