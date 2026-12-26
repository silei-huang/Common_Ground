//! Fixed-point area impact with independent control durations per target.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    ["speed", "radius", "duration", "wizard_factor"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["wizard_factor"] <= 1.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage").is_some_and(|v| v.is_finite() && *v >= 0.)
}
#[derive(Clone)]
enum Phase {
    Flying(Point),
    Active(Vec<(StateId, f64)>),
}
pub struct Inflate {
    ctx: CastContext,
    phase: Phase,
}
impl Inflate {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let origin = ctx.origin?;
        Some(Self {
            ctx,
            phase: Phase::Flying(origin),
        })
    }
}
impl State for Inflate {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        if let Phase::Flying(pos) = self.phase {
            Some((pos, self.ctx.team, "inflate_projectile"))
        } else {
            None
        }
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome::default();
        match &self.phase {
            Phase::Flying(pos) => {
                let delta = self.ctx.target - *pos;
                let distance = delta.length();
                let step = self.ctx.values["speed"] * view.dt;
                if distance > step && distance > 0. {
                    out.own_update =
                        Some(Box::new(Phase::Flying(*pos + delta * (step / distance))));
                    return out;
                }
                let mut active = Vec::new();
                for target in crate::targeting::enemies_in_circle(
                    view,
                    self.ctx.target,
                    self.ctx.team,
                    self.ctx.values["radius"],
                    self.ctx.origin,
                    |_, _| true,
                ) {
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::Damage {
                            amount: self.ctx.values["damage"],
                            source: Some(self.ctx.source),
                        },
                    });
                    let Some(unit) = view.get(target).and_then(|s| s.combat_target()) else {
                        continue;
                    };
                    if unit.effective().control_immune {
                        continue;
                    }
                    let duration = self.ctx.values["duration"]
                        * if unit.kind == UnitKind::Player {
                            self.ctx.values["wizard_factor"]
                        } else {
                            1.
                        };
                    for (id, value) in [
                        (0, Modifier::BlockMove),
                        (1, Modifier::BlockCast),
                        (2, Modifier::BlockAttack),
                        (3, Modifier::BlockRescue),
                    ] {
                        out.operations.push(TargetOperation {
                            target,
                            operation: Modification::Register {
                                id,
                                value,
                                control: true,
                            },
                        });
                    }
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::InterruptRescue,
                    });
                    if unit.kind == UnitKind::Player {
                        out.operations.push(TargetOperation {
                            target,
                            operation: Modification::InterruptCast,
                        });
                        out.operations.push(TargetOperation {
                            target,
                            operation: Modification::TerminateMove,
                        });
                    }
                    out.spawn.push(Box::new(InflateVisual {
                        target,
                        remaining: duration,
                    }));
                    active.push((target, duration));
                }
                if active.is_empty() {
                    out.finish = true;
                } else {
                    out.own_update = Some(Box::new(Phase::Active(active)));
                }
            }
            Phase::Active(active) => {
                let mut next = Vec::new();
                for &(target, remaining) in active {
                    let remaining = remaining - view.dt;
                    if remaining <= 1e-9
                        || view.get(target).is_none_or(|s| {
                            s.is_dead() || s.unit().is_none_or(|u| u.dynamic.health <= 0.)
                        })
                    {
                        for id in 0..4 {
                            out.operations.push(TargetOperation {
                                target,
                                operation: Modification::RemoveModifier { id },
                            });
                        }
                    } else {
                        next.push((target, remaining));
                    }
                }
                if next.is_empty() {
                    out.finish = true;
                } else {
                    out.own_update = Some(Box::new(Phase::Active(next)));
                }
            }
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(p) = u.downcast::<Phase>() {
            self.phase = *p;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct InflateVisual {
    target: StateId,
    remaining: f64,
}
impl State for InflateVisual {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        let u = view.get(self.target)?.unit()?;
        Some(AreaVisual {
            half_angle: None,
            center: u.dynamic.position,
            radius: u.hit_radius + 3.,
            progress: 0.,
            visual: "inflate_control",
            health: None,
            max_health: None,
            source: None,
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let remaining = self.remaining - view.dt;
        if remaining <= 0.
            || view
                .get(self.target)
                .is_none_or(|s| s.is_dead() || s.unit().is_none_or(|u| u.dynamic.health <= 0.))
        {
            Outcome {
                finish: true,
                ..Outcome::default()
            }
        } else {
            Outcome {
                own_update: Some(Box::new(remaining)),
                ..Outcome::default()
            }
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<f64>() {
            self.remaining = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
