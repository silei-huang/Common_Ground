//! Independent attached attackers; each is scheduled and committed as a State.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, VisualEffect,
};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "attack_period",
        "immunity_base",
        "immunity_per_level",
        "summon_team_limit",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["summon_team_limit"].fract() == 0.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["health_bonus", "damage"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub struct ControlImmuneCarrot {
    ctx: CastContext,
    target: StateId,
    inherited: bool,
    started: bool,
    immunity_left: f64,
    attack_progress: f64,
}
impl ControlImmuneCarrot {
    pub(crate) fn attached_target(&self) -> StateId {
        self.target
    }
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && values(&ctx.values)).then(|| Self {
            target: ctx.source,
            immunity_left: ctx.values["immunity_base"]
                + ctx.values["immunity_per_level"] * ctx.level as f64,
            ctx,
            inherited: false,
            started: false,
            attack_progress: 0.,
        })
    }
    pub(crate) fn snapshot(view: &BattleView<'_>, source: StateId) -> Vec<CastContext> {
        view.iter()
            .filter_map(|(_, state)| {
                let b = state.as_any().downcast_ref::<Self>()?;
                (b.target == source && !b.inherited && b.started).then(|| b.ctx.clone())
            })
            .collect()
    }
    pub(crate) fn inherited(ctx: CastContext, target: StateId) -> Box<dyn State> {
        Box::new(Self {
            ctx,
            target,
            inherited: true,
            started: false,
            immunity_left: 0.,
            attack_progress: 0.,
        })
    }
}
impl State for ControlImmuneCarrot {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        (!self.inherited).then_some(&self.ctx)
    }
    fn summon_reservation(&self) -> usize {
        usize::from(!self.inherited)
    }
    fn is_basic_attack_effect(&self) -> bool {
        true
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(state) = view.get(self.target) else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let Some(unit) = state.unit() else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let mut out = Outcome::default();
        if !self.started && !self.inherited {
            out.operations.push(TargetOperation {
                target: self.target,
                operation: Modification::IncreaseMaxHealth {
                    amount: self.ctx.values["health_bonus"],
                },
            });
            out.operations.push(TargetOperation {
                target: self.target,
                operation: Modification::Register {
                    id: 0,
                    value: Modifier::ControlImmune,
                    control: false,
                },
            });
        }
        let immunity = (self.immunity_left - view.dt).max(0.);
        if self.immunity_left > 0. && immunity <= 0. && self.started && !self.inherited {
            out.operations.push(TargetOperation {
                target: self.target,
                operation: Modification::RemoveModifier { id: 0 },
            });
        }
        let mut progress = self.attack_progress;
        if !state.is_dead() && unit.dynamic.health > 0. && !unit.effective().block_attack {
            let target = crate::targeting::ranked_combat_targets(
                view,
                unit.dynamic.position,
                unit.team,
                unit.base.attack_range,
                |_, _| true,
                |_| 0,
            )
            .first()
            .map(|c| c.id);
            if let Some(target) = target {
                progress += view.dt
                    * crate::attack::effective_attack_rate(
                        unit.base.attack_speed,
                        unit.effective().attack_speed_multiplier,
                    );
                if progress + 1e-9 >= self.ctx.values["attack_period"] {
                    progress -= self.ctx.values["attack_period"];
                    if let Some(position) = view.get(target).and_then(|s| s.position()) {
                        let delta = position - unit.dynamic.position;
                        if let Some(direction) = delta.normalized() {
                            out.visuals.push(VisualEffect {
                                id: 0,
                                kind: "control_immune_carrot_attack",
                                origin: unit.dynamic.position,
                                direction,
                                width: 0.,
                                amount: delta.length(),
                                tick: 0,
                            });
                        }
                    }
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::Damage {
                            amount: self.ctx.values["damage"],
                            source: Some(self.target),
                        },
                    });
                }
            }
        }
        out.own_update = Some(Box::new((immunity, progress)));
        out
    }
    fn apply_update(&mut self, value: Box<dyn Any + Send>) {
        if let Ok(value) = value.downcast::<(f64, f64)>() {
            (self.immunity_left, self.attack_progress) = *value;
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
