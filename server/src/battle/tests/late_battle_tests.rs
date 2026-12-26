use super::*;
fn player(b: &mut Battle, id: usize) -> &mut PlayerState {
    b.active
        .values_mut()
        .filter_map(|s| s.as_any_mut().downcast_mut::<PlayerState>())
        .find(|p| p.player_id == id)
        .unwrap()
}
fn ready() -> Battle {
    let mut b = Battle::new(test_config());
    for id in 1..=2 {
        player(&mut b, id)
            .unit
            .modifiers
            .register(StateId(999), 1, Modifier::BlockAttack, false);
    }
    b
}
#[test]
fn forced_damage_schedule_and_curve() {
    let mut b = ready();
    for id in 1..=2 {
        let p = player(&mut b, id);
        p.unit.base.max_health = 5755.;
        p.unit.dynamic.health = 5755.;
    }
    b.elapsed = 179.9;
    b.advance(vec![], 0.1);
    assert_eq!(b.sudden_death_count, 0);
    b.elapsed = 184.9;
    b.advance(vec![], 0.1);
    assert_eq!(player(&mut b, 1).unit.dynamic.health, 5718.);
    assert_eq!(
        b.snapshot()
            .visual_effects
            .iter()
            .filter(|e| e.kind == "damage" && e.amount == 37.)
            .count(),
        2
    );
    assert_eq!(b.sudden_death_count, 1);
    for (n, expected) in [
        (24, 460.),
        (25, 479.),
        (26, 497.),
        (28, 534.),
        (30, 571.),
        (32, 608.),
        (34, 645.),
        (36, 681.),
        (37, 700.),
    ] {
        assert_eq!(
            (5755. * (0.0064 + (n - 1) as f64 * 0.0032_f64)).round(),
            expected
        );
    }
}
#[test]
fn battle_continues_past_360_seconds_and_deals_next_damage() {
    let mut b = ready();
    b.elapsed = 364.9;
    b.sudden_death_count = 36;
    for id in 1..=2 {
        let p = player(&mut b, id);
        p.unit.base.max_health = 5755.;
        p.unit.dynamic.health = 5000.;
    }
    b.advance(vec![], 0.1);
    assert_eq!(b.sudden_death_count, 37);
    assert_eq!(player(&mut b, 1).unit.dynamic.health, 4300.);
    assert_eq!(b.result, None);
}
#[test]
fn simultaneous_death_keeps_result_and_continues_clock() {
    let mut b = ready();
    b.elapsed = 299.9;
    b.sudden_death_count = 23;
    for (id, max, hp) in [(1, 5755., 249.), (2, 4460., 192.)] {
        let p = player(&mut b, id);
        p.unit.base.max_health = max;
        p.unit.dynamic.health = hp;
    }
    b.advance(vec![], 0.1);
    assert_eq!(b.result, Some(BattleResult::Winner { player_id: 1 }));
    let elapsed = b.elapsed;
    let tick = b.tick;
    b.advance(vec![], 1.);
    assert!((b.elapsed - (elapsed + 1.)).abs() < 1e-9);
    assert_eq!(b.tick, tick + 1);
    assert_eq!(b.result, Some(BattleResult::Winner { player_id: 1 }));
}
#[test]
fn explicit_protection_bypasses_ordinary_shield_and_does_not_pause_count() {
    let mut b = ready();
    player(&mut b, 1).data.echo = Some("cheap_spell_caster".into());
    player(&mut b, 2).data.echo = Some("cheap_spell_caster".into());
    b.elapsed = 184.9;
    player(&mut b, 1)
        .unit
        .modifiers
        .register(StateId(901), 1, Modifier::DamageTaken(0.), false);
    player(&mut b, 2)
        .unit
        .modifiers
        .register(StateId(902), 1, Modifier::SuddenDeathImmune, false);
    b.advance(vec![], 0.1);
    assert_eq!(player(&mut b, 1).unit.dynamic.health, 99.);
    assert_eq!(player(&mut b, 2).unit.dynamic.health, 100.);
    player(&mut b, 2).unit.modifiers.remove_source(StateId(902));
    b.elapsed = 189.9;
    b.advance(vec![], 0.1);
    assert_eq!(b.sudden_death_count, 2);
    assert_eq!(player(&mut b, 2).unit.dynamic.health, 99.);
}
#[test]
fn simultaneous_death_placeholder_branches_and_single_winner() {
    for (a, b, forced, expected) in [
        (10., 10., true, BattleResult::Winner { player_id: 1 }),
        (10., 9., true, BattleResult::Winner { player_id: 1 }),
        (9., 10., true, BattleResult::Winner { player_id: 2 }),
        (0., 0., false, BattleResult::Draw),
        (0., 30., false, BattleResult::Winner { player_id: 2 }),
    ] {
        let mut battle = ready();
        player(&mut battle, 1).unit.dynamic.health = a;
        player(&mut battle, 2).unit.dynamic.health = b;
        if forced {
            battle.elapsed = 184.9;
            battle.config.sudden_death_initial_ratio = 1.;
        }
        battle.advance(vec![], 0.1);
        assert_eq!(battle.result, Some(expected));
    }
}
#[test]
fn no_forced_damage_at_stage_start_and_configured_schedule() {
    let mut b = ready();
    b.config.sudden_death_first = 7.;
    b.config.sudden_death_start = 5.;
    b.config.sudden_death_interval = 3.;
    b.elapsed = 4.9;
    b.advance(vec![], 0.1);
    assert_eq!(b.sudden_death_count, 0);
    b.elapsed = 6.9;
    b.advance(vec![], 0.1);
    assert_eq!(b.sudden_death_count, 1);
    b.elapsed = 9.8;
    b.advance(vec![], 0.1);
    assert_eq!(b.sudden_death_count, 1);
    b.advance(vec![], 0.1);
    assert_eq!(b.sudden_death_count, 2);
}
#[test]
fn lethal_protection_precedes_result() {
    let mut b = ready();
    b.elapsed = 184.9;
    player(&mut b, 1).unit.dynamic.health = 0.5;
    player(&mut b, 1)
        .unit
        .modifiers
        .register(StateId(900), 1, Modifier::PreventLethal, false);
    b.advance(vec![], 0.1);
    assert_eq!(player(&mut b, 1).unit.dynamic.health, 1.);
    assert_eq!(b.result, None);
}
