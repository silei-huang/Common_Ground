//! Seeded, independent lightning strikes and source-scoped anti-heal refresh.
use super::{CardEvent, CastContext};
use crate::attributes::Modifier;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team, VisualEffect,
};
use crate::geometry::Point;
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

pub fn valid_parameters(p: &BTreeMap<String, f64>) -> bool {
    [
        "first_hit",
        "debuff_duration",
        "healing_multiplier",
        "seed",
        "visual_delay",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v >= 0.))
        && p["first_hit"] > 0.
        && p["debuff_duration"] > 0.
        && p["healing_multiplier"] <= 1.
        && p["seed"].fract() == 0.
        && p["seed"] <= 9007199254740991.
        && (1..=14).all(|i| {
            p.get(&format!("interval{i}"))
                .is_some_and(|v| v.is_finite() && *v > 0.)
        })
}
#[derive(Clone)]
struct Progress {
    age: f64,
    next: f64,
    strikes: u8,
    kills: u8,
    rng: u64,
    initialized: bool,
    debuffs: BTreeMap<StateId, f64>,
    credited: BTreeSet<StateId>,
}
pub struct Lightning {
    context: CastContext,
    progress: Progress,
}
impl Lightning {
    pub fn new(context: CastContext) -> Option<Self> {
        if !valid_parameters(&context.values)
            || !(0..=5).all(|i| {
                context
                    .values
                    .get(&format!("damage{i}"))
                    .is_some_and(|v| v.is_finite() && *v >= 0.)
            })
        {
            return None;
        }
        let next = context.values["first_hit"];
        let seed = context.values["seed"] as u64;
        Some(Self {
            context,
            progress: Progress {
                age: 0.,
                next,
                strikes: 0,
                kills: 0,
                rng: seed,
                initialized: false,
                debuffs: BTreeMap::new(),
                credited: BTreeSet::new(),
            },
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
impl State for Lightning {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.context)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        if self.progress.strikes < 15
            && self.progress.age + 1e-9 >= self.context.values["visual_delay"]
        {
            self.context
                .origin
                .map(|p| (p, self.context.team, "storm_cloud"))
        } else {
            None
        }
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let p = &self.context.values;
        let mut next = self.progress.clone();
        let first_frame = !next.initialized;
        if !next.initialized {
            next.rng ^= id.0.wrapping_mul(0x9e3779b97f4a7c15);
            next.initialized = true;
        }
        // A revived player keeps the same StateId. Re-arm attribution only
        // after that state is alive again; removed states remain credited.
        next.credited.retain(|target| {
            view.get(*target)
                .is_none_or(|s| s.is_dead() || s.unit().is_none_or(|u| u.dynamic.health <= 0.))
        });
        // A same-grade heal may undo a lethal transition before another source
        // deals the final blow. Credit only the last lethal transition per target.
        let mut last_lethal = BTreeMap::new();
        for event in view.events() {
            if let CardEvent::DamageResolved {
                emitter,
                target,
                before,
                after,
                credit_eligible,
                ..
            } = event
            {
                if *before > 0. && *after <= 0. {
                    last_lethal.insert(*target, (*emitter, *credit_eligible));
                }
            }
        }
        for (target, (emitter, credit_eligible)) in last_lethal {
            if credit_eligible
                && emitter == id
                && view
                    .get(target)
                    .is_none_or(|s| s.is_dead() || s.unit().is_some_and(|u| u.dynamic.health <= 0.))
                && next.credited.insert(target)
            {
                next.kills = (next.kills + 1).min(5);
            }
        }
        next.age += view.dt;
        let mut out = Outcome::default();
        if first_frame {
            if let Some(origin) = self.context.origin {
                out.visuals.push(VisualEffect {
                    id: 0,
                    kind: "storm_start",
                    origin,
                    direction: Point { x: 0., y: 0. },
                    width: 0.,
                    tick: 0,
                    amount: 0.,
                });
            }
        }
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
        if next.strikes < 15 && next.age + 1e-9 >= next.next {
            let mut candidates: Vec<_> = view
                .iter()
                .filter_map(|(other, s)| {
                    let u = s.combat_target()?;
                    (u.team != self.context.team
                        && !s.is_dead()
                        && u.dynamic.health > 0.
                        && self.context.origin.is_none_or(|origin| {
                            !view.protected_from(other, self.context.team, origin)
                        })
                        && s.can_be_auto_target()
                        && !u.effective().invisible)
                        .then_some((other, u.dynamic.position))
                })
                .collect();
            if next.kills < 5 && !candidates.is_empty() {
                let i = sample(&mut next.rng, candidates.len());
                candidates = vec![candidates[i]];
            }
            if candidates.is_empty() {
                if let Some(origin) = self.context.origin {
                    out.visuals.push(VisualEffect {
                        id: 0,
                        kind: "lightning_miss",
                        origin,
                        direction: Point { x: 0., y: 0. },
                        width: 0.,
                        tick: 0,
                        amount: next.kills as f64,
                    });
                }
            }
            let amount = p[&format!("damage{}", next.kills)];
            for (target, position) in candidates {
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount,
                        source: Some(self.context.source),
                    },
                });
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Register {
                        id: 0,
                        value: Modifier::LightningHealingTaken(p["healing_multiplier"]),
                        control: false,
                    },
                });
                next.debuffs.insert(target, next.age + p["debuff_duration"]);
                out.visuals.push(VisualEffect {
                    id: 0,
                    kind: "random_lightning",
                    origin: position,
                    direction: Point { x: 0., y: 0. },
                    width: 0.,
                    tick: 0,
                    amount: next.kills as f64,
                });
            }
            next.strikes += 1;
            if next.strikes < 15 {
                next.next += p[&format!("interval{}", next.strikes)];
            }
        }
        out.finish = next.strikes >= 15 && next.debuffs.is_empty();
        out.own_update = Some(Box::new(next));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<Progress>() {
            self.progress = *v
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
#[path = "lightning/tests/tests.rs"]
mod tests;
