use super::*;
fn timing() -> AttackTiming {
    AttackTiming {
        fixed_windup: 0.,
        windup: 0.5,
        fixed_recovery: 0.2,
        variable_recovery: 0.5,
    }
}
#[test]
fn fixed_and_variable_stages_keep_progress_when_rate_changes() {
    let target = Some(StateId(5));
    let (p, shot) =
        advance_timing_configured(AttackPhase::Ready, target, false, 1., 0.25, timing());
    assert!(shot.is_none());
    let (p, shot) = advance_timing_configured(p, target, false, 2., 0.125, timing());
    assert_eq!(shot, target);
    assert!(
        matches!(p, AttackPhase::FixedCooldown { remaining, .. } if (remaining-0.2).abs()<1e-9)
    );
    let (p, shot) = advance_timing_configured(p, target, false, 0.5, 0.1, timing());
    assert!(shot.is_none());
    assert!(
        matches!(p, AttackPhase::FixedCooldown { remaining, .. } if (remaining-0.1).abs()<1e-9)
    );
    let (p, _) = advance_timing_configured(p, target, false, 2., 0.2, timing());
    assert!(matches!(p, AttackPhase::Cooldown { remaining } if (remaining-0.3).abs()<1e-9));
    let (p, _) = advance_timing_configured(p, target, false, 1., 0.3, timing());
    assert!(matches!(p, AttackPhase::Windup { remaining, .. } if (remaining-0.5).abs()<1e-9));
}
#[test]
fn zero_rate_stops_variable_time_but_not_fixed_time() {
    let config = timing();
    let target = Some(StateId(9));
    let (p, shot) = advance_timing_configured(AttackPhase::Ready, target, false, 1., 0.5, config);
    assert_eq!(shot, target);
    let (p, shot) = advance_timing_configured(p, target, false, 0., 0.2, config);
    assert!(shot.is_none());
    assert!(matches!(p, AttackPhase::Cooldown { remaining } if (remaining-0.5).abs()<1e-9));
    let (p, _) = advance_timing_configured(p, target, false, 0., 4., config);
    assert!(matches!(p, AttackPhase::Cooldown { remaining } if (remaining-0.5).abs()<1e-9));
    let (p, _) = advance_timing_configured(p, target, false, 2., 0.25, config);
    assert!(matches!(p, AttackPhase::Windup { remaining, .. } if (remaining-0.5).abs()<1e-9));
}
#[test]
fn zero_invalid_and_interrupted_phases_do_not_repeat_commits() {
    let target = Some(StateId(1));
    let zero = AttackTiming {
        fixed_windup: 0.,
        windup: 0.,
        fixed_recovery: 0.,
        variable_recovery: 0.,
    };
    let (p, shot) = advance_timing_configured(AttackPhase::Ready, target, false, 1., 1., zero);
    assert_eq!(shot, target);
    assert!(matches!(p, AttackPhase::Ready));
    let (p, shot) =
        advance_timing_configured(AttackPhase::Ready, target, false, f64::NAN, 1., zero);
    assert!(shot.is_none());
    assert!(matches!(p, AttackPhase::Ready));
    let (p, _) = advance_timing_configured(AttackPhase::Ready, target, false, 1., 0.1, timing());
    let (p, shot) = advance_timing_configured(p, target, true, 1., 1., timing());
    assert!(shot.is_none());
    assert!(matches!(p, AttackPhase::Ready));
    let (p, shot) = advance_timing_configured(
        AttackPhase::Ready,
        target,
        false,
        1.,
        1.,
        AttackTiming {
            windup: f64::NAN,
            ..zero
        },
    );
    assert!(shot.is_none());
    assert!(matches!(p, AttackPhase::Ready));
}
#[test]
fn fixed_windup_and_local_quantization_are_independent_of_battle_tick() {
    assert!(AttackTiming::cycle(0.2, 0.3, 0.1).valid());
    assert!(!AttackTiming::cycle(0.2, 0.3, 0.10001).valid());
    let config = AttackTiming {
        fixed_windup: 0.2,
        windup: 0.5,
        fixed_recovery: 0.3,
        variable_recovery: 0.5,
    };
    let target = Some(StateId(4));
    let (p, _) = advance_timing_configured(AttackPhase::Ready, target, false, 1., 0.1, config);
    let (p, shot) = advance_timing_configured(p, target, false, 2., 0.35, config);
    assert_eq!(shot, target);
    assert!(
        matches!(p, AttackPhase::FixedCooldown { remaining, .. } if (remaining-0.3).abs()<1e-9)
    );
    for (rate, expected) in [
        (1., 2.9),
        (1.4, 2.1),
        (1.5, 1.9),
        (1.8, 1.6),
        (1.9, 1.5),
        (2.2, 1.3),
        (2.7, 1.1),
    ] {
        let actual = 0.1 + floor_local_quantum(2.8 / rate, 0.1).unwrap();
        assert!((actual - expected).abs() < 1e-9, "{rate} {actual}");
    }
    assert_eq!(floor_local_quantum(f64::NAN, 0.1), None);
    assert_eq!(floor_local_quantum(1., 0.), None);
    assert!((floor_local_quantum(0.3, 0.1).unwrap() - 0.3).abs() < 1e-12);
}
#[test]
fn long_running_fixed_variable_cycles_preserve_subtick_remainder() {
    let config = AttackTiming {
        fixed_windup: 0.1,
        windup: 0.3,
        fixed_recovery: 0.1,
        variable_recovery: 0.7,
    };
    for rate in [1.0, 1.4, 1.9, 2.7] {
        let dt = 1.0 / 60.0;
        let mut phase = AttackPhase::Ready;
        let mut commits = Vec::new();
        for tick in 1..=12_000 {
            let (next, shot) =
                advance_timing_configured(phase, Some(StateId(1)), false, rate, dt, config);
            phase = next;
            if shot.is_some() {
                commits.push(tick as f64 * dt);
            }
            if commits.len() == 100 {
                break;
            }
        }
        assert_eq!(commits.len(), 100);
        let expected = 99.0 * (0.2 + 1.0 / rate);
        assert!(
            (commits[99] - commits[0] - expected).abs() <= dt + 1e-8,
            "rate={rate}"
        );
    }
    assert_eq!(effective_attack_rate(f64::MAX, 2.), MAX_ENGINE_RATE);
    assert_eq!(effective_attack_rate(1., f64::NAN), 0.);
    assert_eq!(effective_attack_rate(1., 0.), 0.);
}
#[test]
fn existing_companion_configuration_accepts_optional_fixed_component() {
    let cfg = BattleConfig::default();
    assert_eq!(cfg.player_attack_fixed, 0.4);
    let mut p = cfg.card_definitions["spell_copier"].parameters.clone();
    assert_eq!(p["attack_fixed"], 0.1);
    assert!(crate::cards::valid_parameters("spell_copier", &p));
    p.remove("attack_fixed");
    assert!(crate::cards::valid_parameters("spell_copier", &p));
    p.insert("attack_fixed".into(), 2.0);
    assert!(!crate::cards::valid_parameters("spell_copier", &p));
}
#[test]
fn effect_policy_can_carry_unit_position_or_direct_target_through_commit() {
    for target in [
        AttackTarget::Tracking(StateId(4)),
        AttackTarget::FixedPosition(crate::geometry::Point { x: 40., y: 20. }),
        AttackTarget::Direct(StateId(7)),
    ] {
        let (phase, first) =
            advance_timing_configured(AttackPhase::Ready, Some(target), false, 1., 0.25, timing());
        assert!(first.is_none());
        let (_, committed) =
            advance_timing_configured(phase, Some(target), false, 1., 0.25, timing());
        assert_eq!(committed, Some(target));
    }
}
