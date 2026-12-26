#[test]
fn catalog_matches_frozen_forty_card_metadata_and_targeting() {
    use super::Strategy;
    let config = crate::battle::BattleConfig::default();
    // Frozen from the M7.1 AUTO_TARGET.csv, not derived from battle.json.
    let expected = [
        ("troll", "rare", "summon", Strategy::Forward, Some(5.), 3),
        (
            "centaur_archer",
            "common",
            "summon",
            Strategy::Backward,
            Some(3.),
            1,
        ),
        (
            "six_spiders",
            "common",
            "summon",
            Strategy::Forward,
            Some(3.),
            1,
        ),
        ("one_book", "rare", "summon", Strategy::Forward, Some(3.), 3),
        (
            "three_books",
            "epic",
            "summon",
            Strategy::Forward,
            Some(7.),
            6,
        ),
        (
            "fire_breathing_dragon",
            "legendary",
            "summon",
            Strategy::Backward,
            Some(6.),
            9,
        ),
        (
            "slingshot",
            "common",
            "summon",
            Strategy::Backward,
            Some(5.),
            1,
        ),
        (
            "self_protecting_crab",
            "rare",
            "summon",
            Strategy::Forward,
            Some(5.),
            3,
        ),
        (
            "firework_shooter",
            "epic",
            "summon",
            Strategy::Forward,
            Some(3.),
            6,
        ),
        (
            "self_protecting_statue",
            "legendary",
            "summon",
            Strategy::Forward,
            Some(6.),
            9,
        ),
        (
            "ball_striker",
            "rare",
            "companion",
            Strategy::Forward,
            None,
            3,
        ),
        (
            "twin_fighters",
            "epic",
            "companion",
            Strategy::Forward,
            None,
            6,
        ),
        (
            "three_fighters",
            "legendary",
            "companion",
            Strategy::Forward,
            None,
            9,
        ),
        (
            "splitting_cat",
            "rare",
            "summon",
            Strategy::Forward,
            Some(4.),
            3,
        ),
        (
            "linked_damage",
            "abyss",
            "spell",
            Strategy::NearestEnemy,
            Some(5.),
            9,
        ),
        (
            "strengthen_liquid",
            "common",
            "spell",
            Strategy::NearestFriendlySummonOrSelf,
            Some(2.),
            1,
        ),
        (
            "player_clone",
            "epic",
            "spell",
            Strategy::Forward,
            Some(4.),
            6,
        ),
        (
            "freezing_zone",
            "rare",
            "spell",
            Strategy::NearestEnemy,
            Some(5.),
            3,
        ),
        (
            "forced_puller",
            "epic",
            "spell",
            Strategy::NearestEnemy,
            Some(4.),
            6,
        ),
        (
            "killing_melon",
            "abyss",
            "spell",
            Strategy::LowestEnemyHealthRatio,
            Some(6.),
            9,
        ),
        (
            "bouncing_control",
            "epic",
            "spell",
            Strategy::NearestEnemy,
            Some(2.),
            6,
        ),
        (
            "local_control",
            "rare",
            "spell",
            Strategy::NearestEnemy,
            Some(3.),
            3,
        ),
        (
            "moving_cloud",
            "rare",
            "spell",
            Strategy::LowestEnemyHealthRatio,
            Some(4.),
            3,
        ),
        (
            "slowing_poison",
            "common",
            "spell",
            Strategy::NearestEnemy,
            Some(4.),
            1,
        ),
        (
            "spider_maker",
            "rare",
            "summon",
            Strategy::Backward,
            Some(5.),
            3,
        ),
        (
            "growing_snowball",
            "rare",
            "spell",
            Strategy::LowestEnemyHealthRatio,
            Some(3.),
            3,
        ),
        (
            "biting_flies",
            "common",
            "summon",
            Strategy::Forward,
            Some(3.),
            1,
        ),
        (
            "cast_reverser",
            "rare",
            "spell",
            Strategy::PositionIndependent,
            Some(2.),
            3,
        ),
        (
            "accelerating_bottle",
            "rare",
            "summon",
            Strategy::Backward,
            Some(5.),
            3,
        ),
        (
            "crystal_ball",
            "epic",
            "spell",
            Strategy::PositionIndependent,
            Some(4.),
            6,
        ),
        (
            "charged_truck",
            "legendary",
            "spell",
            Strategy::LowestEnemyHealthRatio,
            Some(5.),
            9,
        ),
        (
            "protective_bird",
            "epic",
            "spell",
            Strategy::PositionIndependent,
            Some(4.),
            6,
        ),
        (
            "group_teleport",
            "rare",
            "spell",
            Strategy::Forward,
            Some(2.),
            3,
        ),
        (
            "blowing_wind",
            "epic",
            "spell",
            Strategy::LowestEnemyHealthRatio,
            Some(4.),
            6,
        ),
        (
            "controlling_box",
            "common",
            "summon",
            Strategy::NearestEnemy,
            Some(3.),
            1,
        ),
        (
            "teleporting_companion",
            "radiant",
            "companion",
            Strategy::Backward,
            None,
            9,
        ),
        (
            "control_immune_carrot",
            "legendary",
            "summon",
            Strategy::PositionIndependent,
            Some(4.),
            9,
        ),
        (
            "damage_increaser",
            "legendary",
            "companion",
            Strategy::Backward,
            None,
            9,
        ),
        (
            "animal_eater",
            "epic",
            "companion",
            Strategy::NearestEnemy,
            None,
            6,
        ),
        (
            "multi_ice",
            "epic",
            "spell",
            Strategy::NearestEnemy,
            Some(6.),
            6,
        ),
    ];
    assert_eq!(expected.len(), 40);
    for (kind, quality, category, strategy, cost, minimum_level) in expected {
        let def = config
            .card_definitions
            .get(kind)
            .unwrap_or_else(|| panic!("missing {kind}"));
        assert_eq!(def.quality.as_deref(), Some(quality), "{kind} quality");
        assert_eq!(def.category, category, "{kind} category");
        assert_eq!(
            super::definition_strategy(def),
            Some(strategy),
            "{kind} strategy"
        );
        assert_eq!(def.minimum_level, minimum_level, "{kind} minimum level");
        if let Some(cost) = cost {
            assert_eq!(def.base_cost, cost, "{kind} cost");
        }
        assert!(super::valid_definition(def), "{kind} registration");
        for level in minimum_level..=18 {
            assert!(def.supports_level(level), "{kind} base level {level}");
        }
        for level in 9..=21 {
            let mut values = def.parameters.clone();
            if !def.levels.is_empty() {
                values.extend(
                    def.levels
                        .get(&level)
                        .unwrap_or_else(|| panic!("{kind} missing level {level}"))
                        .clone(),
                );
            }
            assert!(
                crate::cards::valid_effect_values(&def.effect_id, &values),
                "{kind} effect values at level {level}"
            );
        }
    }
}
#[test]
fn formal_cards_require_registered_effect_and_strategy_but_internal_effects_do_not() {
    let config = crate::battle::BattleConfig::default();
    let formal: Vec<_> = config
        .card_definitions
        .values()
        .filter(|d| d.quality.is_some())
        .collect();
    // The original twenty cards and the M7.1 batch of forty are selectable.
    // M7.1's 60 formal definitions plus the six M7.3 cards currently registered.
    assert_eq!(formal.len(), 71);
    for definition in formal {
        assert!(super::valid_definition(definition), "{}", definition.kind);
    }
    let mut definition = config.card_definitions["disarming"].clone();
    definition.effect_id = "virtual".into();
    assert!(
        !super::valid_definition(&definition),
        "formal card without strategy"
    );
    definition.effect_id = "missing_effect".into();
    assert!(!super::valid_definition(&definition), "unregistered effect");
    definition.effect_id = "virtual".into();
    definition.quality = None;
    assert!(super::valid_definition(&definition), "internal effect");
    assert!(super::valid_definition(
        &config.card_definitions["spell_copy"]
    ));
    let mut first = config.card_definitions["disarming"].clone();
    let mut second = first.clone();
    first.auto_target = Some("nearest_enemy".into());
    second.auto_target = Some("nearest_friendly_summon_or_self".into());
    assert_eq!(
        super::definition_strategy(&first),
        Some(super::Strategy::NearestEnemy)
    );
    assert_eq!(
        super::definition_strategy(&second),
        Some(super::Strategy::NearestFriendlySummonOrSelf)
    );
    second.auto_target = Some("unknown".into());
    assert!(!super::valid_definition(&second));
}
