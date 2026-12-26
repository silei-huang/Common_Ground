use super::*;
fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}
#[test]
fn growing_circle_handles_motion_expansion_and_tangency() {
    assert_eq!(
        growing_circle_first_contact(p(0., 0.), p(10., 0.), p(0., 0.), 1., 1.),
        Some(0.)
    );
    assert!(
        (growing_circle_first_contact(p(0., 0.), p(10., 0.), p(6., 0.), 1., 1.).unwrap()
            - 5. / 11.)
            .abs()
            < 1e-9
    );
    assert!(
        (growing_circle_first_contact(p(0., 0.), p(0., 0.), p(3., 0.), 1., 4.).unwrap() - 0.5)
            .abs()
            < 1e-9
    );
    assert_eq!(
        growing_circle_first_contact(p(0., 0.), p(10., 0.), p(5., 2.), 2., 0.),
        Some(0.5)
    );
    assert_eq!(
        growing_circle_first_contact(p(0., 0.), p(0., 0.), p(3., 0.), 1., 0.),
        None
    );
}
#[test]
fn forward_strip_uses_intersecting_front_edge() {
    let entry = |x, y, r| forward_strip_entry(p(0., 0.), p(1., 0.), 10., p(x, y), r);
    assert_eq!(entry(40., -8., 5.), Some(35.));
    assert_eq!(entry(42.5, 9., 10.), Some(32.5));
    assert!((entry(42.5, 18.5, 10.).unwrap() - 37.232173) < 1e-5);
    assert_eq!(entry(40., 20., 10.), Some(40.));
    assert_eq!(entry(-6., 0., 5.), None);
    assert_eq!(entry(-4., 0., 5.), Some(0.));
    assert_eq!(entry(40., 20.01, 10.), None);
    let a = p(40., -8.);
    let b = p(42.5, 9.);
    let d = p(1., 0.);
    let first_a = forward_strip_entry(p(0., 0.), d, 10., a, 5.).unwrap();
    let first_b = forward_strip_entry(p(0., 0.), d, 10., b, 10.).unwrap();
    let shifted_a = forward_strip_entry(p(0., -8.), d, 10., a, 5.).unwrap();
    let shifted_b = forward_strip_entry(p(0., -8.), d, 10., b, 10.).unwrap();
    assert!(first_b < first_a && shifted_a < shifted_b);
    assert_eq!(forward_strip_entry(p(0., 0.), p(0., 0.), 10., a, 5.), None);
}
#[test]
fn continuous_contact_handles_overlap_stationary_tangent_and_misses() {
    assert_eq!(
        moving_circles_first_contact(p(0., 0.), p(0., 0.), p(1., 0.), p(0., 0.), 1.),
        Some(0.)
    );
    assert_eq!(
        moving_circles_first_contact(p(0., 0.), p(0., 0.), p(2., 0.), p(0., 0.), 1.),
        None
    );
    assert!(
        (moving_circles_first_contact(p(-2., 1.), p(4., 0.), p(0., 0.), p(0., 0.), 1.).unwrap()
            - 0.5)
            .abs()
            < 1e-12
    );
    assert_eq!(
        moving_circles_first_contact(p(-2., 1.1), p(4., 0.), p(0., 0.), p(0., 0.), 1.),
        None
    );
}
#[test]
fn vector_math_and_zero_normalize() {
    assert_eq!(p(1., 2.) + p(3., 4.), p(4., 6.));
    assert_eq!(p(3., 4.).length_squared(), 25.);
    assert_eq!(p(0., 0.).distance(p(3., 4.)), 5.);
    assert_eq!(p(0., 0.).normalized(), None);
    assert!((p(3., 4.).normalized().unwrap() - p(0.6, 0.8)).length() < 1e-12);
}
#[test]
fn circle_and_rect_tangency() {
    assert!(circles_intersect(p(0., 0.), 2., p(5., 0.), 3.));
    let rect = Rect {
        min: p(-2., -1.),
        max: p(2., 1.),
    };
    assert!(rect_circle_intersect(rect, p(3., 1.), 1.));
    assert!(!rect_circle_intersect(rect, p(3.1, 1.), 1.));
    assert!(oriented_rect_circle_intersect(
        p(0., 0.),
        p(2., 1.),
        std::f64::consts::FRAC_PI_2,
        p(0., 3.),
        1.
    ));
}
#[test]
fn swept_segment_hits_even_when_endpoints_miss() {
    assert!(segment_circle_intersect(
        p(0., 0.),
        p(100., 0.),
        p(50., 1.),
        1.
    ));
    assert!(swept_path_circle_intersect(
        p(0., 0.),
        p(100., 0.),
        4.,
        p(50., 3.),
        1.
    ));
    assert!(!swept_path_circle_intersect(
        p(0., 0.),
        p(100., 0.),
        4.,
        p(50., 3.1),
        1.
    ));
    assert!(segment_circle_intersect(
        p(0., 0.),
        p(0., 0.),
        p(1., 0.),
        1.
    ));
}
