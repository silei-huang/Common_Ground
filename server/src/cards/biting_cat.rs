//! Three-stage cat effect; state is private, operations commit through Battle.
use super::CastContext;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid_parameters(p: &BTreeMap<String, f64>) -> bool {
    let keys = [
        "hit1",
        "switch2",
        "lock2",
        "hit2",
        "lock3",
        "hit3",
        "radius12",
        "radius3",
        "base_level",
        "base_damage12",
        "base_damage3",
        "growth_numerator",
        "growth_denominator",
        "bonus",
        "pull_duration",
        "move_reward",
        "mana_reward",
    ];
    if !keys
        .into_iter()
        .all(|k| p.get(k).is_some_and(|v| v.is_finite() && *v >= 0.0))
    {
        return false;
    }
    p["hit1"] > 0.0
        && p["hit1"] <= p["switch2"]
        && p["switch2"] < p["hit2"]
        && p["switch2"] <= p["lock2"]
        && p["lock2"] <= p["hit2"]
        && p["hit2"] < p["hit3"]
        && p["hit2"] <= p["lock3"]
        && p["lock3"] <= p["hit3"]
        && p["radius12"] > 0.0
        && p["radius3"] > 0.0
        && p["pull_duration"] > 0.0
        && p["move_reward"].fract() == 0.0
        && p["move_reward"] <= u32::MAX as f64
        && [
            "base_level",
            "base_damage12",
            "base_damage3",
            "growth_numerator",
            "growth_denominator",
        ]
        .iter()
        .all(|k| p[*k] >= 1.0 && p[*k].fract() == 0.0 && p[*k] <= u32::MAX as f64)
}
#[derive(Clone, Default)]
struct Progress {
    started: bool,
    last_source: Option<Point>,
    age: f64,
    hit1: bool,
    hit2: bool,
    hit3: bool,
    successes: u8,
    lock2: Option<Point>,
    lock3: Option<Point>,
}
pub struct Cat {
    context: CastContext,
    origin: Point,
    progress: Progress,
}
impl Cat {
    pub fn new(mut context: CastContext) -> Option<Self> {
        let origin = context.origin?;
        if !valid_parameters(&context.values) {
            return None;
        }
        let p = &context.values;
        let damage12 = super::formulas::recursive_growth(
            p["base_level"] as u32,
            p["base_damage12"] as u64,
            context.level,
            p["growth_numerator"] as u64,
            p["growth_denominator"] as u64,
        )?;
        let damage3 = super::formulas::recursive_growth(
            p["base_level"] as u32,
            p["base_damage3"] as u64,
            context.level,
            p["growth_numerator"] as u64,
            p["growth_denominator"] as u64,
        )?;
        context.values.insert("damage12".into(), damage12 as f64);
        context.values.insert("damage3".into(), damage3 as f64);
        Some(Self {
            context,
            origin,
            progress: Progress::default(),
        })
    }
    fn source_position(&self, view: &BattleView<'_>) -> Point {
        let current = view
            .get(self.context.source)
            .and_then(|s| s.position())
            .or(self.progress.last_source)
            .unwrap_or(self.origin);
        super::source_position(&self.context, current)
    }
    fn center2(&self, current: Point, view: &BattleView<'_>) -> Point {
        let bounds = view.battlefield_bounds();
        bounds.clamp(current + (bounds.clamp(self.context.target) - bounds.clamp(self.origin)))
    }
    fn visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        let p = &self.context.values;
        let time = self.progress.age;
        let current = view.battlefield_bounds().clamp(self.source_position(view));
        let (center, radius, start, hit) = if time + 1e-9 < p["switch2"] {
            (
                view.battlefield_bounds().clamp(self.context.target),
                p["radius12"],
                0.,
                p["hit1"],
            )
        } else if !self.progress.hit2 {
            (
                self.progress
                    .lock2
                    .unwrap_or_else(|| self.center2(current, view)),
                p["radius12"],
                p["switch2"],
                p["hit2"],
            )
        } else {
            (
                self.progress.lock3.unwrap_or(current),
                p["radius3"],
                p["hit2"],
                p["hit3"],
            )
        };
        Some(AreaVisual {
            half_angle: None,
            source: None,
            health: None,
            max_health: None,
            center,
            radius,
            progress: ((time - start) / (hit - start)).clamp(0., 1.),
            visual: "biting_cat",
        })
    }
}
impl State for Cat {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.context)
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        self.visual(view)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome::default();
        let p = &self.context.values;
        if !valid_parameters(p) {
            out.finish = true;
            return out;
        }
        let current = view.battlefield_bounds().clamp(self.source_position(view));
        let mut next = self.progress.clone();
        next.last_source = Some(current);
        // The effect State activates the Tick after player acceptance; account for that
        // elapsed Tick without activating its State early.
        if !next.started && self.context.invocation == super::Invocation::PlayerCard {
            next.age += view.dt;
        }
        next.started = true;
        next.age += view.dt;
        if next.lock2.is_none() && next.age + 1e-9 >= p["lock2"] {
            next.lock2 = Some(self.center2(current, view));
        }
        if next.lock3.is_none() && next.age + 1e-9 >= p["lock3"] {
            next.lock3 = Some(current);
        }
        let owner = view
            .iter()
            .find(|(_, state)| state.player_identity() == Some(self.context.owner))
            .map(|(id, _)| id);
        for stage in 1..=3 {
            let (done, time, center, radius, damage) = match stage {
                1 => (
                    next.hit1,
                    p["hit1"],
                    view.battlefield_bounds().clamp(self.context.target),
                    p["radius12"],
                    p["damage12"],
                ),
                2 => (
                    next.hit2,
                    p["hit2"],
                    next.lock2.unwrap_or_else(|| self.center2(current, view)),
                    p["radius12"],
                    p["damage12"],
                ),
                _ => (
                    next.hit3,
                    p["hit3"],
                    next.lock3.unwrap_or(current),
                    p["radius3"],
                    (p["damage3"] * (1.0 + p["bonus"] * next.successes as f64)).round(),
                ),
            };
            if done || next.age + 1e-9 < time {
                continue;
            }
            out.visuals.push(crate::battle::VisualEffect {
                id: 0,
                kind: "cat_impact",
                origin: center,
                direction: Point { x: 0., y: 0. },
                width: radius,
                tick: 0,
                amount: stage as f64,
            });
            let hits = crate::targeting::enemies_in_circle(
                view,
                center,
                self.context.team,
                radius,
                self.context.origin,
                |_, _| true,
            );
            if stage < 3 && !hits.is_empty() {
                next.successes = next.successes.saturating_add(1);
            }
            let reward = hits.iter().any(|id| {
                view.get(*id)
                    .and_then(|s| s.unit())
                    .is_some_and(|u| matches!(u.kind, UnitKind::Player | UnitKind::Companion))
            });
            for target in hits {
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: super::invocation_damage(&self.context, damage),
                        source: Some(self.context.source),
                    },
                });
                if stage == 3 {
                    if let Some(unit) = view.get(target).and_then(|s| s.unit()) {
                        if !unit.effective().control_immune {
                            if let Some(movement) = crate::movement::ForcedMove::new(
                                target,
                                unit.dynamic.position,
                                center,
                                p["pull_duration"],
                            ) {
                                let movement = movement
                                    .rebase_from_current()
                                    .with_source(self.context.owner, "biting_cat");
                                let movement = if unit.kind == UnitKind::Player {
                                    movement.within_own_half()
                                } else {
                                    movement
                                };
                                out.spawn.push(Box::new(movement));
                            }
                        }
                    }
                }
            }
            if reward {
                if let Some(target) = owner {
                    out.operations.push(TargetOperation {
                        target,
                        operation: if stage < 3 {
                            Modification::AddMoves {
                                amount: p["move_reward"] as u32,
                            }
                        } else {
                            Modification::AddMana {
                                amount: p["mana_reward"],
                            }
                        },
                    });
                }
            }
            match stage {
                1 => next.hit1 = true,
                2 => next.hit2 = true,
                _ => next.hit3 = true,
            };
        }
        out.finish = next.hit3;
        out.own_update = Some(Box::new(next));
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(v) = update.downcast::<Progress>() {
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
