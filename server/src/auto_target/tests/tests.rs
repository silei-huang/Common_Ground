use super::*;
#[test]
fn mapping_and_world_direction() {
    use Strategy::*;
    assert_eq!(player_strategy("spell_copy"), None);
    assert_eq!(player_strategy("card_stealer"), Some(PositionIndependent));
    assert_eq!(player_strategy("spell_copier"), Some(Forward));
    assert_eq!(player_strategy("resource_painter"), Some(Backward));
    assert_eq!(player_strategy("disarming"), Some(LowestEnemyHealthRatio));
    let b = Rect {
        min: Point { x: 0., y: 0. },
        max: Point { x: 200., y: 160. },
    };
    let p = Point { x: 50., y: 70. };
    assert_eq!(
        directional(p, Team::A, true, b, Some(30.), false),
        Some(Point { x: 80., y: 70. })
    );
    assert_eq!(
        directional(p, Team::A, true, b, None, true),
        Some(Point { x: 100., y: 70. })
    );
    assert_eq!(
        directional(p, Team::B, true, b, Some(30.), false),
        Some(Point { x: 20., y: 70. })
    );
    assert_eq!(
        directional(p, Team::B, false, b, None, false),
        Some(Point { x: 200., y: 70. })
    );
    assert_eq!(
        directional(Point { x: 150., y: 70. }, Team::A, true, b, None, true),
        Some(Point { x: 200., y: 70. })
    );
}
#[test]
fn direction_placement_finds_furthest_non_overlapping_point() {
    let occupied = [
        (Point { x: 0., y: 0. }, 5.),
        (Point { x: 30., y: 0. }, 5.),
        (Point { x: 20., y: 0. }, 2.),
    ];
    let got = farthest_open_on_ray(
        Point { x: 0., y: 0. },
        Point { x: 30., y: 0. },
        5.,
        &occupied,
    )
    .unwrap();
    assert!(got.x > 12.9 && got.x < 13.);
    assert!(crate::collision::placement_allowed(got, 5., &occupied));
    assert!(farthest_open_on_ray(
        Point { x: 0., y: 0. },
        Point { x: 5., y: 0. },
        5.,
        &occupied
    )
    .is_none());
    let reversed = [
        (Point { x: 100., y: 0. }, 5.),
        (Point { x: 70., y: 0. }, 5.),
    ];
    let got = farthest_open_on_ray(
        Point { x: 100., y: 0. },
        Point { x: 70., y: 0. },
        5.,
        &reversed,
    )
    .unwrap();
    assert!(got.x > 80. && got.x < 80.001);
}
