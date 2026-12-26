//! Attached shields; each effect owns its registrations until it expires.
use super::CastContext;
use crate::battle::{BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation};
use crate::geometry::circles_intersect;
use std::{any::Any, collections::BTreeMap};
// The measured decay curve has this many ordered checkpoints; the values and
// times themselves remain independently configurable.
const DECAY_CHECKPOINTS: usize = 16;
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    p.get("radius").is_some_and(|x| x.is_finite() && *x > 0.)
        && (0..DECAY_CHECKPOINTS).all(|i| {
            p.get(&format!("time{i}"))
                .is_some_and(|v| v.is_finite() && *v > 0.)
                && p.get(&format!("decay{i}"))
                    .is_some_and(|v| v.is_finite() && *v >= 0. && *v <= 100. && v.fract() == 0.)
        })
        && (1..DECAY_CHECKPOINTS).all(|i| {
            p[&format!("time{}", i - 1)] < p[&format!("time{i}")]
                && p[&format!("decay{}", i - 1)] <= p[&format!("decay{i}")]
        })
        && p.get(&format!("decay{}", DECAY_CHECKPOINTS - 1)) == Some(&100.)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("shield").is_some_and(|x| x.is_finite() && *x > 0.)
}
#[derive(Clone)]
struct Progress {
    started: bool,
    age: f64,
    index: usize,
    targets: Vec<StateId>,
}
pub struct ShieldEffect {
    ctx: CastContext,
    progress: Progress,
}
impl ShieldEffect {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        Some(Self {
            ctx,
            progress: Progress {
                started: false,
                age: 0.,
                index: 0,
                targets: vec![],
            },
        })
    }
}
impl State for ShieldEffect {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome::default();
        let mut next = self.progress.clone();
        if !next.started {
            next.started = true;
            for (id, s) in view.iter() {
                let Some(u) = s.unit() else { continue };
                if u.team == self.ctx.team
                    && !s.is_dead()
                    && u.dynamic.health > 0.
                    && circles_intersect(
                        self.ctx.target,
                        self.ctx.values["radius"],
                        u.dynamic.position,
                        u.hit_radius,
                    )
                {
                    next.targets.push(id);
                    out.operations.push(TargetOperation {
                        target: id,
                        operation: Modification::GrantShield {
                            amount: self.ctx.values["shield"],
                        },
                    });
                }
            }
        } else {
            next.age += view.dt;
            while next.index < DECAY_CHECKPOINTS
                && next.age + 1e-9 >= self.ctx.values[&format!("time{}", next.index)]
            {
                let i = next.index;
                next.index += 1;
                let percent = self.ctx.values[&format!("decay{i}")] as u32;
                for target in &next.targets {
                    out.operations.push(TargetOperation {
                        target: *target,
                        operation: Modification::DecayShield { percent },
                    });
                }
            }
            out.finish = next.index == DECAY_CHECKPOINTS;
        }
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
