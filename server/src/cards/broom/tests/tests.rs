use super::*;
fn ctx(start: Point, end: Point) -> CastContext {
    let cfg = crate::battle::BattleConfig::default();
    let d = &cfg.card_definitions["flying_broomstick"];
    let mut values = d.parameters.clone();
    values.extend(d.levels[&18].clone());
    CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "flying_broomstick".into(),
        played_kind: "flying_broomstick".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "flying_broomstick".into(),
        values,
        level: 18,
        source: StateId(1),
        owner: 1,
        team: crate::battle::Team::A,
        target: end,
        origin: Some(start),
        facing: 0.,
        invocation: super::super::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime()
}
#[test]
fn ellipse_rotates_with_cast_direction_and_returns() {
    let bounds = Rect {
        min: Point {
            x: -1000.,
            y: -1000.,
        },
        max: Point { x: 1000., y: 1000. },
    };
    for end in [
        Point { x: 150., y: 80. },
        Point { x: 50., y: 180. },
        Point { x: 110., y: 160. },
    ] {
        let start = Point { x: 50., y: 80. };
        let b = Broom::new(ctx(start, end)).unwrap();
        let t = b.duration(start);
        assert!(b.position(start, 0., bounds).distance(start) < 1e-8);
        assert!(b.position(start, t / 2., bounds).distance(end) < 1e-8);
        assert!(b.position(start, t, bounds).distance(start) < 1e-8);
        let e = (end - start).normalized().unwrap();
        let n = Point { x: -e.y, y: e.x };
        let mid = (start + end) * 0.5;
        let q = b.position(start, t / 4., bounds) - mid;
        assert!(q.dot(e).abs() < 1e-8);
        assert!((q.dot(n).abs() - start.distance(end) / 4.).abs() < 1e-8);
        let delta = 0.0001;
        let u = b.position(start, delta, bounds) - b.position(start, 0., bounds);
        let speed = (u.dot(e).powi(2) + (u.dot(n) * 2.).powi(2)).sqrt() / delta;
        assert!((speed - 225.).abs() < 0.01);
    }
}
#[test]
fn duration_tracks_distance_and_boundaries_clip_center() {
    let bounds = Rect {
        min: Point { x: 0., y: 0. },
        max: Point { x: 200., y: 160. },
    };
    let a = Point { x: 10., y: 2. };
    let b = Broom::new(ctx(a, Point { x: 190., y: 2. })).unwrap();
    let c = Broom::new(ctx(a, Point { x: 100., y: 2. })).unwrap();
    assert!((b.duration(a) / c.duration(a) - 2.).abs() < 1e-9);
    for i in 0..100 {
        let p = b.position(a, b.duration(a) * i as f64 / 99., bounds);
        assert!(p.x >= 0. && p.x <= 200. && p.y >= 0. && p.y <= 160.);
    }
}
#[test]
fn world_space_sweep_respects_target_radius_at_tangency() {
    let a = Point { x: 0., y: 0. };
    let delta = Point { x: 100., y: 0. };
    let zero = Point { x: 0., y: 0. };
    for (unit_radius, limit) in [(5., 27.), (10., 32.)] {
        assert!(moving_circles_first_contact(
            a,
            delta,
            Point { x: 50., y: limit },
            zero,
            22. + unit_radius
        )
        .is_some());
        assert!(moving_circles_first_contact(
            a,
            delta,
            Point {
                x: 50.,
                y: limit + 0.01
            },
            zero,
            22. + unit_radius
        )
        .is_none());
    }
}
