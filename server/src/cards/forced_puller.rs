//! Instant first-contact pull. All hits and control changes are deferred Outcomes.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    ["half_width", "startup", "speed", "root", "wizard_factor"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["wizard_factor"] <= 1.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage").is_some_and(|v| v.is_finite() && *v >= 0.)
}
#[derive(Clone)]
enum Phase {
    Hit,
    Waiting {
        target: StateId,
        origin: Point,
        remaining: f64,
    },
    Moving {
        target: StateId,
    },
    Rooted {
        target: StateId,
        remaining: f64,
    },
}
pub struct ForcedPuller {
    ctx: CastContext,
    phase: Phase,
}
impl ForcedPuller {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && values(&ctx.values)).then_some(Self {
            ctx,
            phase: Phase::Hit,
        })
    }
}
impl State for ForcedPuller {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome::default();
        match self.phase.clone() {
            Phase::Hit => {
                let Some(source) = view.get(self.ctx.source).and_then(|s| s.unit()) else {
                    out.finish = true;
                    return out;
                };
                let origin = self.ctx.origin.unwrap_or(source.dynamic.position);
                let facing = self.ctx.facing;
                let direction = Point {
                    x: facing.cos(),
                    y: facing.sin(),
                };
                let Some((target, _)) = view
                    .enemy_units_in_strip(
                        origin,
                        direction,
                        self.ctx.values["half_width"],
                        self.ctx.team,
                    )
                    .into_iter()
                    .next()
                else {
                    out.finish = true;
                    return out;
                };
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: self.ctx.values["damage"],
                        source: Some(self.ctx.source),
                    },
                });
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::InterruptRescue,
                });
                if view
                    .get(target)
                    .and_then(|s| s.unit())
                    .is_some_and(|u| !u.effective().control_immune)
                {
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::InterruptKnockback,
                    });
                    out.own_update = Some(Box::new(Phase::Waiting {
                        target,
                        origin,
                        remaining: self.ctx.values["startup"],
                    }));
                } else {
                    out.finish = true;
                }
            }
            Phase::Waiting {
                target,
                origin,
                remaining,
            } => {
                let remaining = remaining - view.dt;
                if remaining > 1e-9 {
                    out.own_update = Some(Box::new(Phase::Waiting {
                        target,
                        origin,
                        remaining,
                    }));
                } else if let Some(unit) = view
                    .get(target)
                    .filter(|s| !s.is_dead())
                    .and_then(|s| s.unit())
                    .filter(|u| u.dynamic.health > 0. && !u.effective().control_immune)
                {
                    let from = unit.dynamic.position;
                    let delta = from - origin;
                    let distance = delta.length();
                    let desired = if distance > 0. {
                        origin + delta * ((distance - unit.hit_radius).max(0.) / (2. * distance))
                    } else {
                        from
                    };
                    // The pull ends at its first legal boundary; duration must be
                    // based on the clipped path so the root begins on landing.
                    let bounds = if unit.kind == UnitKind::Player {
                        view.config().movement_bounds(unit.team)
                    } else {
                        view.battlefield_bounds()
                    };
                    let desired = crate::geometry::clip_displacement(from, desired, bounds);
                    let duration = (from.distance(desired) / self.ctx.values["speed"]).max(view.dt);
                    if let Some(movement) =
                        crate::movement::ForcedMove::new(target, from, desired, duration)
                    {
                        let movement = movement
                            .relative()
                            .with_source(self.ctx.owner, "forced_puller")
                            .with_parent(id);
                        let movement = if unit.kind == UnitKind::Player {
                            movement.within_own_half()
                        } else {
                            movement
                        };
                        out.spawn.push(Box::new(movement));
                        out.own_update = Some(Box::new(Phase::Moving { target }));
                    } else {
                        out.finish = true;
                    }
                } else {
                    out.finish = true;
                }
            }
            Phase::Moving { target } => {
                let moving = view.iter().any(|(_, state)| {
                    state
                        .as_any()
                        .downcast_ref::<crate::movement::ForcedMove>()
                        .is_some_and(|motion| {
                            motion.parent() == Some(id) && motion.target() == target
                        })
                });
                let completed = view.events().any(|event| {
                    matches!(event,
                    super::CardEvent::ForcedMovementCompleted { parent, target: hit }
                    if *parent == id && *hit == target)
                });
                if moving && !completed {
                    out.own_update = Some(Box::new(Phase::Moving { target }));
                } else if !completed {
                    // A superseding control or immunity cancelled this pull.
                    out.finish = true;
                } else if let Some(unit) = view
                    .get(target)
                    .filter(|s| !s.is_dead())
                    .and_then(|s| s.unit())
                    .filter(|u| u.dynamic.health > 0.)
                {
                    let duration = self.ctx.values["root"]
                        * if unit.kind == UnitKind::Player {
                            self.ctx.values["wizard_factor"]
                        } else {
                            1.
                        };
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::Register {
                            id: 0,
                            value: Modifier::BlockMove,
                            control: true,
                        },
                    });
                    out.own_update = Some(Box::new(Phase::Rooted {
                        target,
                        remaining: duration,
                    }));
                } else {
                    out.finish = true;
                }
            }
            Phase::Rooted { target, remaining } => {
                let remaining = remaining - view.dt;
                if remaining <= 1e-9 {
                    out.finish = true;
                } else {
                    out.own_update = Some(Box::new(Phase::Rooted { target, remaining }));
                }
            }
        }
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(phase) = update.downcast::<Phase>() {
            self.phase = *phase;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
