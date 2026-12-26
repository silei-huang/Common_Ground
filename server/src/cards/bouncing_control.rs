//! A per-target control owned by its own State; damage removes that source.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    super::chain::valid(p)
        && ["duration", "wizard_factor", "slow", "bonus_multiplier"]
            .iter()
            .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["wizard_factor"] <= 1.
        && p["slow"] <= 1.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage_cap")
        .is_some_and(|v| v.is_finite() && *v >= 0.)
}
pub struct Control {
    ctx: CastContext,
    target: StateId,
    remaining: f64,
    started: bool,
}
impl Control {
    pub fn new(ctx: CastContext, target: StateId) -> Self {
        Self {
            remaining: ctx.values["duration"],
            ctx,
            target,
            started: false,
        }
    }
}
impl State for Control {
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
        if self.started && !unit.modifiers.has_control(id, 0) {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let mut out = Outcome::default();
        let mut remaining = self.remaining;
        if !self.started {
            if unit.effective().control_immune
                || unit
                    .modifiers
                    .has_breakable_vulnerability_group("bouncing_control")
            {
                return Outcome {
                    finish: true,
                    ..Outcome::default()
                };
            }
            let player = matches!(unit.kind, UnitKind::Player | UnitKind::Clone);
            if player {
                remaining *= self.ctx.values["wizard_factor"];
            }
            let mut effects = vec![
                Modifier::BreakableVulnerability {
                    group: "bouncing_control",
                    cap: self.ctx.values["damage_cap"],
                    bonus_multiplier: self.ctx.values["bonus_multiplier"],
                    bonus_scale: self.ctx.damage_scale().unwrap_or(1.),
                    remove_source_on_hit: true,
                },
                Modifier::MoveSpeed(self.ctx.values["slow"]),
            ];
            if !player {
                effects.extend([
                    Modifier::BlockMove,
                    Modifier::BlockCast,
                    Modifier::BlockAttack,
                    Modifier::BlockRescue,
                ]);
            }
            for (i, value) in effects.into_iter().enumerate() {
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation: Modification::Register {
                        id: i as u32,
                        value,
                        control: true,
                    },
                });
            }
            if !player {
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation: Modification::InterruptCast,
                });
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation: Modification::InterruptRescue,
                });
            }
        }
        remaining -= view.dt;
        out.finish = remaining <= 1e-9;
        if !out.finish {
            out.own_update = Some(Box::new(remaining));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<f64>() {
            self.remaining = *v;
            self.started = true;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
