//! Six independent orbiting/tracking States. The source does not own their lifecycle.
use super::CastContext;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team, UnitKind,
};
use crate::geometry::{moving_circles_first_contact, Point};
use std::{any::Any, collections::BTreeMap};

pub fn valid_parameters(p: &BTreeMap<String, f64>) -> bool {
    [
        "count",
        "radius",
        "angular_speed",
        "range",
        "speed",
        "turn_rate",
        "lifetime",
        "base_level",
        "base_damage",
        "growth_numerator",
        "growth_denominator",
    ]
    .into_iter()
    .all(|key| p.get(key).is_some_and(|v| v.is_finite() && *v >= 0.0))
        && p.get("phase").is_some_and(|v| v.is_finite())
        && p["count"] >= 1.0
        && p["count"] <= 128.0
        && p["count"].fract() == 0.0
        && p["radius"] > 0.0
        && p["speed"] > 0.0
        && p["turn_rate"] > 0.0
        && p["lifetime"] > 0.0
        && [
            "base_level",
            "base_damage",
            "growth_numerator",
            "growth_denominator",
        ]
        .iter()
        .all(|k| p[*k] >= 1.0 && p[*k].fract() == 0.0 && p[*k] <= u32::MAX as f64)
}
pub struct Birds(pub CastContext);
impl State for Birds {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(current) = view
            .get(self.0.source)
            .and_then(|s| s.position())
            .or(self.0.origin)
        else {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        };
        let center = super::source_position(&self.0, current);
        if !valid_parameters(&self.0.values) {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        }
        let p = &self.0.values;
        let Some(damage) = super::formulas::recursive_growth(
            p["base_level"] as u32,
            p["base_damage"] as u64,
            self.0.level,
            p["growth_numerator"] as u64,
            p["growth_denominator"] as u64,
        ) else {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        };
        let n = p["count"] as usize;
        let spawn = (0..n)
            .map(|i| {
                let phase = p["phase"] + std::f64::consts::TAU * i as f64 / n as f64;
                let position = center
                    + Point {
                        x: phase.cos(),
                        y: -phase.sin(),
                    } * p["radius"];
                let mut context = self.0.clone();
                context.values.insert("damage".into(), damage as f64);
                Box::new(Bird {
                    context,
                    position,
                    center,
                    heading: Point {
                        x: -phase.sin(),
                        y: -phase.cos(),
                    },
                    phase,
                    age: 0.,
                    target: None,
                }) as Box<dyn State>
            })
            .collect();
        Outcome {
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
#[derive(Clone)]
struct BirdUpdate {
    position: Point,
    center: Point,
    heading: Point,
    age: f64,
    target: Option<StateId>,
}
pub struct Bird {
    pub context: CastContext,
    pub position: Point,
    pub center: Point,
    pub heading: Point,
    pub phase: f64,
    pub age: f64,
    pub target: Option<StateId>,
}
impl State for Bird {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.context)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn position(&self) -> Option<Point> {
        Some(self.position)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((self.position, self.context.team, "bird"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let p = &self.context.values;
        let dt = view.dt;
        let remaining = p["lifetime"] - self.age;
        if !dt.is_finite() || dt <= 0. || remaining <= 0. {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        }
        let alive = dt.min(remaining);
        let expired = remaining <= dt + 1e-12;
        let mut target = self.target;
        if target.is_none() {
            target = crate::targeting::ranked_enemies(
                view,
                self.position,
                self.context.team,
                p["range"],
                |_, _| true,
                |kind| match kind {
                    UnitKind::Companion => 0,
                    UnitKind::Animal => 1,
                    UnitKind::Clone => 2,
                    UnitKind::Structure => 1,
                    UnitKind::Player => 3,
                },
            )
            .first()
            .map(|c| c.id);
        }
        let mut position = self.position;
        let mut center = self.center;
        let mut heading = self.heading;
        let age = self.age + alive;
        if let Some(id) = target {
            let Some(state) = view.get(id) else {
                return Outcome {
                    finish: true,
                    ..Default::default()
                };
            };
            let Some(unit) = state.combat_target() else {
                return Outcome {
                    finish: true,
                    ..Default::default()
                };
            };
            if state.is_dead() || unit.dynamic.health <= 0.0 || !state.tracking_target_available() {
                return Outcome {
                    finish: true,
                    ..Default::default()
                };
            }
            // Begin the configured continuous turn as soon as the target is locked.
            {
                let delta = unit.dynamic.position - position;
                let distance = delta.length();
                if let Some(desired) = delta.normalized() {
                    let current = heading.y.atan2(heading.x);
                    let wanted = desired.y.atan2(desired.x);
                    let turn = (wanted - current + std::f64::consts::PI)
                        .rem_euclid(std::f64::consts::TAU)
                        - std::f64::consts::PI;
                    let angle =
                        current + turn.clamp(-p["turn_rate"] * alive, p["turn_rate"] * alive);
                    heading = Point {
                        x: angle.cos(),
                        y: angle.sin(),
                    };
                }
                let movement = heading * (p["speed"] * alive).min(distance);
                if let Some(t) = moving_circles_first_contact(
                    position,
                    movement,
                    unit.dynamic.position,
                    Point { x: 0., y: 0. },
                    unit.hit_radius,
                ) {
                    if !expired || t < 1.0 - 1e-12 {
                        let mut out = Outcome {
                            finish: true,
                            ..Default::default()
                        };
                        if state.accepts_projectile_contact() {
                            out.operations.push(TargetOperation {
                                target: id,
                                operation: Modification::Damage {
                                    amount: super::invocation_damage(&self.context, p["damage"]),
                                    source: Some(self.context.source),
                                },
                            });
                        }
                        return out;
                    }
                }
                position = position + movement;
            }
        } else {
            let current = view
                .get(self.context.source)
                .and_then(|s| s.position())
                .unwrap_or(self.center);
            center = super::source_position(&self.context, current);
            let angle = self.phase + p["angular_speed"] * age;
            heading = Point {
                x: -angle.sin(),
                y: -angle.cos(),
            };
            position = center
                + Point {
                    x: angle.cos(),
                    y: -angle.sin(),
                } * p["radius"];
        }
        if expired {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        }
        Outcome {
            own_update: Some(Box::new(BirdUpdate {
                position,
                center,
                heading,
                age,
                target,
            })),
            ..Default::default()
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(u) = update.downcast::<BirdUpdate>() {
            self.position = u.position;
            self.center = u.center;
            self.heading = u.heading;
            self.age = u.age;
            self.target = u.target;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
