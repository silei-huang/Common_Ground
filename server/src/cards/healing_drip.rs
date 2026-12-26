//! A caster-bound healing channel, using the common damage/heal commit path.
use super::CastContext;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    ["range", "duration", "interval"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p.get("selection_radius")
            .is_none_or(|v| v.is_finite() && *v >= 0.)
        && p.get("player_multiplier")
            .is_some_and(|v| v.is_finite() && *v >= 0.)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("heal").is_some_and(|v| v.is_finite() && *v >= 0.)
}
#[derive(Clone)]
struct Progress {
    age: f64,
    pulses: u8,
}
pub struct HealChannel {
    ctx: CastContext,
    progress: Progress,
}
impl HealChannel {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if ctx.target_unit.is_none() || !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        Some(Self {
            ctx,
            progress: Progress { age: 0., pulses: 0 },
        })
    }
}
impl State for HealChannel {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        let u = view.get(self.ctx.target_unit?)?.unit()?;
        Some(AreaVisual {
            half_angle: None,
            source: view
                .get(self.ctx.source)
                .and_then(|s| s.unit())
                .map(|u| super::source_position(&self.ctx, u.dynamic.position)),
            health: None,
            max_health: None,
            center: u.dynamic.position,
            radius: u.hit_radius,
            progress: 0.,
            visual: "healing_drip",
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(source) = view.get(self.ctx.source) else {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        };
        let Some(from) = source.unit() else {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        };
        let Some(id) = self.ctx.target_unit else {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        };
        let Some(target) = view.get(id) else {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        };
        let Some(to) = target.unit() else {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        };
        let control_bound = super::source_control_bound(&self.ctx);
        let knocked = control_bound
            && !from.effective().control_immune
            && view.iter().any(|(_, state)| {
                state
                    .as_any()
                    .downcast_ref::<crate::movement::ForcedMove>()
                    .is_some_and(|movement| movement.target() == self.ctx.source)
            });
        if source.is_dead()
            || target.is_dead()
            || from.dynamic.health <= 0.
            || to.dynamic.health <= 0.
            || (control_bound && from.effective().block_cast)
            || knocked
            || to.team != self.ctx.team
            || super::source_position(&self.ctx, from.dynamic.position)
                .distance(to.dynamic.position)
                - from.hit_radius
                - to.hit_radius
                > self.ctx.values["range"]
        {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        }
        let mut next = self.progress.clone();
        next.age += view.dt;
        let mut out = Outcome::default();
        while next.pulses < 8 && next.age + 1e-9 >= next.pulses as f64 * self.ctx.values["interval"]
        {
            next.pulses += 1;
            let amount = self.ctx.values["heal"]
                * if to.kind == UnitKind::Player {
                    self.ctx.values["player_multiplier"]
                } else {
                    1.
                };
            out.operations.push(TargetOperation {
                target: id,
                operation: Modification::Heal {
                    amount,
                    source: Some(self.ctx.source),
                },
            });
        }
        out.finish = next.age + 1e-9 >= self.ctx.values["duration"];
        out.own_update = Some(Box::new(next));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(p) = u.downcast::<Progress>() {
            self.progress = *p
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
