//! Persistent allied fires fuse in deterministic binary pairs at the shared grade.
use super::CastContext;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation,
    VisualEffect,
};
use crate::geometry::Point;
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "blast_radius",
        "interval",
        "first_burn",
        "ready_delay",
        "merge_speed",
        "merge_delay",
        "discount",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    (1..=4).all(|i| {
        p.get(&format!("burn{i}"))
            .is_some_and(|v| v.is_finite() && *v >= 0.)
    }) && (2..=4).all(|i| {
        p.get(&format!("blast{i}"))
            .is_some_and(|v| v.is_finite() && *v >= 0.)
    })
}
#[derive(Clone)]
enum Phase {
    Idle,
    Move {
        peer: StateId,
        midpoint: Point,
    },
    Hold {
        peer: StateId,
        midpoint: Point,
        remaining: f64,
    },
    Retire,
}
pub struct Fire {
    ctx: CastContext,
    position: Point,
    stage: u8,
    age: f64,
    until_burn: f64,
    phase: Phase,
    registered: bool,
}
impl Fire {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        Some(Self {
            position: ctx.target,
            until_burn: ctx.values["interval"],
            ctx,
            stage: 1,
            age: 0.,
            phase: Phase::Idle,
            registered: false,
        })
    }
}
#[derive(Debug)]
struct PresenceDiscount(f64);
impl crate::player::CostModifier for PresenceDiscount {
    fn apply(&self, _: &crate::cards::formulas::CopyCostContext<'_>, cost: f64) -> f64 {
        cost
    }
    fn apply_original(&self, ctx: &crate::cards::formulas::CopyCostContext<'_>, cost: f64) -> f64 {
        if ctx.played_kind == "merging_fire" {
            (cost - self.0).max(0.)
        } else {
            cost
        }
    }
    fn original_group(&self) -> Option<&'static str> {
        Some("ancient_fire_presence")
    }
}
impl State for Fire {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn area_visual(&self, _: &BattleView<'_>) -> Option<AreaVisual> {
        if matches!(self.phase, Phase::Retire) {
            return None;
        }
        Some(AreaVisual {
            half_angle: None,
            center: self.position,
            radius: self.ctx.values["radius"],
            progress: 0.,
            visual: match self.stage {
                1 => "ancient_fire_1",
                2 => "ancient_fire_2",
                3 => "ancient_fire_3",
                _ => "ancient_fire_4",
            },
            health: None,
            max_health: None,
            source: None,
        })
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        if matches!(self.phase, Phase::Retire) {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let mut out = Outcome::default();
        if !self.registered {
            for (target, state) in view.iter() {
                if state.player_identity().is_some()
                    && state.unit().is_some_and(|u| u.team == self.ctx.team)
                {
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::RegisterCostModifier {
                            id: 0,
                            modifier: Arc::new(PresenceDiscount(self.ctx.values["discount"])),
                        },
                    });
                }
            }
        }
        let mut timer = self.until_burn - view.dt;
        if timer <= 1e-9 {
            timer += self.ctx.values["interval"];
            let amount = super::invocation_damage(
                &self.ctx,
                self.ctx.values[&format!("burn{}", self.stage)],
            );
            out.operations.extend(
                crate::targeting::enemies_in_circle(
                    view,
                    self.position,
                    self.ctx.team,
                    self.ctx.values["radius"],
                    Some(self.position),
                    |_, _| true,
                )
                .into_iter()
                .map(|target| TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount,
                        source: Some(self.ctx.source),
                    },
                }),
            );
        }
        let mut position = self.position;
        let mut phase = self.phase.clone();
        match self.phase {
            Phase::Idle if self.age + view.dt + 1e-9 >= self.ctx.values["ready_delay"] => {
                // Greedy oldest-first pairing: every member observes the same immutable snapshot.
                let fires: Vec<_> = view
                    .iter()
                    .filter_map(|(other, s)| {
                        s.as_any()
                            .downcast_ref::<Fire>()
                            .filter(|f| {
                                f.ctx.team == self.ctx.team
                                    && matches!(f.phase, Phase::Idle)
                                    && f.age + view.dt + 1e-9 >= f.ctx.values["ready_delay"]
                            })
                            .map(|f| (other, f))
                    })
                    .collect();
                let mut used = BTreeSet::new();
                for (index, (a, fa)) in fires.iter().enumerate() {
                    if used.contains(a) {
                        continue;
                    }
                    if let Some((b, fb)) = fires
                        .iter()
                        .skip(index + 1)
                        .find(|(b, fb)| !used.contains(b) && (fa.stage == 1 || fb.stage == 1))
                    {
                        used.insert(*a);
                        used.insert(*b);
                        if id == *a || id == *b {
                            let peer = if id == *a { *b } else { *a };
                            phase = Phase::Move {
                                peer,
                                midpoint: (fa.position + fb.position) * 0.5,
                            };
                            break;
                        }
                    }
                }
            }
            Phase::Move { peer, midpoint } => {
                if !view.get(peer).is_some_and(|s| s.as_any().is::<Fire>()) {
                    phase = Phase::Idle;
                } else {
                    let d = midpoint - position;
                    let distance = d.length();
                    let step = self.ctx.values["merge_speed"] * view.dt;
                    if distance <= step + 1e-9 {
                        position = midpoint;
                        phase = Phase::Hold {
                            peer,
                            midpoint,
                            remaining: self.ctx.values["merge_delay"],
                        };
                    } else {
                        position = position + d * (step / distance);
                    }
                }
            }
            Phase::Hold {
                peer,
                midpoint,
                remaining,
            } => {
                let Some(other) = view
                    .get(peer)
                    .and_then(|s| s.as_any().downcast_ref::<Fire>())
                else {
                    return Outcome {
                        own_update: Some(Box::new((
                            position,
                            self.age + view.dt,
                            timer,
                            Phase::Idle,
                            true,
                        ))),
                        ..out
                    };
                };
                if remaining > view.dt + 1e-9 {
                    phase = Phase::Hold {
                        peer,
                        midpoint,
                        remaining: remaining - view.dt,
                    };
                } else if matches!(other.phase,Phase::Hold{remaining:r,..} if r<=view.dt+1e-9) {
                    let stage = (self.stage + other.stage).min(4);
                    let level =
                        ((u64::from(self.ctx.level) + u64::from(other.ctx.level) + 1) / 2) as u32;
                    let winner = if id < peer { self } else { other };
                    if let Ok(Some(values)) = view.configured_level_values(&winner.ctx.kind, level)
                    {
                        if id < peer {
                            let mut ctx = self.ctx.clone();
                            ctx.level = level;
                            ctx.target = midpoint;
                            ctx.values.extend(values);
                            let blast = super::invocation_damage(
                                &ctx,
                                ctx.values[&format!("blast{stage}")],
                            );
                            out.operations.extend(
                                crate::targeting::enemies_in_circle(
                                    view,
                                    midpoint,
                                    ctx.team,
                                    ctx.values["blast_radius"],
                                    Some(midpoint),
                                    |_, _| true,
                                )
                                .into_iter()
                                .map(|target| TargetOperation {
                                    target,
                                    operation: Modification::Damage {
                                        amount: blast,
                                        source: Some(ctx.source),
                                    },
                                }),
                            );
                            out.visuals.push(VisualEffect {
                                id: 0,
                                kind: "ancient_fire_impact",
                                origin: midpoint,
                                direction: Point { x: 0., y: 0. },
                                width: ctx.values["blast_radius"],
                                tick: 0,
                                amount: 0.,
                            });
                            out.spawn.push(Box::new(Fire {
                                position: midpoint,
                                until_burn: ctx.values["first_burn"],
                                ctx,
                                stage,
                                age: 0.,
                                phase: Phase::Idle,
                                registered: false,
                            }));
                        }
                        phase = Phase::Retire;
                    } else {
                        // Neither participant disappears when an invalid merged level
                        // cannot be resolved. Configuration validation still reports it.
                        phase = Phase::Idle;
                    }
                }
            }
            _ => {}
        }
        out.own_update = Some(Box::new((position, self.age + view.dt, timer, phase, true)));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Point, f64, f64, Phase, bool)>() {
            (
                self.position,
                self.age,
                self.until_burn,
                self.phase,
                self.registered,
            ) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
