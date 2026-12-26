use super::*;
use crate::projectile::{HitPolicy, Interception, Movement, Projectile};
fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}
fn projectile(pos: Point, team: Team, movement: Movement) -> Projectile {
    Projectile {
        visual: "projectile",
        position: pos,
        team,
        source: None,
        speed: 250.,
        movement,
        hit: HitPolicy::TargetOnly,
        damage: 10.,
        attack_bonus: 0.,
        basic_attack: true,
        primary_attack: false,
        interception: Interception::NormalAttack,
        intercept_radius: 1.,
        unit_radius: 0.,
        remaining: 5.,
        grade: Grade(2),
        arrival_effect: None,
        already_hit: BTreeSet::new(),
    }
}
fn players(b: &Battle) -> (StateId, StateId) {
    let v: Vec<_> = b.active.keys().copied().collect();
    (v[0], v[1])
}
fn pos(b: &Battle, id: StateId) -> Point {
    b.active[&id].position().unwrap()
}
fn hp(b: &Battle, id: StateId) -> f64 {
    b.active[&id].unit().unwrap().dynamic.health
}
#[test]
fn tracking_hits_moving_invisible_target_and_source_can_disappear() {
    let mut b = Battle::new(test_config());
    let (a, target) = players(&b);
    let shot = b.enqueue(Box::new(projectile(
        p(50., 80.),
        Team::A,
        Movement::Tracking(target),
    )));
    b.active
        .get_mut(&target)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = p(120., 90.);
    b.active
        .get_mut(&target)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(a, 1, Modifier::Invisible, false);
    b.active.remove(&a);
    b.advance(vec![], 0.4);
    assert!(!b.active.contains_key(&shot));
    assert_eq!(hp(&b, target), 90.);
}
#[test]
fn pending_does_not_move_until_next_tick_and_target_missing_ends() {
    let mut b = Battle::new(test_config());
    let (a, target) = players(&b);
    let shot = b.enqueue(Box::new(projectile(
        p(50., 80.),
        Team::A,
        Movement::Tracking(target),
    )));
    assert!(!b.active.contains_key(&shot));
    b.active.remove(&target);
    b.advance(vec![], 0.02);
    assert!(!b.active.contains_key(&shot));
    assert!(b.active.contains_key(&a));
}
#[test]
fn direction_hits_along_path_and_destination_stops_exactly() {
    let mut b = Battle::new(test_config());
    let (_, target) = players(&b);
    let mut s = projectile(p(50., 80.), Team::A, Movement::Direction(p(1., 0.)));
    s.hit = HitPolicy::EnemyUnits { piercing: false };
    s.interception = Interception::None;
    let id = b.enqueue(Box::new(s));
    b.advance(vec![], 0.5);
    assert!(!b.active.contains_key(&id));
    assert_eq!(hp(&b, target), 90.);
    let mut dest = projectile(p(0., 0.), Team::A, Movement::Destination(p(3., 0.)));
    dest.hit = HitPolicy::None;
    dest.arrival_effect = Some((target, 7.));
    dest.interception = Interception::None;
    let id = b.enqueue(Box::new(dest));
    b.advance(vec![], 0.1);
    assert!(!b.active.contains_key(&id));
    assert_eq!(hp(&b, target), 83.);
}
#[test]
fn destination_not_early_and_ignores_units_in_path() {
    let mut b = Battle::new(test_config());
    let (_, target) = players(&b);
    let mut shot = projectile(p(50., 80.), Team::A, Movement::Destination(p(170., 80.)));
    shot.hit = HitPolicy::None;
    shot.interception = Interception::None;
    let id = b.enqueue(Box::new(shot));
    b.advance(vec![], 0.4);
    assert!((pos(&b, id).x - 150.).abs() < 1e-8);
    assert_eq!(hp(&b, target), 100.);
    b.advance(vec![], 0.1);
    assert!(!b.active.contains_key(&id));
    assert_eq!(hp(&b, target), 100.);
}
#[test]
fn opposing_projectiles_cancel_regardless_of_damage_at_multiple_tick_rates() {
    for hz in [20., 30., 60.] {
        let mut b = Battle::new(test_config());
        let mut a = projectile(p(90., 40.), Team::A, Movement::Direction(p(1., 0.)));
        a.hit = HitPolicy::None;
        a.damage = 1.;
        let mut c = projectile(p(110., 40.), Team::B, Movement::Direction(p(-1., 0.)));
        c.hit = HitPolicy::None;
        c.damage = 99.;
        let a = b.enqueue(Box::new(a));
        let c = b.enqueue(Box::new(c));
        for _ in 0..8 {
            b.advance(vec![], 1. / hz);
        }
        assert!(!b.active.contains_key(&a));
        assert!(!b.active.contains_key(&c));
    }
}
#[test]
fn friendly_and_ineligible_do_not_cancel() {
    for (team, interception) in [
        (Team::A, Interception::NormalAttack),
        (Team::B, Interception::None),
    ] {
        let mut b = Battle::new(test_config());
        let mut a = projectile(p(90., 40.), Team::A, Movement::Direction(p(1., 0.)));
        a.hit = HitPolicy::None;
        let mut c = projectile(p(110., 40.), team, Movement::Direction(p(-1., 0.)));
        c.hit = HitPolicy::None;
        c.interception = interception;
        let a = b.enqueue(Box::new(a));
        let c = b.enqueue(Box::new(c));
        b.advance(vec![], 0.1);
        assert!(b.active.contains_key(&a) && b.active.contains_key(&c));
    }
}
#[test]
fn event_time_decides_hit_or_cancellation() {
    for (other_x, expected_health) in [(200., 100.), (250., 90.)] {
        let mut b = Battle::new(test_config());
        let (_, target) = players(&b);
        let mut a = projectile(p(50., 80.), Team::A, Movement::Tracking(target));
        a.speed = 100.;
        let mut c = projectile(p(other_x, 80.), Team::B, Movement::Direction(p(-1., 0.)));
        c.speed = 100.;
        c.hit = HitPolicy::None;
        let a = b.enqueue(Box::new(a));
        let c = b.enqueue(Box::new(c));
        b.advance(vec![], 1.);
        assert_eq!(hp(&b, target), expected_health);
        assert!(!b.active.contains_key(&a));
        assert_eq!(b.active.contains_key(&c), expected_health == 90.);
    }
}
#[test]
fn three_way_collision_is_deterministic_and_only_one_pair_cancels() {
    let mut b = Battle::new(test_config());
    let mut ids = Vec::new();
    for (x, team, dx) in [
        (90., Team::A, 1.),
        (110., Team::B, -1.),
        (110., Team::B, -1.),
    ] {
        let mut shot = projectile(p(x, 40.), team, Movement::Direction(p(dx, 0.)));
        shot.hit = HitPolicy::None;
        ids.push(b.enqueue(Box::new(shot)));
    }
    b.advance(vec![], 0.1);
    assert!(!b.active.contains_key(&ids[0]));
    assert!(!b.active.contains_key(&ids[1]));
    assert!(b.active.contains_key(&ids[2]));
}
#[test]
fn tracing_single_target_does_not_hit_intervening_unit() {
    let mut b = Battle::new(test_config());
    let (a, target) = players(&b);
    b.active
        .get_mut(&a)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = p(100., 80.);
    let shot = b.enqueue(Box::new(projectile(
        p(50., 80.),
        Team::A,
        Movement::Tracking(target),
    )));
    b.advance(vec![], 0.5);
    assert!(!b.active.contains_key(&shot));
    assert_eq!(hp(&b, a), 100.);
    assert_eq!(hp(&b, target), 90.);
}
#[test]
fn target_death_ends_tracking_and_armor_is_used_on_hit() {
    let mut b = Battle::new(test_config());
    let (a, target) = players(&b);
    b.active
        .get_mut(&target)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(a, 7, Modifier::DamageTaken(0.5), false);
    let cfg = b.config.clone();
    let shot = Projectile::normal_tracking(
        &cfg,
        p(50., 80.),
        p(150., 80.),
        target,
        Team::A,
        Some(a),
        5.,
        Grade(2),
    );
    assert_eq!(shot.speed, 250.);
    assert_eq!(shot.intercept_radius, 1.);
    assert_eq!(shot.unit_radius, 0.);
    assert_eq!(shot.position, p(50., 80.));
    let id = b.enqueue(Box::new(shot));
    b.advance(vec![], 0.5);
    assert!(!b.active.contains_key(&id));
    assert_eq!(hp(&b, target), 95.);
    b.active
        .get_mut(&target)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.01);
    let id = b.enqueue(Box::new(projectile(
        p(50., 80.),
        Team::A,
        Movement::Tracking(target),
    )));
    b.advance(vec![], 0.1);
    assert!(!b.active.contains_key(&id));
}
#[test]
fn multiple_hits_apply_once_each_before_lowest_grade_death() {
    let mut b = Battle::new(test_config());
    let (_, target) = players(&b);
    b.active
        .get_mut(&target)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 30.;
    let mut a = projectile(p(50., 80.), Team::A, Movement::Tracking(target));
    a.damage = 10.;
    let mut c = projectile(p(50., 80.), Team::A, Movement::Tracking(target));
    c.damage = 20.;
    let a = b.enqueue(Box::new(a));
    let c = b.enqueue(Box::new(c));
    b.advance(vec![], 0.5);
    assert!(!b.active.contains_key(&a) && !b.active.contains_key(&c));
    assert_eq!(hp(&b, target), 0.);
    assert!(b.active[&target].is_dead());
    b.advance(vec![], 0.1);
    assert_eq!(hp(&b, target), 0.);
}
#[test]
fn projectile_resolver_is_independent_of_input_traversal_order() {
    let b = Battle::new(test_config());
    let view = BattleView {
        active: &b.active,
        dt: 0.1,
        events: &b.events,
        tick: b.tick,
        grade: Grade(2),
        bounds: b.config.battlefield_bounds(),
        config: &b.config,
    };
    let mut a = projectile(p(90., 40.), Team::A, Movement::Direction(p(1., 0.)));
    a.hit = HitPolicy::None;
    let mut c = projectile(p(110., 40.), Team::B, Movement::Direction(p(-1., 0.)));
    c.hit = HitPolicy::None;
    let (id1, id2) = (StateId(10), StateId(11));
    let forward = crate::projectile::resolve(
        vec![(id1, a.step(id1, &view)), (id2, c.step(id2, &view))],
        &view,
    );
    let backward = crate::projectile::resolve(
        vec![(id2, c.step(id2, &view)), (id1, a.step(id1, &view))],
        &view,
    );
    let result = |v: Vec<(StateId, Outcome)>| {
        v.into_iter()
            .map(|(id, o)| (id, o.finish, o.operations.len()))
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(result(forward), result(backward));
}
#[test]
fn piercing_projectile_does_not_repeat_hits_on_the_same_unit() {
    let mut b = Battle::new(test_config());
    let (_, target) = players(&b);
    let mut shot = projectile(p(145., 80.), Team::A, Movement::Direction(p(1., 0.)));
    shot.speed = 1.;
    shot.hit = HitPolicy::EnemyUnits { piercing: true };
    shot.interception = Interception::None;
    let id = b.enqueue(Box::new(shot));
    b.advance(vec![], 1.);
    assert_eq!(hp(&b, target), 90.);
    assert!(b.active.contains_key(&id));
    b.advance(vec![], 1.);
    assert_eq!(hp(&b, target), 90.);
}
#[test]
fn reaching_destination_ends_before_later_interception() {
    let mut b = Battle::new(test_config());
    let (_, target) = players(&b);
    let mut a = projectile(p(0., 0.), Team::A, Movement::Destination(p(1., 0.)));
    a.speed = 100.;
    a.hit = HitPolicy::None;
    a.arrival_effect = Some((target, 7.));
    let mut c = projectile(p(5., 0.), Team::B, Movement::Direction(p(-1., 0.)));
    c.speed = 100.;
    c.hit = HitPolicy::None;
    let a = b.enqueue(Box::new(a));
    let c = b.enqueue(Box::new(c));
    b.advance(vec![], 0.1);
    assert!(!b.active.contains_key(&a));
    assert!(b.active.contains_key(&c));
    assert_eq!(hp(&b, target), 93.);
}
#[test]
fn exact_simultaneous_hit_and_interception_prioritize_interception() {
    let mut b = Battle::new(test_config());
    let (_, target) = players(&b);
    let mut a = projectile(p(50., 80.), Team::A, Movement::Tracking(target));
    a.speed = 100.;
    let mut c = projectile(p(242., 80.), Team::B, Movement::Direction(p(-1., 0.)));
    c.speed = 100.;
    c.hit = HitPolicy::None;
    let a = b.enqueue(Box::new(a));
    let c = b.enqueue(Box::new(c));
    b.advance(vec![], 1.);
    assert!(!b.active.contains_key(&a));
    assert!(!b.active.contains_key(&c));
    assert_eq!(hp(&b, target), 100.);
}
#[test]
fn tracking_recalculates_after_target_moves_midflight() {
    let mut b = Battle::new(test_config());
    let (_, target) = players(&b);
    let id = b.enqueue(Box::new(projectile(
        p(50., 80.),
        Team::A,
        Movement::Tracking(target),
    )));
    b.advance(vec![], 0.1);
    assert_eq!(pos(&b, id), p(75., 80.));
    b.active
        .get_mut(&target)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = p(100., 100.);
    b.advance(vec![], 0.2);
    assert!(!b.active.contains_key(&id));
    assert_eq!(hp(&b, target), 90.);
}
#[test]
fn fixed_direction_ignores_source_movement_and_facing() {
    let mut b = Battle::new(test_config());
    let (source, _) = players(&b);
    let mut shot = projectile(p(50., 40.), Team::A, Movement::Direction(p(1., 0.)));
    shot.source = Some(source);
    shot.hit = HitPolicy::None;
    let id = b.enqueue(Box::new(shot));
    b.advance(vec![], 0.1);
    let unit = b.active.get_mut(&source).unwrap().unit_mut().unwrap();
    unit.dynamic.position = p(0., 0.);
    unit.dynamic.facing = 2.0;
    b.advance(vec![], 0.1);
    assert_eq!(pos(&b, id), p(100., 40.));
}
#[test]
fn public_projectile_snapshot_exposes_only_visual_data_and_removes_finished() {
    let mut b = Battle::new(test_config());
    let (a, target) = players(&b);
    let mut shot = projectile(p(50., 40.), Team::A, Movement::Direction(p(1., 0.)));
    shot.hit = HitPolicy::None;
    shot.source = Some(a);
    shot.remaining = 0.15;
    let id = b.enqueue(Box::new(shot));
    assert!(b.snapshot().projectiles.is_empty());
    b.advance(vec![], 0.05);
    let snapshot = b.snapshot().for_player(1);
    let value = serde_json::to_value(snapshot).unwrap();
    let projectile = &value["projectiles"][0];
    assert_eq!(projectile["id"], id.0);
    assert_eq!(projectile["team"], "a");
    assert_eq!(projectile["visual"], "projectile");
    assert!(
        projectile.get("source").is_none()
            && projectile.get("damage").is_none()
            && projectile.get("movement").is_none()
    );
    assert_eq!(value["projectiles"].as_array().unwrap().len(), 1);
    assert!(b.active.contains_key(&target));
    b.advance(vec![], 0.11);
    assert!(b.snapshot().projectiles.is_empty());
}
#[test]
fn invalid_and_expired_projectiles_do_not_persist() {
    let mut b = Battle::new(test_config());
    let mut invalid = projectile(p(1., 1.), Team::A, Movement::Direction(p(0., 0.)));
    invalid.hit = HitPolicy::None;
    let id = b.enqueue(Box::new(invalid));
    let mut timed = projectile(p(2., 2.), Team::A, Movement::Direction(p(1., 0.)));
    timed.hit = HitPolicy::None;
    timed.remaining = 0.01;
    let id2 = b.enqueue(Box::new(timed));
    b.advance(vec![], 0.1);
    assert!(!b.active.contains_key(&id));
    assert!(!b.active.contains_key(&id2));
}
