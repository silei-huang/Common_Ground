//! Independent travel, basic hits, spell blast, return and weakness lifecycle.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team,
    VisualEffect,
};
use crate::geometry::Point;
use rand::{Rng, SeedableRng};
use std::{any::Any, collections::BTreeMap};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "speed",
        "first_delay",
        "hit_interval",
        "post_hit",
        "post_blast",
        "recovery",
        "weak_duration",
        "weak_multiplier",
        "slow_factor",
        "slow_duration",
        "basic_fraction",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["slow_factor"] <= 1.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["attack_bonus", "damage"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v >= 0.))
}
#[derive(Clone)]
enum Phase {
    Out,
    Hits {
        elapsed: f64,
        hits: u8,
        initial: bool,
    },
    AfterBlast(f64),
    Back,
    Recover(f64),
    Weak(f64),
}
#[derive(Clone)]
struct Progress {
    start: Point,
    position: Point,
    phase: Phase,
    started: bool,
    seed: u64,
}
pub struct InvincibleMover {
    ctx: CastContext,
    progress: Progress,
}
impl InvincibleMover {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let origin = ctx.origin?;
        let seed =
            ctx.instance_id.unwrap_or(0) ^ (ctx.owner as u64).wrapping_mul(0x9e3779b97f4a7c15);
        Some(Self {
            ctx,
            progress: Progress {
                start: origin,
                position: origin,
                phase: Phase::Out,
                started: false,
                seed,
            },
        })
    }
    fn targets(&self, view: &BattleView<'_>) -> Vec<StateId> {
        crate::targeting::enemies_in_circle(
            view,
            self.ctx.target,
            self.ctx.team,
            self.ctx.values["radius"],
            Some(self.progress.position),
            |_, _| true,
        )
    }
    fn blast(&self, out: &mut Outcome, view: &BattleView<'_>) {
        let amount = super::invocation_damage(&self.ctx, self.ctx.values["damage"]);
        out.operations.extend(
            self.targets(view)
                .into_iter()
                .map(|target| TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount,
                        source: Some(self.ctx.source),
                    },
                }),
        );
        out.visuals.push(VisualEffect {
            id: 0,
            kind: "invincible_mover_impact",
            origin: self.ctx.target,
            direction: Point { x: 0., y: 0. },
            width: self.ctx.values["radius"],
            tick: 0,
            amount: 0.,
        });
    }
}
impl State for InvincibleMover {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        !matches!(self.progress.phase, Phase::Weak(_))
    }
    fn action_lock_owner(&self) -> Option<StateId> {
        (super::source_control_bound(&self.ctx) && !matches!(self.progress.phase, Phase::Weak(_)))
            .then_some(self.ctx.source)
    }
    fn collision_override_target(&self, view: &BattleView<'_>) -> Option<StateId> {
        self.action_lock_owner().filter(|id| {
            view.get(*id)
                .is_some_and(|s| s.unit().is_some_and(|u| u.dynamic.health > 0.))
        })
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        (!super::source_control_bound(&self.ctx) && !matches!(self.progress.phase, Phase::Weak(_)))
            .then_some((self.progress.position, self.ctx.team, "invincible_mover_shadow"))
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        let (center, radius, progress, visual) = match self.progress.phase {
            Phase::Weak(remaining) if super::source_control_bound(&self.ctx) => {
                let unit = view.get(self.ctx.source)?.unit()?;
                (
                    unit.dynamic.position,
                    unit.hit_radius,
                    remaining / self.ctx.values["weak_duration"],
                    "invincible_mover_weak",
                )
            }
            Phase::Weak(_) => return None,
            _ => (
                self.ctx.target,
                self.ctx.values["radius"],
                0.,
                "invincible_mover",
            ),
        };
        Some(AreaVisual {
            half_angle: None,
            center,
            radius,
            progress,
            visual,
            source: None,
            health: None,
            max_health: None,
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let bound = super::source_control_bound(&self.ctx);
        let source = view
            .get(self.ctx.source)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.);
        if bound && source.is_none() {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let mut out = Outcome::default();
        let mut next = self.progress.clone();
        let p = &self.ctx.values;
        if !next.started {
            next.started = true;
            if bound {
                next.start = source.unwrap().dynamic.position;
                next.position = next.start;
                out.operations.push(TargetOperation {
                    target: self.ctx.source,
                    operation: Modification::TerminateMove,
                });
                out.operations.push(TargetOperation {
                    target: self.ctx.source,
                    operation: Modification::CleanseMobility,
                });
                for (id, value) in [
                    (0, Modifier::BlockMove),
                    (1, Modifier::BlockCast),
                    (2, Modifier::BlockAttack),
                    (3, Modifier::ControlImmune),
                    (4, Modifier::DamageTaken(0.)),
                    (5, Modifier::SuddenDeathImmune),
                ] {
                    out.operations.push(TargetOperation {
                        target: self.ctx.source,
                        operation: Modification::Register {
                            id,
                            value,
                            control: false,
                        },
                    });
                }
            }
        }
        match self.progress.phase.clone() {
            Phase::Out => {
                let d = self.ctx.target - next.position;
                let n = d.length();
                if n <= p["speed"] * view.dt + 1e-9 {
                    next.position = self.ctx.target;
                    next.phase = Phase::Hits {
                        elapsed: 0.,
                        hits: 0,
                        initial: true,
                    };
                } else {
                    next.position = next.position + d * (p["speed"] * view.dt / n);
                }
            }
            Phase::Hits {
                elapsed,
                hits,
                initial,
            } => {
                let candidates = self.targets(view);
                if initial && candidates.is_empty() {
                    self.blast(&mut out, view);
                    next.phase = Phase::AfterBlast(p["post_blast"]);
                } else {
                    let now = elapsed + view.dt;
                    let mut count = hits;
                    let mut seed = next.seed;
                    if count < 6
                        && now + 1e-9 >= p["first_delay"] + f64::from(count) * p["hit_interval"]
                    {
                        if !candidates.is_empty() {
                            let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
                            let target = candidates[rng.random_range(0..candidates.len())];
                            seed = rng.random();
                            let attack = source.map_or(0., |u| u.base.attack_damage);
                            let amount = super::invocation_damage(
                                &self.ctx,
                                p["attack_bonus"] + (p["basic_fraction"] * attack).round(),
                            );
                            out.spawn.push(Box::new(Hit {
                                source: self.ctx.source,
                                target,
                                amount,
                                slow: p["slow_factor"],
                                duration: p["slow_duration"],
                            }));
                        }
                        count += 1;
                    }
                    next.seed = seed;
                    if count >= 6
                        && now + 1e-9 >= p["first_delay"] + 5. * p["hit_interval"] + p["post_hit"]
                    {
                        self.blast(&mut out, view);
                        next.phase = Phase::AfterBlast(p["post_blast"]);
                    } else {
                        next.phase = Phase::Hits {
                            elapsed: now,
                            hits: count,
                            initial: false,
                        };
                    }
                }
            }
            Phase::AfterBlast(left) => {
                next.phase = if left <= view.dt + 1e-9 {
                    Phase::Back
                } else {
                    Phase::AfterBlast(left - view.dt)
                };
            }
            Phase::Back => {
                let d = next.start - next.position;
                let n = d.length();
                if n <= p["speed"] * view.dt + 1e-9 {
                    next.position = next.start;
                    next.phase = Phase::Recover(p["recovery"]);
                } else {
                    next.position = next.position + d * (p["speed"] * view.dt / n);
                }
            }
            Phase::Recover(left) => {
                if left <= view.dt + 1e-9 {
                    if bound {
                        for id in 0..6 {
                            out.operations.push(TargetOperation {
                                target: self.ctx.source,
                                operation: Modification::RemoveModifier { id },
                            });
                        }
                        out.operations.push(TargetOperation {
                            target: self.ctx.source,
                            operation: Modification::Register {
                                id: 6,
                                value: Modifier::DamageTaken(p["weak_multiplier"]),
                                control: false,
                            },
                        });
                    }
                    next.phase = Phase::Weak(p["weak_duration"]);
                } else {
                    next.phase = Phase::Recover(left - view.dt);
                }
            }
            Phase::Weak(left) => {
                if left <= view.dt + 1e-9 {
                    out.finish = true;
                } else {
                    next.phase = Phase::Weak(left - view.dt);
                }
            }
        }
        if bound && !matches!(self.progress.phase, Phase::Weak(_)) {
            out.operations.push(TargetOperation {
                target: self.ctx.source,
                operation: Modification::SetBattlePosition(next.position),
            });
        }
        if !out.finish {
            out.own_update = Some(Box::new(next));
        }
        out
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<Progress>() {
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
struct Hit {
    source: StateId,
    target: StateId,
    amount: f64,
    slow: f64,
    duration: f64,
}
impl State for Hit {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn is_basic_attack_effect(&self) -> bool {
        true
    }
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::Damage {
                    amount: self.amount,
                    source: Some(self.source),
                },
            }],
            ..Outcome::default()
        };
        if view
            .get(self.target)
            .and_then(|s| s.unit())
            .is_some_and(|u| !u.effective().control_immune)
        {
            out.spawn.push(Box::new(Slow {
                target: self.target,
                left: self.duration,
                started: false,
                multiplier: self.slow,
            }));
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
struct Slow {
    target: StateId,
    left: f64,
    started: bool,
    multiplier: f64,
}
impl State for Slow {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        if !view.get(self.target).is_some_and(|s| {
            s.unit()
                .is_some_and(|u| u.dynamic.health > 0. && !u.effective().control_immune)
        }) {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let mut out = Outcome::default();
        if !self.started {
            out.operations.push(TargetOperation {
                target: self.target,
                operation: Modification::Register {
                    id: 0,
                    value: Modifier::GroupedMoveSpeed {
                        group: ("invincible_mover", 0),
                        multiplier: self.multiplier,
                    },
                    control: true,
                },
            });
        }
        if self.left <= view.dt + 1e-9 {
            out.finish = true
        } else {
            out.own_update = Some(Box::new((self.left - view.dt, true)));
        }
        out
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<(f64, bool)>() {
            (self.left, self.started) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
