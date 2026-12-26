use super::*;
use std::any::Any;
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 30.), (2, 160.)] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x, y: 80. };
        p.target = p.unit.dynamic.position;
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "invincible_mover".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    b
}
fn cast(b: &mut Battle, target: Point) -> u64 {
    let id = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target,
        }],
        1. / 60.,
    );
    id
}
struct Hit(StateId);
impl State for Hit {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.0,
                operation: Modification::Damage {
                    amount: 100.,
                    source: Some(StateId(2)),
                },
            }],
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
#[test]
fn invincible_mover_travels_six_basic_hits_blasts_returns_then_weakens() {
    let mut b = setup();
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let own = b.active[&StateId(1)].unit().unwrap().dynamic.health;
    cast(&mut b, Point { x: 160., y: 80. });
    let mut immune = false;
    let mut slow = false;
    let mut returned = false;
    for tick in 0..300 {
        if tick == 40 {
            b.enqueue(Box::new(Hit(StateId(1))));
        }
        b.advance(vec![], 1. / 60.);
        let u = b.active[&StateId(1)].unit().unwrap();
        immune |= u.effective().control_immune && u.effective().damage_taken_multiplier == 0.;
        slow |= b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier
            < 1.;
        returned |=
            (u.dynamic.position.x - 30.).abs() < 1e-8 && u.effective().damage_taken_multiplier > 1.;
    }
    assert!(immune && slow && returned);
    assert_eq!(b.active[&StateId(1)].unit().unwrap().dynamic.health, own);
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        6. * 91. + 177.
    );
    assert_eq!(
        b.visual_effects
            .iter()
            .filter(|(_, v)| v.kind == "invincible_mover_impact")
            .count(),
        1
    );
}
#[test]
fn invincible_mover_empty_area_blasts_without_waiting_for_six_hits() {
    let mut b = setup();
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b, Point { x: 35., y: 140. });
    let mut blast_tick = None;
    for tick in 0..100 {
        b.advance(vec![], 1. / 60.);
        if b.visual_effects
            .iter()
            .any(|(_, v)| v.kind == "invincible_mover_impact")
        {
            blast_tick = Some(tick);
            break;
        }
    }
    assert!(blast_tick.is_some_and(|tick| tick < 80));
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, before);
}
#[test]
fn invincible_mover_mounted_rejection_does_not_consume_card() {
    let mut b = setup();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, crate::attributes::Modifier::Mounted, false);
    let before = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .mana;
    let id = cast(&mut b, Point { x: 160., y: 80. });
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(p.data.deck.iter().take(4).any(|c| c.id == id));
    assert_eq!(p.data.mana, before);
}
#[test]
fn invincible_mover_weakness_starts_after_return_and_expires_after_five_seconds() {
    let mut b = setup();
    cast(&mut b, Point { x: 35., y: 140. });
    let mut began = false;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(1)]
            .unit()
            .unwrap()
            .effective()
            .damage_taken_multiplier
            > 1.
        {
            began = true;
            break;
        }
    }
    assert!(began);
    assert_eq!(
        b.active[&StateId(1)].unit().unwrap().dynamic.position,
        Point { x: 30., y: 80. }
    );
    assert!(b
        .snapshot()
        .area_visuals
        .iter()
        .any(|v| v.visual == "invincible_mover_weak"));
    for _ in 0..295 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        b.active[&StateId(1)]
            .unit()
            .unwrap()
            .effective()
            .damage_taken_multiplier
            > 1.
    );
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(1)]
            .unit()
            .unwrap()
            .effective()
            .damage_taken_multiplier,
        1.
    );
    assert!(!b
        .snapshot()
        .area_visuals
        .iter()
        .any(|v| v.visual == "invincible_mover_weak"));
}
