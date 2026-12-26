use super::*;
fn body(x: f64) -> Body {
    Body {
        id: x.to_bits(),
        position: Point { x, y: 0. },
        desired: Point { x: 0., y: 0. },
        radius: 5.,
        layer: Height::Ground,
        separates: true,
        accepts_displacement: true,
    }
}
#[test]
fn separating_pair_and_fixed_obstacle() {
    let v = velocities(&[body(0.), body(8.)], 1. / 60., Parameters::default());
    assert_eq!(v[0].x, -1.);
    assert_eq!(v[1].x, 1.);
    let mut b = body(8.);
    b.separates = false;
    b.accepts_displacement = false;
    let v = velocities(&[body(0.), b], 1. / 60., Parameters::default());
    assert_eq!(v[0].x, 0.);
    assert_eq!(v[1].x, 0.);
}
#[test]
fn swept_contact_and_stable_concentric_order() {
    let mut a = body(0.);
    let mut b = body(20.);
    a.desired = Point { x: 100., y: 0. };
    let forward = velocities(&[a, b], 1., Parameters::default());
    assert!(forward[0].x < 100. && forward[1].x > 0.);
    b.position = a.position;
    b.id = 1;
    a.id = 2;
    a.desired = Point { x: 0., y: 0. };
    let one = velocities(&[a, b], 1. / 60., Parameters::default());
    let two = velocities(&[b, a], 1. / 60., Parameters::default());
    assert_eq!(one[0], two[1]);
    assert_eq!(one[1], two[0]);
    assert!(one.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
}
#[test]
fn occupancy_is_asymmetric_and_landing_does_not_use_runtime_spawn_radius() {
    let origin = Point { x: 0., y: 0. };
    let mut b = body(7.);
    b.radius = 5.;
    assert!(!placement_allowed(b.position, b.radius, &[(origin, 5.)]));
    assert!(placement_allowed(origin, 5., &[]));
    assert_eq!(landing_position(origin, 5., Height::Ground, b).x, 10.);
    b.layer = Height::Air;
    assert_eq!(landing_position(origin, 5., Height::Ground, b), b.position);
}
#[test]
fn moving_unit_pushes_stationary_unit_while_fixed_one_slides() {
    let mut a = body(0.);
    a.id = 1;
    a.desired = Point { x: 10., y: 3. };
    let mut b = body(10.);
    b.id = 2;
    let v = velocities(&[a, b], 0.1, Parameters::default());
    assert!((v[0].x - 5.).abs() < 1e-9);
    assert!((v[1].x - 5.).abs() < 1e-9);
    assert_eq!(v[0].y, 3.);
    b.separates = false;
    b.accepts_displacement = false;
    let v = velocities(&[a, b], 0.1, Parameters::default());
    assert!(v[0].x.abs() < 1e-9);
    assert_eq!(v[0].y, 3.);
    assert_eq!(v[1].x, 0.);
}
#[test]
fn layers_do_not_interact_and_source_removal_is_immediate() {
    let mut a = body(0.);
    a.id = 1;
    let mut b = body(1.);
    b.id = 2;
    b.layer = Height::Air;
    assert_eq!(
        velocities(&[a, b], 1. / 60., Parameters::default()),
        vec![a.desired, b.desired]
    );
    b.layer = Height::Ground;
    assert!(velocities(&[a, b], 1. / 60., Parameters::default())[0].length() > 0.);
    assert_eq!(
        velocities(&[a], 1. / 60., Parameters::default())[0],
        a.desired
    );
}
#[test]
fn concentric_crowd_separates_with_finite_velocities() {
    let mut bodies: Vec<_> = (0..6)
        .map(|id| {
            let mut b = body(0.);
            b.id = id;
            b
        })
        .collect();
    for _ in 0..120 {
        let v = velocities(&bodies, 1. / 60., Parameters::default());
        for (b, v) in bodies.iter_mut().zip(v) {
            b.position = b.position + v * (1. / 60.);
            assert!(b.position.x.is_finite() && b.position.y.is_finite());
        }
    }
    assert!(bodies.iter().any(|b| b.position.length() > 0.5));
}
#[test]
fn fixed_obstacles_allow_sliding_and_symmetric_narrow_gap_progress() {
    fn run(y: f64) -> Point {
        let mut moving = body(-16.);
        moving.id = 1;
        moving.position.y = y;
        let mut upper = body(0.);
        upper.id = 2;
        upper.position.y = 7.;
        upper.accepts_displacement = false;
        upper.separates = false;
        let mut lower = body(0.);
        lower.id = 3;
        lower.position.y = -7.;
        lower.accepts_displacement = false;
        lower.separates = false;
        for _ in 0..360 {
            moving.desired = Point { x: 10., y: 0. };
            let v = velocities(&[moving, upper, lower], 1. / 60., Parameters::default());
            moving.position = moving.position + v[0] * (1. / 60.);
        }
        moving.position
    }
    let middle = run(0.);
    let above = run(2.);
    let below = run(-2.);
    let outside_above = run(8.);
    let outside_below = run(-8.);
    println!("narrow gap: middle={middle:?}, above={above:?}, below={below:?}, outside={outside_above:?}/{outside_below:?}");
    assert!(middle.x > 5. && middle.y.abs() < 1e-9);
    assert!(above.x > 5. && below.x > 5.);
    assert!((above.x - below.x).abs() < 1e-8 && (above.y + below.y).abs() < 1e-8);
    assert!(middle.x < 44. && outside_above.y > 7. && outside_below.y < -7.);
    assert!(
        (outside_above.x - outside_below.x).abs() < 1e-8
            && (outside_above.y + outside_below.y).abs() < 1e-8
    );
}
#[test]
fn separation_near_tangency_does_not_overshoot() {
    let mut a = body(0.);
    let mut b = body(9.999);
    a.id = 1;
    b.id = 2;
    let dt = 1. / 60.;
    let v = velocities(&[a, b], dt, Parameters::default());
    let distance = (a.position + v[0] * dt).distance(b.position + v[1] * dt);
    assert!((distance - 10.).abs() < 1e-9);
}
#[test]
fn natural_separation_uses_game_seconds_and_tangent_stop() {
    for hz in [20, 30, 60] {
        let mut a = body(0.);
        a.id = 1;
        let mut b = body(8.);
        b.id = 2;
        let dt = 1. / hz as f64;
        for _ in 0..hz {
            let v = velocities(&[a, b], dt, Parameters::default());
            a.position = a.position + v[0] * dt;
            b.position = b.position + v[1] * dt;
        }
        assert!((a.position.x + 1.).abs() < 1e-8 && (b.position.x - 9.).abs() < 1e-8);
        let v = velocities(&[a, b], dt, Parameters::default());
        assert!(v[0].length() < 1e-8 && v[1].length() < 1e-8);
    }
}
#[test]
fn landing_uses_placement_radius_not_larger_body_radius() {
    let mut body = body(1.);
    body.id = 1;
    let origin = Point { x: 0., y: 0. };
    let final_position = landing_position(origin, 5., Height::Ground, body);
    assert_eq!(final_position, Point { x: 10., y: 0. });
    assert!(final_position.distance(origin) < 12. + body.radius);
    body.accepts_displacement = false;
    assert_eq!(
        landing_position(origin, 5., Height::Ground, body),
        body.position
    );
}
#[test]
fn fixed_obstacle_slides_then_returns_to_requested_velocity() {
    let mut a = body(-15.);
    a.id = 1;
    a.position.y = 3.;
    a.desired = Point { x: 10., y: 0. };
    let mut fixed = body(0.);
    fixed.id = 2;
    fixed.accepts_displacement = false;
    fixed.separates = false;
    let mut slid = false;
    for _ in 0..360 {
        let v = velocities(&[a, fixed], 1. / 60., Parameters::default());
        slid |= v[0].y > 0.01;
        a.position = a.position + v[0] * (1. / 60.);
    }
    let after = velocities(&[a, fixed], 1. / 60., Parameters::default());
    assert!(slid && a.position.x > 10. && a.position.y > 3., "{a:?}");
    assert!((after[0].x - 10.).abs() < 1e-9 && after[0].y.abs() < 1e-9);
    assert_eq!(after[1], Point { x: 0., y: 0. });
}
#[test]
fn permutation_of_input_does_not_change_per_identity_velocities() {
    let mut a = body(0.);
    a.id = 7;
    a.desired = Point { x: 10., y: 2. };
    let mut b = body(8.);
    b.id = 4;
    let mut c = body(3.);
    c.id = 9;
    c.position.y = 5.;
    let one = velocities(&[a, b, c], 1. / 60., Parameters::default());
    let two = velocities(&[c, a, b], 1. / 60., Parameters::default());
    assert_eq!(one[0], two[1]);
    assert_eq!(one[1], two[2]);
    assert_eq!(one[2], two[0]);
}
#[test]
fn natural_separation_and_dynamic_push_permissions_are_independent() {
    let mut a = body(0.);
    a.id = 1;
    a.accepts_displacement = false;
    let mut b = body(8.);
    b.id = 2;
    let v = velocities(&[a, b], 0.1, Parameters::default());
    assert_eq!(v[0].x, -1.);
    assert_eq!(v[1].x, 1.);
}
