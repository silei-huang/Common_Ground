//! Two independently controlled statues, sharing one accepted summon batch.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    super::troll::valid(p)
        && [
            "formation_offset",
            "taunt_radius",
            "taunt_duration",
            "protection_multiplier",
        ]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["protection_multiplier"] <= 1.
}
pub struct Stone(CastContext);
impl Stone {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && super::troll::values(&ctx.values)).then_some(Self(ctx))
    }
}
impl State for Stone {
    fn five_cost_animal_strengthener_unit_batch(&self) -> bool {
        true
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn summon_reservation(&self) -> usize {
        2
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let origin = self.0.origin.unwrap_or(self.0.target);
        let d = (self.0.target - origin).normalized().unwrap_or(Point {
            x: self.0.facing.cos(),
            y: self.0.facing.sin(),
        });
        let n = Point { x: -d.y, y: d.x } * self.0.values["formation_offset"];
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        for offset in [n, n * -1.] {
            let mut ctx = self.0.clone();
            ctx.target = view.battlefield_bounds().clamp(ctx.target + offset);
            if let Some(unit) = super::troll::Troll::new(ctx) {
                out.spawn.push(Box::new(unit));
            }
        }
        out
    }
    fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

pub struct Taunt {
    pub source: StateId,
    pub radius: f64,
    pub remaining: f64,
    pub started: bool,
}
impl State for Taunt {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(source) = view
            .get(self.source)
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let mut out = Outcome::default();
        if !self.started {
            for (target, state) in view.iter() {
                let Some(unit) = state.unit() else { continue };
                if state.is_dead()
                    || unit.dynamic.health <= 0.
                    || unit.team == source.team
                    || unit.effective().control_immune
                    || unit.dynamic.position.distance(source.dynamic.position) > self.radius
                {
                    continue;
                }
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Register {
                        id: 0,
                        value: Modifier::ForcedAttackTarget(self.source),
                        control: true,
                    },
                });
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Register {
                        id: 1,
                        value: Modifier::BlockCast,
                        control: true,
                    },
                });
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::InterruptCast,
                });
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::InterruptRescue,
                });
            }
        }
        let remaining = self.remaining - view.dt;
        out.finish = remaining <= 1e-9;
        if !out.finish {
            out.own_update = Some(Box::new(remaining));
        }
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(v) = update.downcast::<f64>() {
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
