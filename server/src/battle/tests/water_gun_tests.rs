use super::*;
fn setup(speed: f64) -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    cfg.card_definitions
        .get_mut("water_gun")
        .unwrap()
        .parameters
        .insert("speed".into(), speed);
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 100.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    b
}
fn cast(b: &mut Battle) {
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "water_gun".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 150., y: 80. },
        }],
        1. / 60.,
    );
}
#[test]
fn water_ten_hits_keep_per_cast_stacks_until_last_projectile() {
    let mut b = setup(250.);
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b);
    for _ in 0..360 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        1276.
    );
    assert!(!b.active.values().any(|s| s
        .effect_context()
        .is_some_and(|ctx| ctx.effect_id == "water_gun")));
}
#[test]
fn interrupting_water_stops_launches_but_not_already_airborne_shot() {
    let mut b = setup(20.);
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b);
    for _ in 0..24 {
        b.advance(vec![], 1. / 60.);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "test_instant".into();
    p.data.deck[0].cost = 2.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 100., y: 100. },
        }],
        1. / 60.,
    );
    assert!(b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::PlayerCardAccepted(c,_) if c.instance_id==Some(id))));
    for _ in 0..330 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        88.
    );
    assert!(!b.active.values().any(|s| s
        .effect_context()
        .is_some_and(|ctx| ctx.effect_id == "water_gun")));
}

struct Dummy(Unit);
impl State for Dummy {
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn unit(&self) -> Option<&Unit> {
        Some(&self.0)
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        Some(&mut self.0)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome::default()
    }
    fn apply_update(&mut self, _: Box<dyn std::any::Any + Send>) {}
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
#[test]
fn water_preserves_independent_hit_counts_across_a_b_a_targets() {
    let mut b = setup(250.);
    let dummy = Unit {
        base: crate::attributes::BaseAttributes {
            max_health: 1000.,
            move_speed: 0.,
            attack_speed: 0.,
            attack_damage: 0.,
            attack_range: 0.,
        },
        dynamic: UnitDynamic {
            position: Point { x: 100., y: 140. },
            facing: 0.,
            health: 1000.,
        },
        modifiers: crate::attributes::Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    };
    let other = b.insert_initial(Box::new(Dummy(dummy)));
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b);
    for _ in 0..22 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        88.
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position
        .y = 20.;
    b.active
        .get_mut(&other)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position
        .y = 80.;
    for _ in 0..30 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(1000. - b.active[&other].unit().unwrap().dynamic.health, 88.);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position
        .y = 80.;
    b.active
        .get_mut(&other)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position
        .y = 140.;
    for _ in 0..30 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        185.
    );
}

#[test]
fn water_emits_from_moving_caster_but_keeps_original_axis() {
    let mut b = setup(250.);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position
        .y = 20.;
    cast(&mut b);
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 40., y: 140. },
        })],
        1. / 60.,
    );
    let mut found = None;
    for _ in 0..50 {
        b.advance(vec![], 1. / 60.);
        if let Some((id, pos)) = b.active.iter().find_map(|(&id, s)| {
            s.moving_visual()
                .and_then(|(pos, _, v)| (v == "water_shot" && pos.y > 81.).then_some((id, pos)))
        }) {
            found = Some((id, pos));
            break;
        }
    }
    let (shot, start) = found.expect("later shot must use the caster's moved position");
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let end = b.active[&shot].moving_visual().unwrap().0;
    assert!(end.x > start.x);
    assert!(
        (end.y - start.y).abs() < 1e-9,
        "water axis rotated with the moving caster"
    );
}

struct ImpactBatch {
    cast: StateId,
    reverse: bool,
}
impl State for ImpactBatch {
    fn grade(&self) -> Grade {
        Grade(3)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        let mut shots = vec![0, 1];
        if self.reverse {
            shots.reverse();
        }
        Outcome {
            finish: true,
            events: shots
                .into_iter()
                .map(|shot| crate::cards::CardEvent::WaterImpact {
                    cast: self.cast,
                    shot,
                    fraction: 0.5,
                    targets: vec![StateId(2)],
                })
                .collect(),
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, _: Box<dyn std::any::Any + Send>) {}
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
#[test]
fn water_same_grade_impacts_merge_without_replaying_or_iteration_dependence() {
    for reverse in [false, true] {
        let mut b = setup(20.);
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position
            .y = 20.;
        let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
        cast(&mut b);
        let tracker = loop {
            b.advance(vec![], 1. / 60.);
            if let Some(id) = b.active.iter().find_map(|(&id, s)| {
                (s.grade() == Grade(2)
                    && s.effect_context()
                        .is_some_and(|c| c.effect_id == "water_gun"))
                .then_some(id)
            }) {
                break id;
            }
        };
        b.insert_initial(Box::new(ImpactBatch {
            cast: tracker,
            reverse,
        }));
        for _ in 0..3 {
            b.advance(vec![], 1. / 60.);
        }
        assert_eq!(
            hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
            185.,
            "reverse={reverse}"
        );
    }
}

struct ClearShot(StateId);
impl State for ClearShot {
    fn grade(&self) -> Grade {
        Grade(4)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.0,
                operation: Modification::Clear,
            }],
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, _: Box<dyn std::any::Any + Send>) {}
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
#[test]
fn clearing_water_projectile_does_not_cancel_channel() {
    let mut b = setup(20.);
    cast(&mut b);
    let shot = loop {
        b.advance(vec![], 1. / 60.);
        if let Some(id) = b.active.iter().find_map(|(&id, s)| {
            s.moving_visual()
                .is_some_and(|(_, _, v)| v == "water_shot")
                .then_some(id)
        }) {
            break id;
        }
    };
    b.insert_initial(Box::new(ClearShot(shot)));
    b.advance(vec![], 1. / 60.);
    assert!(!b.active.contains_key(&shot));
    assert!(b.active.values().any(|s| s
        .area_visual(&BattleView {
            active: &b.active,
            dt: 1. / 60.,
            events: &b.events,
            tick: b.tick,
            grade: Grade(2),
            bounds: b.config.battlefield_bounds(),
            config: &b.config
        })
        .is_some_and(|v| v.visual == "water_channel")));
    assert!(
        b.active[&StateId(1)]
            .unit()
            .unwrap()
            .effective()
            .block_attack
    );
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        b.active
            .values()
            .any(|s| s.moving_visual().is_some_and(|(_, _, v)| v == "water_shot")),
        "subsequent shot should still launch"
    );
}

#[test]
fn water_hits_grade_one_dome_through_normal_damage_settlement() {
    let mut b = setup(250.);
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "big_shield".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: id,
            target: Point { x: 100., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..45 {
        b.advance(vec![], 1. / 60.);
    }
    let shield = b
        .active
        .iter()
        .find_map(|(&id, s)| s.barrier().map(|v| (id, v.3)))
        .expect("dome spawned");
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b);
    for _ in 0..24 {
        b.advance(vec![], 1. / 60.);
    }
    let after = b.active[&shield.0].barrier().unwrap().3;
    assert_eq!(shield.1 - after, 88.);
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, hp);
}
