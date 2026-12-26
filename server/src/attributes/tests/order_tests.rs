use super::*;
#[test]
fn consumable_damage_bonus_can_leave_reverse_control_active() {
    let mut modifiers = Modifiers::default();
    modifiers.register(StateId(1), 0, Modifier::ReverseTargets, true);
    modifiers.register(
        StateId(1),
        1,
        Modifier::BreakableVulnerability {
            group: "cast_reverser",
            cap: 116.,
            bonus_multiplier: 2.,
            bonus_scale: 1.,
            remove_source_on_hit: false,
        },
        true,
    );
    assert!(modifiers.effective().reverse_targets);
    assert_eq!(
        modifiers.consume_breakable_vulnerability(),
        Some((116., 2., 1.))
    );
    assert!(modifiers.effective().reverse_targets);
    assert_eq!(modifiers.consume_breakable_vulnerability(), None);
    modifiers.remove_source(StateId(1));
    assert!(!modifiers.effective().reverse_targets);
}
#[test]
fn distinct_healing_reductions_add_and_same_type_does_not_stack() {
    let mut m = Modifiers::default();
    m.register(StateId(1), 0, Modifier::LightningHealingTaken(0.8), false);
    m.register(
        StateId(2),
        0,
        Modifier::GroupedHealingTaken {
            group: "moving_cloud",
            multiplier: 0.7,
        },
        false,
    );
    m.register(
        StateId(3),
        0,
        Modifier::GroupedHealingTaken {
            group: "moving_cloud",
            multiplier: 0.7,
        },
        false,
    );
    assert!((m.effective().healing_taken_multiplier - 0.5).abs() < 1e-12);
    m.register(StateId(4), 0, Modifier::HealingTaken(0.1), false);
    assert_eq!(m.effective().healing_taken_multiplier, 0.);
}
#[test]
fn attack_rate_adds_distinct_sources_and_keeps_movement_independent() {
    let mut m = Modifiers::default();
    assert_eq!(m.effective().attack_speed_multiplier, 1.0);
    m.register(StateId(1), 0, Modifier::AttackSpeed(1.4), false);
    assert!((m.effective().attack_speed_multiplier - 1.4).abs() < 1e-12);
    m.register(StateId(2), 0, Modifier::AttackSpeed(1.5), false);
    assert!((m.effective().attack_speed_multiplier - 1.9).abs() < 1e-12);
    m.register(StateId(3), 0, Modifier::AttackSpeed(1.8), false);
    assert!((m.effective().attack_speed_multiplier - 2.7).abs() < 1e-12);
    m.register(StateId(3), 0, Modifier::AttackSpeed(1.8), false);
    assert!((m.effective().attack_speed_multiplier - 2.7).abs() < 1e-12);
    m.remove_source(StateId(1));
    m.remove_source(StateId(2));
    m.register(StateId(3), 0, Modifier::AttackSpeed(2.2), false);
    m.register(StateId(4), 0, Modifier::MoveSpeed(0.5), false);
    assert!((m.effective().attack_speed_multiplier - 2.2).abs() < 1e-12);
    assert_eq!(m.effective().move_speed_multiplier, 0.5);
    m.remove_source(StateId(3));
    assert_eq!(m.effective().attack_speed_multiplier, 1.0);
    m.register(StateId(5), 0, Modifier::AttackSpeed(0.0), false);
    m.register(StateId(6), 0, Modifier::AttackSpeed(0.0), false);
    assert_eq!(m.effective().attack_speed_multiplier, 0.0);
    m.register(StateId(7), 0, Modifier::AttackSpeed(f64::NAN), false);
    assert!(m.effective().attack_speed_multiplier.is_finite());
}
#[test]
fn multiplicative_attributes_ignore_source_id_order() {
    fn values(reverse: bool) -> EffectiveAttributes {
        let mut m = Modifiers::default();
        let factors = if reverse {
            [0.3, 0.2, 0.1]
        } else {
            [0.1, 0.2, 0.3]
        };
        for (i, v) in factors.into_iter().enumerate() {
            for (id, modifier) in [
                (0, Modifier::MoveSpeed(v)),
                (1, Modifier::AttackSpeed(v)),
                (2, Modifier::CostRegen(v)),
                (3, Modifier::HealingTaken(v)),
            ] {
                m.register(StateId(i as u64 + 1), id, modifier, false);
            }
        }
        m.effective()
    }
    assert_eq!(values(false), values(true));
}

