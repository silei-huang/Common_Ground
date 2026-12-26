//! Directional storm train and independently owned damage-over-time effects.
use super::CastContext;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use crate::geometry::{oriented_rect_circle_intersect, Point};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "speed",
        "width",
        "length",
        "dot_interval",
        "push_distance",
        "push_duration",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["initial_damage", "dot_damage"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v >= 0.))
}
#[derive(Clone)]
struct Progress {
    front: Point,
    distance: f64,
    hit: BTreeSet<StateId>,
}
pub struct StormCar {
    ctx: CastContext,
    direction: Point,
    progress: Progress,
}
impl StormCar {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let front = ctx.origin?;
        let direction = (ctx.target - front).normalized().unwrap_or(Point {
            x: ctx.facing.cos(),
            y: ctx.facing.sin(),
        });
        Some(Self {
            ctx,
            direction,
            progress: Progress {
                front,
                distance: 0.,
                hit: BTreeSet::new(),
            },
        })
    }
}
impl State for StormCar {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        Some((self.progress.front, self.ctx.team, "charged_truck"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let p = &self.ctx.values;
        let bounds = view.battlefield_bounds();
        let edge = |x: f64, d: f64, lo: f64, hi: f64| {
            if d > 1e-12 {
                (hi - x) / d
            } else if d < -1e-12 {
                (lo - x) / d
            } else {
                f64::INFINITY
            }
        };
        let origin = self.ctx.origin.unwrap_or(self.progress.front);
        let max_distance = edge(origin.x, self.direction.x, bounds.min.x, bounds.max.x)
            .min(edge(origin.y, self.direction.y, bounds.min.y, bounds.max.y))
            .max(0.)
            + p["length"];
        let travel = (p["speed"] * view.dt).min((max_distance - self.progress.distance).max(0.));
        let center = self.progress.front + self.direction * ((travel - p["length"]) * 0.5);
        let half = Point {
            x: (p["length"] + travel) * 0.5,
            y: p["width"] * 0.5,
        };
        let angle = self.direction.y.atan2(self.direction.x);
        let mut next = self.progress.clone();
        let mut out = Outcome::default();
        for (target, state) in view.iter() {
            let Some(unit) = state.combat_target() else {
                continue;
            };
            if state.is_dead()
                || unit.dynamic.health <= 0.
                || unit.team == self.ctx.team
                || next.hit.contains(&target)
                || view.protected_from(target, self.ctx.team, self.progress.front)
                || !oriented_rect_circle_intersect(
                    center,
                    half,
                    angle,
                    unit.dynamic.position,
                    unit.hit_radius,
                )
            {
                continue;
            }
            next.hit.insert(target);
            if matches!(unit.kind, UnitKind::Player | UnitKind::Clone) {
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: p["initial_damage"],
                        source: Some(self.ctx.source),
                    },
                });
            } else {
                out.spawn.push(Box::new(StormDot {
                    ctx: self.ctx.clone(),
                    target,
                    until: p["dot_interval"],
                }));
            }
            if !unit.effective().control_immune {
                let n = Point {
                    x: -self.direction.y,
                    y: self.direction.x,
                };
                let side = if (unit.dynamic.position - origin).dot(n) < 0. {
                    -1.
                } else {
                    1.
                };
                let from = unit.dynamic.position;
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::InterruptRescue,
                });
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::InterruptKnockback,
                });
                if let Some(m) = crate::movement::ForcedMove::new(
                    target,
                    from,
                    from + n * (side * p["push_distance"]),
                    p["push_duration"],
                ) {
                    let m = m.relative().with_source(self.ctx.owner, "charged_truck");
                    out.spawn.push(Box::new(if unit.kind == UnitKind::Player {
                        m.within_own_half()
                    } else {
                        m
                    }));
                }
            }
        }
        next.front = next.front + self.direction * travel;
        next.distance += travel;
        out.finish = next.distance + 1e-9 >= max_distance;
        out.own_update = Some(Box::new(next));
        out
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<Progress>() {
            self.progress = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct StormDot {
    ctx: CastContext,
    target: StateId,
    until: f64,
}
impl State for StormDot {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        let target = view.get(self.target)?;
        let unit = target.unit()?;
        if target.is_dead() || unit.dynamic.health <= 0. || unit.effective().invisible {
            return None;
        }
        Some(AreaVisual {
            half_angle: None,
            center: unit.dynamic.position,
            radius: unit.hit_radius + 2.,
            progress: 0.,
            visual: "storm_dot",
            health: None,
            max_health: None,
            source: None,
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        if view
            .get(self.target)
            .is_none_or(|s| s.is_dead() || s.unit().is_none_or(|u| u.dynamic.health <= 0.))
        {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let mut out = Outcome::default();
        let mut until = self.until - view.dt;
        while until <= 1e-9 {
            out.operations.push(TargetOperation {
                target: self.target,
                operation: Modification::Damage {
                    amount: self.ctx.values["dot_damage"],
                    source: Some(self.ctx.source),
                },
            });
            until += self.ctx.values["dot_interval"];
        }
        out.own_update = Some(Box::new(until));
        out
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<f64>() {
            self.until = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
