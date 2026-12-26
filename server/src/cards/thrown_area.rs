//! Thrown effects retain their own flight and pulse timeline; Battle commits all outcomes.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team,
};
use crate::geometry::{circles_intersect, Point};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    p.get("reveal_seconds")
        .is_none_or(|x| x.is_finite() && *x >= 0.)
        && ["speed", "radius"]
            .iter()
            .all(|k| p.get(*k).is_some_and(|x| x.is_finite() && *x > 0.))
        && p.get("duration").is_some_and(|x| x.is_finite() && *x > 0.)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["first", "later"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|x| x.is_finite() && *x >= 0.))
        && p.get("pulses").is_some_and(|x| {
            (*x == 3. || *x == 7. || *x == 8.)
                && (0..*x as usize).all(|i| {
                    p.get(&format!("time{i}"))
                        .is_some_and(|v| v.is_finite() && *v >= 0.)
                })
                && p.get("time0") == Some(&0.)
                && (1..*x as usize).all(|i| p[&format!("time{}", i - 1)] <= p[&format!("time{i}")])
                && p.get("duration")
                    .is_some_and(|duration| p[&format!("time{}", *x as usize - 1)] <= *duration)
        })
}
#[derive(Clone)]
struct Progress {
    age: f64,
    emitted: usize,
}
pub struct ThrownArea {
    context: CastContext,
    start: Point,
    travel: f64,
    progress: Progress,
}
impl ThrownArea {
    pub fn new(context: CastContext) -> Option<Self> {
        if !valid(&context.values) || !values(&context.values) {
            return None;
        }
        let start = context.origin?;
        let travel = start.distance(context.target) / context.values["speed"];
        if !travel.is_finite() {
            return None;
        }
        Some(Self {
            context,
            start,
            travel,
            progress: Progress {
                age: 0.,
                emitted: 0,
            },
        })
    }
    fn is_firework(&self) -> bool {
        self.context.effect_id == "explosive_firework"
    }
    fn is_mist(&self) -> bool {
        self.context.effect_id == "hiding_fog"
    }
}
impl State for ThrownArea {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.context)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        if self.progress.age >= self.travel {
            return None;
        }
        let t = if self.travel > 0. {
            self.progress.age / self.travel
        } else {
            1.
        };
        Some((
            self.start + (self.context.target - self.start) * t,
            self.context.team,
            if self.is_firework() {
                "explosive_firework"
            } else if self.is_mist() {
                "hiding_fog"
            } else {
                "area_heal"
            },
        ))
    }
    fn area_visual(&self, _: &BattleView<'_>) -> Option<AreaVisual> {
        (self.progress.age >= self.travel).then_some(AreaVisual {
            half_angle: None,
            source: None,
            health: None,
            max_health: None,
            center: self.context.target,
            radius: self.context.values["radius"],
            progress: 0.,
            visual: if self.is_firework() {
                "firework_area"
            } else if self.is_mist() {
                "mist_area"
            } else {
                "essence_area"
            },
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome::default();
        let mut next = self.progress.clone();
        next.age += view.dt;
        if self.is_mist() && next.age + 1e-9 >= self.travel {
            let inside = |unit: &crate::battle::Unit| {
                circles_intersect(
                    self.context.target,
                    self.context.values["radius"],
                    unit.dynamic.position,
                    unit.hit_radius,
                )
            };
            let a = view.iter().any(|(_, s)| {
                !s.is_dead()
                    && s.unit()
                        .is_some_and(|u| u.dynamic.health > 0. && u.team == Team::A && inside(u))
            });
            let b = view.iter().any(|(_, s)| {
                !s.is_dead()
                    && s.unit()
                        .is_some_and(|u| u.dynamic.health > 0. && u.team == Team::B && inside(u))
            });
            for (id, state) in view.iter() {
                let Some(unit) = state.unit() else { continue };
                let invisible =
                    !state.is_dead() && unit.dynamic.health > 0. && inside(unit) && (a ^ b);
                out.operations.push(TargetOperation {
                    target: id,
                    operation: if invisible {
                        Modification::Register {
                            id: 0,
                            value: Modifier::MistInvisible,
                            control: false,
                        }
                    } else {
                        Modification::RemoveModifier { id: 0 }
                    },
                });
            }
        }
        while next.emitted < (self.context.values["pulses"] as usize)
            && next.age + 1e-9
                >= self.travel + self.context.values[&format!("time{}", next.emitted)]
        {
            let index = next.emitted;
            next.emitted += 1;
            let amount = if self.is_firework() {
                if index == 7 {
                    self.context.values["later"]
                } else {
                    self.context.values["first"]
                }
            } else if index == 0 {
                self.context.values["first"]
            } else {
                self.context.values["later"]
            };
            if self.is_firework() {
                for target in crate::targeting::enemies_in_circle(
                    view,
                    self.context.target,
                    self.context.team,
                    self.context.values["radius"],
                    self.context.origin,
                    |_, _| true,
                ) {
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::Damage {
                            amount,
                            source: Some(self.context.source),
                        },
                    });
                }
                continue;
            }
            for (id, state) in view.iter() {
                let Some(unit) = state.unit() else { continue };
                let eligible = if self.is_mist() {
                    true
                } else {
                    unit.team == self.context.team
                };
                if !eligible
                    || state.is_dead()
                    || unit.dynamic.health <= 0.
                    || !circles_intersect(
                        self.context.target,
                        self.context.values["radius"],
                        unit.dynamic.position,
                        unit.hit_radius,
                    )
                {
                    continue;
                }
                out.operations.push(TargetOperation {
                    target: id,
                    operation: Modification::Heal {
                        amount,
                        source: Some(self.context.source),
                    },
                });
            }
        }
        out.finish = next.emitted == self.context.values["pulses"] as usize
            && next.age + 1e-9 >= self.travel + self.context.values["duration"];
        out.own_update = Some(Box::new(next));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(next) = u.downcast::<Progress>() {
            self.progress = *next
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
