//! Moving weather cloud: movement target and damage lock are independent.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team,
    VisualEffect,
};
use crate::geometry::Point;
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "speed",
        "lifetime",
        "first_hit",
        "interval",
        "debuff_duration",
        "healing_multiplier",
        "max_strikes",
        "seed",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v >= 0.))
        && p["radius"] > 0.
        && p["speed"] > 0.
        && p["lifetime"] > 0.
        && p["interval"] > 0.
        && p["debuff_duration"] > 0.
        && p["healing_multiplier"] <= 1.
        && p["max_strikes"] >= 1.
        && p["max_strikes"].fract() == 0.
        && p["max_strikes"] <= 1000.
        && p["seed"].fract() == 0.
        && p["seed"] <= 9_007_199_254_740_991.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage").is_some_and(|x| x.is_finite() && *x >= 0.)
}
#[derive(Clone)]
struct Progress {
    position: Point,
    age: f64,
    next_hit: f64,
    strikes: u32,
    lock: Option<StateId>,
    debuffs: BTreeMap<StateId, f64>,
    rng: u64,
    initialized: bool,
}
pub struct Weather {
    ctx: CastContext,
    progress: Progress,
}
impl Weather {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        Some(Self {
            progress: Progress {
                position: ctx.target,
                age: 0.,
                next_hit: ctx.values["first_hit"],
                strikes: 0,
                lock: None,
                debuffs: BTreeMap::new(),
                rng: ctx.values["seed"] as u64,
                initialized: false,
            },
            ctx,
        })
    }
}
fn sample(rng: &mut u64, n: usize) -> usize {
    let n = n as u64;
    let threshold = n.wrapping_neg() % n;
    loop {
        *rng = rng.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = *rng;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^= x >> 31;
        if x >= threshold {
            return (x % n) as usize;
        }
    }
}
impl State for Weather {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        (self.progress.age < self.ctx.values["lifetime"]).then_some((
            self.progress.position,
            self.ctx.team,
            "weather_cloud",
        ))
    }
    fn area_visual(&self, _: &BattleView<'_>) -> Option<AreaVisual> {
        (self.progress.age < self.ctx.values["lifetime"]).then_some(AreaVisual {
            half_angle: None,
            center: self.progress.position,
            radius: self.ctx.values["radius"],
            progress: 0.,
            visual: "weather_area",
            health: None,
            max_health: None,
            source: None,
        })
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut next = self.progress.clone();
        let p = &self.ctx.values;
        let mut out = Outcome::default();
        if !next.initialized {
            next.rng ^= id.0.wrapping_mul(0x9e3779b97f4a7c15);
            next.initialized = true;
        }
        next.age += view.dt;
        if self.progress.age < p["lifetime"] {
            let candidates = crate::targeting::ranked_enemies(
                view,
                self.progress.position,
                self.ctx.team,
                f64::MAX,
                |_, _| true,
                |_| 0,
            );
            if let Some(target) = candidates
                .first()
                .and_then(|c| view.get(c.id))
                .and_then(|s| s.combat_target())
            {
                let delta = target.dynamic.position - self.progress.position;
                let d = delta.length();
                if d > 0. {
                    next.position = view
                        .battlefield_bounds()
                        .clamp(self.progress.position + delta * (d.min(p["speed"] * view.dt) / d));
                }
            }
            let nearby: Vec<_> = candidates
                .into_iter()
                .filter(|c| c.edge_distance <= p["radius"])
                .collect();
            if next
                .lock
                .is_some_and(|lock| !nearby.iter().any(|c| c.id == lock))
            {
                next.lock = None;
            }
            let mut struck = BTreeSet::new();
            while next.strikes < p["max_strikes"] as u32
                && next.next_hit <= p["lifetime"] + 1e-9
                && next.age + 1e-9 >= next.next_hit
            {
                if next.lock.is_none() && !nearby.is_empty() {
                    next.lock = Some(nearby[sample(&mut next.rng, nearby.len())].id);
                }
                if let Some(target) = next.lock {
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::Damage {
                            amount: p["damage"],
                            source: Some(self.ctx.source),
                        },
                    });
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::Register {
                            id: 0,
                            value: Modifier::GroupedHealingTaken {
                                group: "moving_cloud",
                                multiplier: p["healing_multiplier"],
                            },
                            control: false,
                        },
                    });
                    next.debuffs.insert(target, next.age + p["debuff_duration"]);
                    struck.insert(target);
                    if let Some(position) = view.get(target).and_then(|s| s.position()) {
                        out.visuals.push(VisualEffect {
                            id: 0,
                            kind: "random_lightning",
                            origin: position,
                            direction: Point { x: 0., y: 0. },
                            width: 0.,
                            tick: 0,
                            amount: 0.,
                        });
                    }
                }
                next.strikes += 1;
                next.next_hit += p["interval"];
            }
            let expired: Vec<_> = next
                .debuffs
                .iter()
                .filter_map(|(&target, &until)| {
                    (until <= next.age + 1e-9 && !struck.contains(&target)).then_some(target)
                })
                .collect();
            for target in expired {
                next.debuffs.remove(&target);
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::RemoveModifier { id: 0 },
                });
            }
        } else {
            let expired: Vec<_> = next
                .debuffs
                .iter()
                .filter_map(|(&target, &until)| (until <= next.age + 1e-9).then_some(target))
                .collect();
            for target in expired {
                next.debuffs.remove(&target);
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::RemoveModifier { id: 0 },
                });
            }
        }
        if next.age >= p["lifetime"] && next.debuffs.is_empty() {
            out.finish = true;
        } else {
            out.own_update = Some(Box::new(next));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<Progress>() {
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
