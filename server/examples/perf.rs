#![allow(dead_code)]
#[path = "../src/attack.rs"]
mod attack;
#[path = "../src/attributes.rs"]
mod attributes;
#[path = "../src/auto_target.rs"]
mod auto_target;
#[path = "../src/battle.rs"]
mod battle;
#[path = "../src/cards/mod.rs"]
mod cards;
#[path = "../src/collision.rs"]
mod collision;
#[path = "../src/geometry.rs"]
mod geometry;
#[path = "../src/movement.rs"]
mod movement;
#[path = "../src/player.rs"]
mod player;
#[path = "../src/projectile.rs"]
mod projectile;
#[path = "../src/targeting.rs"]
mod targeting;
use attributes::{BaseAttributes, Modifiers};
use battle::{
    Battle, BattleConfig, BattleView, Grade, Height, Outcome, State, StateId, Team, Unit,
    UnitDynamic, UNIT_GRADE,
};
use geometry::Point;
use projectile::{HitPolicy, Interception, Movement, Projectile};
use std::{any::Any, collections::BTreeSet, time::Instant};
struct Dummy {
    unit: Option<Unit>,
    grade: Grade,
    churn: bool,
}
struct Effect {
    target: StateId,
}
impl State for Effect {
    fn grade(&self) -> Grade {
        Grade(3)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        use battle::{Modification, TargetOperation};
        Outcome {
            operations: vec![
                TargetOperation {
                    target: self.target,
                    operation: Modification::Damage {
                        amount: 0.01,
                        source: None,
                    },
                },
                TargetOperation {
                    target: self.target,
                    operation: Modification::Heal {
                        amount: 0.01,
                        source: None,
                    },
                },
                TargetOperation {
                    target: self.target,
                    operation: Modification::Register {
                        id: 1,
                        value: attributes::Modifier::MoveSpeed(0.9),
                        control: false,
                    },
                },
            ],
            spawn: vec![Box::new(Effect {
                target: self.target,
            })],
            finish: true,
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
impl State for Dummy {
    fn grade(&self) -> Grade {
        self.grade
    }
    fn unit(&self) -> Option<&Unit> {
        self.unit.as_ref()
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        self.unit.as_mut()
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        let mut o = Outcome::default();
        if self.churn {
            o.finish = true;
            o.spawn.push(Box::new(Dummy {
                unit: None,
                grade: self.grade,
                churn: true,
            }));
        }
        o
    }
    fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
fn make(kind: &str, n: usize) -> Battle {
    let mut b = Battle::new(BattleConfig::default());
    if kind == "mixed" {
        for i in 0..n {
            let unit = Unit {
                base: BaseAttributes {
                    max_health: 100.,
                    move_speed: 35.,
                    attack_speed: 1.,
                    attack_damage: 10.,
                    attack_range: 50.,
                },
                dynamic: UnitDynamic {
                    position: Point {
                        x: 300. + i as f64,
                        y: 0.,
                    },
                    facing: 0.,
                    health: 100.,
                },
                modifiers: Modifiers::default(),
                team: Team::A,
                kind: battle::UnitKind::Animal,
                height: Height::Ground,
                hit_radius: 5.,
            };
            let target = b.insert_initial(Box::new(Dummy {
                unit: Some(unit),
                grade: UNIT_GRADE,
                churn: false,
            }));
            b.insert_initial(Box::new(Effect { target }));
            let shot = Projectile {
                visual: "projectile",
                position: Point {
                    x: 1000. + i as f64 * 10.,
                    y: 1000.,
                },
                team: if i % 2 == 0 { Team::A } else { Team::B },
                source: None,
                speed: 0.01,
                movement: Movement::Direction(Point { x: 1., y: 0. }),
                hit: HitPolicy::None,
                damage: 1.,
                attack_bonus: 0.,
                basic_attack: true,
                primary_attack: false,
                interception: Interception::NormalAttack,
                intercept_radius: 1.,
                unit_radius: 0.,
                remaining: 10000.,
                grade: Grade(2),
                arrival_effect: None,
                already_hit: BTreeSet::new(),
            };
            b.insert_initial(Box::new(shot));
        }
        return b;
    }
    for i in 0..n {
        match kind {
            "units" => {
                let unit = Unit {
                    base: BaseAttributes {
                        max_health: 100.,
                        move_speed: 35.,
                        attack_speed: 1.,
                        attack_damage: 10.,
                        attack_range: 50.,
                    },
                    dynamic: UnitDynamic {
                        position: Point {
                            x: 300. + i as f64,
                            y: 0.,
                        },
                        facing: 0.,
                        health: 100.,
                    },
                    modifiers: Modifiers::default(),
                    team: if i % 2 == 0 { Team::A } else { Team::B },
                    kind: battle::UnitKind::Animal,
                    height: Height::Ground,
                    hit_radius: 5.,
                };
                b.insert_initial(Box::new(Dummy {
                    unit: Some(unit),
                    grade: UNIT_GRADE,
                    churn: false,
                }));
            }
            "states" | "churn" => {
                b.insert_initial(Box::new(Dummy {
                    unit: None,
                    grade: Grade(1),
                    churn: kind == "churn",
                }));
            }
            _ => {
                let team = if kind == "same" || i % 2 == 0 {
                    Team::A
                } else {
                    Team::B
                };
                let shot = Projectile {
                    visual: "projectile",
                    position: Point {
                        x: if kind == "collision" {
                            1000.
                        } else {
                            1000. + (i as f64) * 10.
                        },
                        y: 1000.,
                    },
                    team,
                    source: None,
                    speed: 0.01,
                    movement: Movement::Direction(Point { x: 1., y: 0. }),
                    hit: HitPolicy::None,
                    damage: 1.,
                    attack_bonus: 0.,
                    basic_attack: true,
                    primary_attack: false,
                    interception: if kind == "noncancel" {
                        Interception::None
                    } else {
                        Interception::NormalAttack
                    },
                    intercept_radius: 1.,
                    unit_radius: 0.,
                    remaining: 10000.,
                    grade: Grade(2),
                    arrival_effect: None,
                    already_hit: BTreeSet::new(),
                };
                b.insert_initial(Box::new(shot));
            }
        }
    }
    b
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let kind = args.get(1).map(String::as_str).unwrap_or("states");
    let n: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let count: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(300);
    let mut b = make(kind, n);
    if kind != "collision" {
        for _ in 0..30 {
            b.advance_inputs(vec![], 1. / 60.);
        }
    }
    let mut samples = Vec::with_capacity(count);
    let all = Instant::now();
    for _ in 0..count {
        if kind == "collision" {
            b = make(kind, n);
        }
        let now = Instant::now();
        b.advance_inputs(vec![], 1. / 60.);
        std::hint::black_box(b.snapshot());
        samples.push(now.elapsed().as_secs_f64() * 1000.);
    }
    let seconds = all.elapsed().as_secs_f64();
    samples.sort_by(|a, b| a.total_cmp(b));
    let p = |q: f64| samples[((count - 1) as f64 * q).round() as usize];
    println!(
        "{kind},{n},{count},{:.6},{:.6},{:.6},{:.6},{:.6},{},{:.1}",
        samples.iter().sum::<f64>() / count as f64,
        p(0.5),
        p(0.95),
        p(0.99),
        samples[count - 1],
        samples.iter().filter(|v| **v > 1000. / 60.).count(),
        count as f64 / seconds
    );
}
