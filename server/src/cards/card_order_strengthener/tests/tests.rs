use super::*;
#[test]
fn selectable_effects_have_registered_shadow_scaling() {
    let cfg = crate::battle::BattleConfig::default();
    for definition in cfg.card_definitions.values().filter(|d| {
        d.quality.is_some()
            && matches!(d.category.as_str(), "spell" | "summon")
            // Flashback inherits the effective definition of its copied spell.
            && d.kind != "spell_copy"
    }) {
        assert!(
            super::super::supports(&definition.effect_id),
            "{}",
            definition.kind
        );
        let keys = shadow_attributes(&definition.effect_id)
            .unwrap_or_else(|| panic!("missing shadow policy for {}", definition.kind));
        let mut values = definition.parameters.clone();
        if let Some(level) = definition.effect_level_values(18) {
            values.extend(level);
        }
        for key in keys {
            assert!(
                values.get(*key).is_some_and(|v| v.is_finite() && *v > 0.),
                "{}: missing or invalid shadow attribute {}",
                definition.kind,
                key
            );
        }
    }
    // Internal effects do not become selectable merely to satisfy this check.
    assert!(shadow_attributes("__internal_unregistered").is_none());
}
#[test]
fn melody_patterns_keep_the_correct_suffix() {
    let mut seq = vec![];
    assert_eq!(advance(&mut seq, 2), None);
    assert_eq!(advance(&mut seq, 3), None);
    assert_eq!(advance(&mut seq, 6), Some(Melody::Ascending(6)));
    assert_eq!(seq, vec![6]);
    assert_eq!(advance(&mut seq, 5), None);
    assert_eq!(advance(&mut seq, 3), Some(Melody::Descending));
    assert_eq!(seq, vec![3]);
    assert_eq!(advance(&mut seq, 5), None);
    assert_eq!(advance(&mut seq, 2), None);
    assert_eq!(seq, vec![5, 2]);
    seq = vec![5, 6];
    assert_eq!(advance(&mut seq, 2), Some(Melody::Mana));
    assert_eq!(seq, vec![2]);
    seq = vec![2, 2];
    assert_eq!(advance(&mut seq, 3), None);
    assert_eq!(seq, vec![2, 3]);
}
#[test]
fn older_battle_configuration_uses_default_working_parameters() {
    let mut json: serde_json::Value =
        serde_json::from_str(include_str!("../../../../config/battle.json")).unwrap();
    json["echoes"]
        .as_object_mut()
        .unwrap()
        .remove("card_order_strengthener");
    let cfg =
        crate::battle::BattleConfig::parse_source(&serde_json::to_vec(&json).unwrap()).unwrap();
    assert_eq!(cfg.card_order_strengthener.note_speed, 80.);
    assert_eq!(cfg.card_order_strengthener.shadow_scale, 0.76);
    assert_eq!(cfg.card_order_strengthener.mana_amount, 2.);
}
