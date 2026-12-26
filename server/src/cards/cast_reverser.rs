//! Random wizard tracking and a source-owned, refreshable reverse-input status.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "speed",
        "duration_base",
        "duration_per_level",
        "bonus_multiplier",
        "lifetime",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage_cap")
        .is_some_and(|v| v.is_finite() && *v >= 0.)
}
pub struct Confusion {
    ctx: CastContext,
    position: Point,
    target: Option<StateId>,
    age: f64,
}
impl Confusion {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        Some(Self {
            position: ctx.origin?,
            ctx,
            target: None,
            age: 0.,
        })
    }
}
impl State for Confusion {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        Some((self.position, self.ctx.team, "cast_reverser"))
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let age = self.age + view.dt;
        if age >= self.ctx.values["lifetime"] {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let target = if let Some(target) = self.target {
            target
        } else {
            let candidates: Vec<_> = view
                .iter()
                .filter_map(|(id, state)| {
                    let unit = state.unit()?;
                    (state.player_identity().is_some()
                        && !state.is_dead()
                        && unit.dynamic.health > 0.
                        && unit.team != self.ctx.team
                        && !unit.effective().invisible
                        && !view.protected_from(id, self.ctx.team, self.position))
                    .then_some(id)
                })
                .collect();
            if candidates.is_empty() {
                return Outcome {
                    finish: true,
                    ..Outcome::default()
                };
            }
            let mut seed = id.0 ^ (self.ctx.owner as u64).wrapping_mul(0x9e3779b97f4a7c15);
            candidates[super::chain::pick(&mut seed, candidates.len())]
        };
        let Some(unit) = view
            .get(target)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let delta = unit.dynamic.position - self.position;
        let distance = delta.length();
        if distance <= self.ctx.values["speed"] * view.dt + unit.hit_radius {
            Outcome {
                finish: true,
                spawn: vec![Box::new(Status {
                    ctx: self.ctx.clone(),
                    target,
                    remaining: self.ctx.values["duration_base"]
                        + self.ctx.values["duration_per_level"] * f64::from(self.ctx.level),
                    started: false,
                })],
                ..Outcome::default()
            }
        } else {
            Outcome {
                own_update: Some(Box::new((
                    self.position + delta * (self.ctx.values["speed"] * view.dt / distance),
                    target,
                    age,
                ))),
                ..Outcome::default()
            }
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Point, StateId, f64)>() {
            (self.position, self.target, self.age) = (v.0, Some(v.1), v.2);
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Status {
    ctx: CastContext,
    target: StateId,
    remaining: f64,
    started: bool,
}
impl State for Status {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(unit) = view
            .get(self.target)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let newer = view.iter().any(|(other_id, state)| {
            other_id > id
                && state
                    .as_any()
                    .downcast_ref::<Status>()
                    .is_some_and(|other| {
                        other.target == self.target && other.ctx.source == self.ctx.source
                    })
        });
        if newer || (self.started && !unit.modifiers.has_control(id, 1)) {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let mut out = Outcome::default();
        if !self.started {
            if unit.effective().control_immune {
                return Outcome {
                    finish: true,
                    ..Outcome::default()
                };
            }
            if unit
                .modifiers
                .has_breakable_vulnerability_group("cast_reverser")
            {
                // Same source's previous instance will retire at this grade boundary.
                let predecessor = view.iter().any(|(other_id, state)| {
                    other_id < id
                        && state
                            .as_any()
                            .downcast_ref::<Status>()
                            .is_some_and(|other| {
                                other.target == self.target && other.ctx.source == self.ctx.source
                            })
                });
                if predecessor {
                    out.own_update = Some(Box::new((self.remaining, false)));
                    return out;
                }
                return Outcome {
                    finish: true,
                    ..Outcome::default()
                };
            }
            for (index, value) in [
                Modifier::BreakableVulnerability {
                    group: "cast_reverser",
                    cap: self.ctx.values["damage_cap"],
                    bonus_multiplier: self.ctx.values["bonus_multiplier"],
                    bonus_scale: self.ctx.damage_scale().unwrap_or(1.),
                    remove_source_on_hit: false,
                },
                Modifier::ReverseTargets,
            ]
            .into_iter()
            .enumerate()
            {
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation: Modification::Register {
                        id: index as u32,
                        value,
                        control: true,
                    },
                });
            }
        }
        let remaining = self.remaining - view.dt;
        out.finish = remaining <= 1e-9;
        if !out.finish {
            out.own_update = Some(Box::new((remaining, true)));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, bool)>() {
            (self.remaining, self.started) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
