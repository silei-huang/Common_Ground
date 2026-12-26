//! ResourcePainter's authority lives in States; mana projectiles survive their creator.
use super::CastContext;
use crate::attributes::{BaseAttributes, Modifiers};
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation, Unit,
    UnitDynamic, UnitKind, UNIT_GRADE,
};
use crate::geometry::{moving_circles_first_contact, Point};
use std::{any::Any, collections::BTreeMap};

pub fn valid_parameters(p: &BTreeMap<String, f64>) -> bool {
    [
        "first",
        "period",
        "orbit_time",
        "orbit_speed",
        "orbit_radius",
        "outward_time",
        "outward_speed",
        "tracking_speed",
        "turn_rate",
        "lifetime",
        "radius",
        "mana",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.0))
}
pub struct ResourcePainter {
    unit: Unit,
    context: CastContext,
    age: f64,
    next: f64,
}
impl ResourcePainter {
    pub fn new(context: CastContext) -> Option<Self> {
        let p = &context.values;
        if !valid_parameters(p) {
            return None;
        }
        let hp = *p.get("max_hp")?;
        if !hp.is_finite() || hp <= 0.0 {
            return None;
        }
        Some(Self {
            unit: Unit {
                base: BaseAttributes {
                    max_health: hp,
                    move_speed: 0.,
                    attack_speed: 1.,
                    attack_damage: 0.,
                    attack_range: 0.,
                },
                dynamic: UnitDynamic {
                    position: context.target,
                    facing: 0.,
                    health: hp,
                },
                modifiers: Modifiers::default(),
                team: context.team,
                kind: UnitKind::Companion,
                height: Height::Ground,
                hit_radius: p["radius"],
            },
            next: p["first"],
            context,
            age: 0.,
        })
    }
}
impl State for ResourcePainter {
    fn unit_visual_name(&self) -> Option<&'static str> {
        Some("resource_painter")
    }
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn collision_profile(
        &self,
        params: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        Some(crate::collision::Profile {
            radius: params.resource_painter_radius,
            placement_radius: None,
            separates: true,
            accepts_displacement: true,
            special_stationary: false,
        })
    }
    fn unit(&self) -> Option<&Unit> {
        Some(&self.unit)
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        Some(&mut self.unit)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.context)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let age = self.age + view.dt;
        let mut next = self.next;
        let mut spawn: Vec<Box<dyn State>> = vec![];
        if age + 1e-9 >= next {
            let target = view
                .iter()
                .filter_map(|(id, s)| {
                    let u = s.unit()?;
                    (s.player_identity().is_some()
                        && u.team == self.unit.team
                        && !s.is_dead()
                        && u.dynamic.health > 0.)
                        .then_some((id, u.dynamic.position.distance(self.unit.dynamic.position)))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
                .map(|p| p.0);
            let paid = next > self.context.values["first"] + 1e-9;
            spawn.push(Box::new(Emission {
                source: id,
                team: self.unit.team,
                position: self.unit.dynamic.position,
                target,
                values: self.context.values.clone(),
                damage: if paid {
                    (self.unit.base.max_health / 10.).ceil()
                } else {
                    0.
                },
            }));
            next += self.context.values["period"];
        }
        Outcome {
            own_update: Some(Box::new((age, next))),
            spawn,
            ..Default::default()
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, f64)>() {
            (self.age, self.next) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Emission {
    source: StateId,
    team: crate::battle::Team,
    position: Point,
    target: Option<StateId>,
    values: BTreeMap<String, f64>,
    damage: f64,
}
impl State for Emission {
    fn grade(&self) -> Grade {
        Grade(1)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        let operations = if self.damage > 0. {
            vec![TargetOperation {
                target: self.source,
                operation: Modification::HealthCost {
                    amount: self.damage,
                },
            }]
        } else {
            vec![]
        };
        let spawn = self
            .target
            .map(|target| {
                vec![Box::new(ManaOrb {
                    position: self.position,
                    origin: self.position,
                    target,
                    team: self.team,
                    age: 0.,
                    heading: Point { x: 1., y: 0. },
                    values: self.values.clone(),
                }) as Box<dyn State>]
            })
            .unwrap_or_default();
        Outcome {
            operations,
            spawn,
            finish: true,
            ..Default::default()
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
struct ManaOrb {
    position: Point,
    origin: Point,
    target: StateId,
    team: crate::battle::Team,
    age: f64,
    heading: Point,
    values: BTreeMap<String, f64>,
}
impl State for ManaOrb {
    fn grade(&self) -> Grade {
        Grade(1)
    }
    fn position(&self) -> Option<Point> {
        Some(self.position)
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        Some((self.position, self.team, "mana_orb"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(target) = view
            .get(self.target)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        };
        let age = self.age + view.dt;
        let p = &self.values;
        if age >= p["lifetime"] {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        }
        let mut heading = self.heading;
        let position = if age <= p["orbit_time"] {
            let angle = age * p["orbit_speed"];
            let radius = p["orbit_radius"] * (age / p["orbit_time"]);
            self.origin
                + Point {
                    x: angle.cos(),
                    y: angle.sin(),
                } * radius
        } else if age <= p["orbit_time"] + p["outward_time"] {
            let angle = p["orbit_time"] * p["orbit_speed"];
            heading = Point {
                x: angle.cos(),
                y: angle.sin(),
            };
            self.position + heading * (p["outward_speed"] * view.dt)
        } else {
            let d = target.dynamic.position - self.position;
            if let Some(desired) = d.normalized() {
                let cross = heading.x * desired.y - heading.y * desired.x;
                let dot = heading.x * desired.x + heading.y * desired.y;
                let turn = cross
                    .atan2(dot)
                    .clamp(-p["turn_rate"] * view.dt, p["turn_rate"] * view.dt);
                heading = Point {
                    x: heading.x * turn.cos() - heading.y * turn.sin(),
                    y: heading.x * turn.sin() + heading.y * turn.cos(),
                };
            }
            self.position + heading * (p["tracking_speed"] * view.dt)
        };
        let hit = age > p["orbit_time"] + p["outward_time"]
            && moving_circles_first_contact(
                self.position,
                position - self.position,
                target.dynamic.position,
                Point { x: 0., y: 0. },
                target.hit_radius,
            )
            .is_some();
        Outcome {
            own_update: Some(Box::new((position, age, heading))),
            operations: if hit {
                vec![TargetOperation {
                    target: self.target,
                    operation: Modification::AddManaNominalFeedback { amount: p["mana"] },
                }]
            } else {
                vec![]
            },
            finish: hit,
            ..Default::default()
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Point, f64, Point)>() {
            (self.position, self.age, self.heading) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