#[test]
fn grouped_move_speed_keeps_sources_and_uses_strongest_per_group() {
    let mut m = Modifiers::default();
    let group = |group, multiplier| Modifier::GroupedMoveSpeed {
        group: (group, 0),
        multiplier,
    };
    m.register(StateId(1), 0, group("circling_birds", 1.5), false);
    m.register(StateId(2), 0, group("circling_birds", 1.5), false);
    m.register(StateId(3), 0, group("potion", 1.3), false);
    m.register(StateId(4), 0, group("slowing_poison", 0.4), false);
    assert!((35.0 * m.effective().move_speed_multiplier - 27.3).abs() < 1e-10);
    m.remove_source(StateId(1));
    assert!((m.effective().move_speed_multiplier - 0.78).abs() < 1e-10);
    m.register(StateId(2), 0, group("circling_birds", 1.65), false);
    assert!((m.effective().move_speed_multiplier - 1.65 * 1.3 * 0.4).abs() < 1e-10);
    m.remove_source(StateId(2));
    assert!((m.effective().move_speed_multiplier - 0.52).abs() < 1e-10);
    m.register(StateId(5), 0, group("slowing_poison", 0.2), false);
    assert!((m.effective().move_speed_multiplier - 0.26).abs() < 1e-10);
    m.remove_source(StateId(5));
    assert!((m.effective().move_speed_multiplier - 0.52).abs() < 1e-10);
}

#[test]
fn grouped_move_speed_rejects_invalid_or_mixed_group_and_cleanses_slow() {
    let mut m = Modifiers::default();
    let group = |group, multiplier| Modifier::GroupedMoveSpeed {
        group: (group, 0),
        multiplier,
    };
    m.register(StateId(1), 0, group("a", 1.5), false);
    m.register(StateId(2), 0, group("a", 0.5), false);
    m.register(StateId(3), 0, group("", 2.0), false);
    m.register(StateId(4), 0, group("b", f64::NAN), false);
    m.register(StateId(5), 0, group("b", -1.0), false);
    assert_eq!(m.effective().move_speed_multiplier, 1.5);
    m.register(StateId(6), 0, group("slow", 0.0), false);
    assert_eq!(m.effective().move_speed_multiplier, 0.0);
    m.cleanse_mobility();
    assert_eq!(m.effective().move_speed_multiplier, 1.5);
}

#[test]
fn grouped_speed_matches_measured_examples_and_neutral_does_not_erase_slow() {
    let mut m = Modifiers::default();
    for (i, (group, multiplier)) in [("potion", 1.3), ("circling_birds", 1.5), ("scorpion", 1.65)]
        .into_iter()
        .enumerate()
    {
        m.register(
            StateId(i as u64),
            0,
            Modifier::GroupedMoveSpeed {
                group: (group, 0),
                multiplier,
            },
            false,
        );
    }
    assert!(
        (effective_move_speed(35., m.effective().move_speed_multiplier) - 112.6125).abs() < 1e-10
    );
    let mut slow = Modifiers::default();
    for (i, value) in [0.4, 1.0].into_iter().enumerate() {
        slow.register(
            StateId(i as u64),
            0,
            Modifier::GroupedMoveSpeed {
                group: ("slow", 0),
                multiplier: value,
            },
            false,
        );
    }
    assert_eq!(slow.effective().move_speed_multiplier, 0.4);
    assert_eq!(effective_move_speed(f64::MAX, 2.), f64::MAX);
}

#[test]
fn effect_selects_shared_or_per_caster_group_scope() {
    let mut m = Modifiers::default();
    for (source, scope) in [(1, 0), (2, 0), (3, 7), (4, 8)] {
        m.register(
            StateId(source),
            0,
            Modifier::GroupedMoveSpeed {
                group: ("circling_birds", scope),
                multiplier: 1.5,
            },
            false,
        );
    }
    assert!((m.effective().move_speed_multiplier - 1.5_f64.powi(3)).abs() < 1e-10);
    m.remove_source(StateId(1));
    assert!((m.effective().move_speed_multiplier - 1.5_f64.powi(3)).abs() < 1e-10);
}

#[test]
fn repeated_group_refresh_has_no_cumulative_drift() {
    let mut m = Modifiers::default();
    for _ in 0..1000 {
        m.register(
            StateId(1),
            0,
            Modifier::GroupedMoveSpeed {
                group: ("test", 0),
                multiplier: 1.5,
            },
            false,
        );
        assert_eq!(m.effective().move_speed_multiplier, 1.5);
        m.remove_source(StateId(1));
        assert_eq!(m.effective().move_speed_multiplier, 1.0);
    }
}

#[test]
fn speed_examples_use_distinct_groups_and_full_float_precision() {
    for (factors, expected) in [
        (vec![1.3], 45.5),
        (vec![1.5], 52.5),
        (vec![1.65], 57.75),
        (vec![0.4], 14.),
        (vec![1.3, 1.5], 68.25),
        (vec![1.3, 0.4], 18.2),
        (vec![0.4, 0.5], 7.),
    ] {
        let names = ["a", "b"];
        let mut m = Modifiers::default();
        for (i, multiplier) in factors.into_iter().enumerate() {
            m.register(
                StateId(i as u64),
                0,
                Modifier::GroupedMoveSpeed {
                    group: (names[i], 0),
                    multiplier,
                },
                false,
            );
        }
        assert!(
            (effective_move_speed(35., m.effective().move_speed_multiplier) - expected).abs()
                < 1e-10
        );
    }
}
