//! One independent swept flight; spatial and status changes are committed through Outcome.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation, Team,
};
use crate::geometry::{moving_circles_first_contact, Point, Rect};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

pub fn valid_parameters(p: &BTreeMap<String, f64>) -> bool {
    ["speed", "hit_radius", "secondary_multiplier", "recovery"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v >= 0.))
        && p["speed"] > 0.
        && p["hit_radius"] > 0.
        && p["secondary_multiplier"] <= 1.
}
#[derive(Clone)]
struct Progress {
    elapsed: f64,
    hit: BTreeSet<StateId>,
    started: bool,
    start: Option<Point>,
    visual_position: Option<Point>,
}
pub struct Broom {
    context: CastContext,
    end: Point,
    progress: Progress,
}
impl Broom {
    pub fn new(context: CastContext) -> Option<Self> {
        if !valid_parameters(&context.values)
            || !context
                .values
                .get("damage")
                .is_some_and(|v| v.is_finite() && *v > 0.)
        {
            return None;
        }
        context.origin?;
        let end = context.target;
        Some(Self {
            context,
            end,
            progress: Progress {
                elapsed: 0.,
                hit: BTreeSet::new(),
                started: false,
                start: None,
                visual_position: None,
            },
        })
    }
    fn duration(&self, start: Point) -> f64 {
        std::f64::consts::PI * start.distance(self.end) / self.context.values["speed"]
    }
    fn position(&self, start: Point, time: f64, bounds: Rect) -> Point {
        let d = self.end - start;
        let len = d.length();
        if len <= 1e-9 {
            return bounds.clamp(start);
        }
        let e = d * (1. / len);
        let n = Point { x: -e.y, y: e.x };
        let a = len / 2.;
        let theta = std::f64::consts::PI
            + time.min(self.duration(start)) * self.context.values["speed"] / a;
        bounds.clamp((start + self.end) * 0.5 + e * (a * theta.cos()) + n * (a * 0.5 * theta.sin()))
    }
}
impl State for Broom {
    fn collision_override_target(&self, view: &BattleView<'_>) -> Option<StateId> {
        if !super::source_control_bound(&self.context) {
            return None;
        }
        view.get(self.context.source)
            .filter(|s| !s.is_dead() && s.unit().is_some_and(|u| u.dynamic.health > 0.0))
            .map(|_| self.context.source)
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.context)
    }
    fn action_lock_owner(&self) -> Option<StateId> {
        super::source_control_bound(&self.context).then_some(self.context.source)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        if super::source_control_bound(&self.context) {
            return None;
        }
        self.progress
            .visual_position
            .map(|p| (p, self.context.team, "broom_shadow"))
    }
    fn knockdown_return(&self) -> Option<(StateId, Point)> {
        if !super::source_control_bound(&self.context) {
            return None;
        }
        let start = self.progress.start?;
        (self.progress.started && self.progress.elapsed < self.duration(start))
            .then_some((self.context.source, start))
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let bound = super::source_control_bound(&self.context);
        let source = view
            .get(self.context.source)
            .and_then(|s| (!s.is_dead()).then(|| s.unit()).flatten())
            .filter(|u| u.dynamic.health > 0.);
        if bound && source.is_none() {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let p = &self.context.values;
        let start = self
            .progress
            .start
            .or_else(|| {
                if bound {
                    source.map(|u| u.dynamic.position)
                } else {
                    self.context.origin
                }
            })
            .expect("broom construction requires an origin");
        let duration = self.duration(start);
        let from = self.progress.elapsed.min(duration);
        let next = self.progress.elapsed + view.dt;
        let to = next.min(duration);
        let mut out = Outcome::default();
        let mut state = self.progress.clone();
        state.start = Some(start);
        state.elapsed = next;
        if !state.started && bound {
            state.started = true;
            out.operations.push(TargetOperation {
                target: self.context.source,
                operation: Modification::TerminateMove,
            });
            out.operations.push(TargetOperation {
                target: self.context.source,
                operation: Modification::CleanseMobility,
            });
            for (idx, modifier) in [(0, Modifier::BlockMove), (1, Modifier::BlockCast)] {
                out.operations.push(TargetOperation {
                    target: self.context.source,
                    operation: Modification::Register {
                        id: idx,
                        value: modifier,
                        control: false,
                    },
                });
            }
            if duration > 0. {
                out.operations.push(TargetOperation {
                    target: self.context.source,
                    operation: Modification::Register {
                        id: 2,
                        value: Modifier::ControlImmune,
                        control: false,
                    },
                });
                out.operations.push(TargetOperation {
                    target: self.context.source,
                    operation: Modification::SetHeight(Height::Air),
                });
            }
        }
        state.started = true;
        if to > from {
            let delta_angle = if duration > 0. {
                (to - from) / duration * std::f64::consts::TAU
            } else {
                0.
            };
            let segments = ((delta_angle / 0.05).ceil() as usize).clamp(1, 128);
            let mut candidates: BTreeMap<StateId, f64> = BTreeMap::new();
            let mut prev = self.position(start, from, view.battlefield_bounds());
            for i in 1..=segments {
                let t = from + (to - from) * i as f64 / segments as f64;
                let pos = self.position(start, t, view.battlefield_bounds());
                for (other, s) in view.iter() {
                    let Some(u) = s.unit() else { continue };
                    if u.team == self.context.team
                        || s.is_dead()
                        || u.dynamic.health <= 0.
                        || state.hit.contains(&other)
                    {
                        continue;
                    }
                    if let Some(q) = moving_circles_first_contact(
                        prev,
                        pos - prev,
                        u.dynamic.position,
                        Point { x: 0., y: 0. },
                        p["hit_radius"] + u.hit_radius,
                    ) {
                        let order = (i - 1) as f64 + q;
                        candidates
                            .entry(other)
                            .and_modify(|old| *old = old.min(order))
                            .or_insert(order);
                    }
                }
                prev = pos;
            }
            let mut contacts: Vec<_> = candidates.into_iter().collect();
            contacts.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            for (other, _) in contacts {
                let amount = if state.hit.is_empty() {
                    p["damage"]
                } else {
                    (p["damage"] * p["secondary_multiplier"]).round()
                };
                state.hit.insert(other);
                out.operations.push(TargetOperation {
                    target: other,
                    operation: Modification::Damage {
                        amount: super::invocation_damage(&self.context, amount),
                        source: Some(self.context.source),
                    },
                });
            }
            let position = self.position(start, to, view.battlefield_bounds());
            if bound {
                out.operations.push(TargetOperation {
                    target: self.context.source,
                    operation: Modification::SetBattlePosition(position),
                });
            } else {
                state.visual_position = Some(position);
            }
        }
        if bound && from < duration && next + 1e-9 >= duration {
            out.operations.push(TargetOperation {
                target: self.context.source,
                operation: Modification::RemoveModifierAfterGrade {
                    id: 2,
                    grade: Grade(1),
                },
            });
            out.operations.push(TargetOperation {
                target: self.context.source,
                operation: Modification::SetHeight(Height::Ground),
            });
        }
        out.finish = next + 1e-9 >= duration + p["recovery"];
        out.own_update = Some(Box::new(state));
        let _ = id;
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<Progress>() {
            self.progress = *v
        }
    }
    fn on_end(&self, _: &BattleView<'_>) -> Vec<Box<dyn State>> {
        if super::source_control_bound(&self.context) {
            vec![Box::new(RestoreHeight(self.context.source))]
        } else {
            vec![]
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct RestoreHeight(StateId);
impl State for RestoreHeight {
    fn grade(&self) -> Grade {
        Grade(1)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        if view.iter().any(|(_, state)| {
            state.as_any().is::<Broom>() && state.action_lock_owner() == Some(self.0)
        }) {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        }
        Outcome {
            operations: vec![TargetOperation {
                target: self.0,
                operation: Modification::SetHeight(Height::Ground),
            }],
            finish: true,
            ..Default::default()
        }
    }
    fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
#[path = "broom/tests/tests.rs"]
mod tests;
