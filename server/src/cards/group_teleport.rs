//! Side-along apparition.  All movement is committed through the shared
//! instantaneous displacement operation; the delayed State does not own casts.
use super::CastContext;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use crate::geometry::{constrain_cast, Point};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    ["range", "gather_radius", "delay"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("heal").is_some_and(|v| v.is_finite() && *v >= 0.)
}
#[derive(Clone)]
enum Phase {
    Gather,
    Waiting {
        remaining: f64,
        delta: Point,
        members: Vec<(StateId, Point)>,
    },
}
pub struct Apparition {
    ctx: CastContext,
    phase: Phase,
}
impl Apparition {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && values(&ctx.values) && ctx.origin.is_some()).then_some(Self {
            ctx,
            phase: Phase::Gather,
        })
    }
}
impl State for Apparition {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        match &self.phase {
            Phase::Gather => {
                let Some(source) = view.get(self.ctx.source).and_then(|s| s.unit()) else {
                    return Outcome {
                        finish: true,
                        ..Outcome::default()
                    };
                };
                if source.dynamic.health <= 0. {
                    return Outcome {
                        finish: true,
                        ..Outcome::default()
                    };
                }
                let origin = super::source_position(&self.ctx, source.dynamic.position);
                let bounds = if source.kind == UnitKind::Player {
                    view.config().movement_bounds(source.team)
                } else {
                    view.battlefield_bounds()
                };
                let anchor =
                    constrain_cast(origin, self.ctx.target, self.ctx.values["range"], bounds);
                let members = view
                    .iter()
                    .filter_map(|(id, s)| {
                        let u = s.unit()?;
                        (u.team == self.ctx.team
                            && !s.is_dead()
                            && u.dynamic.health > 0.
                            && s.permits_skill_displacement()
                            && origin.distance(u.dynamic.position)
                                <= self.ctx.values["gather_radius"] + 1e-9)
                            .then_some((id, u.dynamic.position))
                    })
                    .collect();
                let operations = if super::source_control_bound(&self.ctx)
                    && view
                        .get(self.ctx.source)
                        .is_some_and(|s| s.player_identity() == Some(self.ctx.owner))
                {
                    vec![TargetOperation {
                        target: self.ctx.source,
                        operation: Modification::GrantTemporaryApparition {
                            range: self.ctx.values["range"],
                        },
                    }]
                } else {
                    Vec::new()
                };
                Outcome {
                    operations,
                    own_update: Some(Box::new(Phase::Waiting {
                        remaining: self.ctx.values["delay"],
                        delta: anchor - origin,
                        members,
                    })),
                    ..Outcome::default()
                }
            }
            Phase::Waiting {
                remaining,
                delta,
                members,
            } => {
                let remaining = remaining - view.dt;
                if remaining > 1e-9 {
                    return Outcome {
                        own_update: Some(Box::new(Phase::Waiting {
                            remaining,
                            delta: *delta,
                            members: members.clone(),
                        })),
                        ..Outcome::default()
                    };
                }
                let mut out = Outcome {
                    finish: true,
                    ..Outcome::default()
                };
                if super::source_control_bound(&self.ctx)
                    && view
                        .get(self.ctx.source)
                        .is_some_and(|s| s.player_identity() == Some(self.ctx.owner))
                {
                    out.operations.push(TargetOperation {
                        target: self.ctx.source,
                        operation: Modification::RemoveTemporaryApparition,
                    });
                }
                // A zero-length group teleport must not snap participants back
                // to their earlier positions if they moved during the delay.
                if delta.length() <= 1e-12 {
                    return out;
                }
                for &(id, original) in members {
                    let Some(state) = view.get(id) else {
                        continue;
                    };
                    let Some(unit) = state.unit() else {
                        continue;
                    };
                    if state.is_dead()
                        || unit.dynamic.health <= 0.
                        || !state.permits_skill_displacement()
                    {
                        continue;
                    }
                    let bounds = if unit.kind == UnitKind::Player {
                        view.config().movement_bounds(unit.team)
                    } else {
                        view.battlefield_bounds()
                    };
                    let destination = bounds.clamp(original + *delta);
                    if destination.distance(unit.dynamic.position) <= 1e-12 {
                        continue;
                    }
                    out.operations.push(TargetOperation {
                        target: id,
                        operation: Modification::InstantDisplacement {
                            to: destination,
                            own_half: true,
                            propagate_owner_move: false,
                        },
                    });
                    out.operations.push(TargetOperation {
                        target: id,
                        operation: Modification::Heal {
                            amount: self.ctx.values["heal"],
                            source: Some(self.ctx.source),
                        },
                    });
                }
                out
            }
        }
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
