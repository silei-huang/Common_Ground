use super::*;
use std::any::Any;

fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 20.), (2, 190.)] {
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
fn cast(b: &mut Battle) -> StateId {
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "hatching_dragon_egg".into();
    p.data.deck[0].level = 13;
    p.data.deck[0].cost = 7.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 30., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
        if let Some(id) = b
            .active
            .iter()
            .find_map(|(&id, s)| (s.unit_visual_name() == Some("龙蛋")).then_some(id))
        {
            return id;
        }
    }
    panic!("egg did not spawn")
}
struct Hit {
    target: StateId,
    amount: f64,
}
struct Heal {
    target: StateId,
    amount: f64,
}
struct Shield {
    target: StateId,
    amount: f64,
    started: bool,
}
impl State for Shield {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        if self.started {
            return Outcome::default();
        }
        Outcome {
            own_update: Some(Box::new(true)),
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::GrantShield {
                    amount: self.amount,
                },
            }],
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(v) = update.downcast::<bool>() {
            self.started = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
impl State for Heal {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::Heal {
                    amount: self.amount,
                    source: Some(StateId(1)),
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
impl State for Hit {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::Damage {
                    amount: self.amount,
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
fn egg_natural_regeneration_hatches_and_dragon_breath_is_authoritative() {
    let mut b = setup();
    let egg = cast(&mut b);
    assert_eq!(b.active[&egg].unit().unwrap().dynamic.health, 321.);
    for _ in 0..(14 * 60 + 4) {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active.contains_key(&egg));
    assert_eq!(b.active[&egg].unit().unwrap().dynamic.health, 657.);
    for _ in 0..70 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active.contains_key(&egg));
    let dragon = b
        .active
        .iter()
        .find_map(|(&id, s)| (s.unit_visual_name() == Some("孵化幼龙")).then_some(id))
        .expect("hatchling");
    assert_eq!(b.active[&dragon].unit().unwrap().base.max_health, 791.);
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    for _ in 0..220 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        before - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        3. * 182.,
        "three independent level-13 fire impacts must settle their actual damage"
    );
    assert_eq!(
        b.visual_effects
            .iter()
            .filter(|(_, v)| v.kind == "dragon_fire_impact")
            .count(),
        3,
    );
}
#[test]
fn egg_two_castles_add_health_and_trigger_hatching() {
    let mut b = setup();
    let egg = cast(&mut b);
    for _ in 0..2 {
        b.enqueue(Box::new(
            crate::cards::five_cost_animal_strengthener::Castle {
                target: egg,
                amount: 200.,
                remaining: 5.,
                started: false,
            },
        ));
    }
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active.contains_key(&egg));
    assert!(b
        .active
        .values()
        .any(|s| s.unit_visual_name() == Some("孵化幼龙")));
}

#[test]
fn egg_castle_initial_health_precedes_same_tick_damage() {
    let mut b = setup();
    let egg = cast(&mut b);
    b.enqueue(Box::new(
        crate::cards::five_cost_animal_strengthener::Castle {
            target: egg,
            amount: 200.,
            remaining: 5.,
            started: false,
        },
    ));
    b.enqueue(Box::new(Hit {
        target: egg,
        amount: 400.,
    }));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&egg].unit().unwrap().dynamic.health, 121.);
}
#[test]
fn egg_cumulative_actual_damage_stops_regen_without_preventing_external_healing() {
    let mut b = setup();
    let egg = cast(&mut b);
    // Both damage and external healing use the real deferred Grade 2 path.
    b.enqueue(Box::new(Heal {
        target: egg,
        amount: 279.,
    }));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    for _ in 0..3 {
        b.enqueue(Box::new(Hit {
            target: egg,
            amount: 250.,
        }));
        b.enqueue(Box::new(Heal {
            target: egg,
            amount: 250.,
        }));
        for _ in 0..3 {
            b.advance(vec![], 1. / 60.);
        }
    }
    let hp = b.active[&egg].unit().unwrap().dynamic.health;
    for _ in 0..70 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&egg].unit().unwrap().dynamic.health, hp);
    b.enqueue(Box::new(Heal {
        target: egg,
        amount: 76.,
    }));
    for _ in 0..6 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b
        .active
        .values()
        .any(|s| s.unit_visual_name() == Some("孵化幼龙")));
}

#[test]
fn egg_exact_threshold_still_regenerates_but_further_damage_stops_it() {
    let mut b = setup();
    let egg = cast(&mut b);
    b.enqueue(Box::new(Heal {
        target: egg,
        amount: 279.,
    }));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    for amount in [200., 200., 343.6] {
        b.enqueue(Box::new(Hit {
            target: egg,
            amount,
        }));
        b.enqueue(Box::new(Heal {
            target: egg,
            amount,
        }));
        for _ in 0..3 {
            b.advance(vec![], 1. / 60.);
        }
    }
    for _ in 0..65 {
        b.advance(vec![], 1. / 60.);
    }
    assert!((b.active[&egg].unit().unwrap().dynamic.health - 624.).abs() < 1e-8);
    b.enqueue(Box::new(Hit {
        target: egg,
        amount: 1.,
    }));
    b.enqueue(Box::new(Heal {
        target: egg,
        amount: 1.,
    }));
    for _ in 0..65 {
        b.advance(vec![], 1. / 60.);
    }
    assert!((b.active[&egg].unit().unwrap().dynamic.health - 624.).abs() < 1e-8);
    assert_eq!(
        b.active[&egg].unit_visual_name(),
        Some("龙蛋（恢复停止）")
    );
}

#[test]
fn egg_damage_absorbed_by_ordinary_shield_does_not_count_as_hp_loss() {
    let mut b = setup();
    let egg = cast(&mut b);
    b.enqueue(Box::new(Shield {
        target: egg,
        amount: 1000.,
        started: false,
    }));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    b.enqueue(Box::new(Hit {
        target: egg,
        amount: 800.,
    }));
    for _ in 0..65 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&egg].unit().unwrap().dynamic.health, 345.);
    assert_eq!(b.active[&egg].unit_visual_name(), Some("龙蛋"));
}
