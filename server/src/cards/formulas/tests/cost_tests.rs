use super::*;
#[test]
fn copy_cost_uses_base_then_modifier_and_preserves_identities() {
    let ctx = CopyCostContext {
        played_kind: "spell_copy",
        effect_kind: "disarming",
        original_base_cost: 3.0,
    };
    assert_eq!(
        copied_cost(&ctx, 1.0, |c, v| {
            assert_eq!(c.played_kind, "spell_copy");
            assert_eq!(c.effect_kind, "disarming");
            v
        }),
        Some(4.0)
    );
    assert_eq!(copied_cost(&ctx, 1.0, |_, v| v / 2.0), Some(2.0));
    assert_eq!(copied_cost(&ctx, 1.0, |_, _| f64::NAN), None);
}
