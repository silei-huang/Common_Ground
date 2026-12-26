//! Moving, direction-locked channel followed by a primary-attack bonus.
use super::{CardEvent, CastContext};
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation,
};
use crate::geometry::{segment_circle_intersect, Point};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "range",
        "half_angle",
        "duration",
        "interval",
        "buff_duration",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["half_angle"] <= std::f64::consts::PI
        && p["duration"] / p["interval"] <= 1000.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["damage", "attack_bonus"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v >= 0.))
}
#[derive(Clone, Copy)]
enum Phase {
    Channel {
        age: f64,
        pulses: u32,
        started: bool,
    },
    Buff {
        remaining: f64,
    },
}
pub struct Heat {
    ctx: CastContext,
    direction: Point,
    phase: Phase,
}
impl Heat {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) || ctx.origin.is_none() {
            return None;
        }
        let direction = Point {
            x: ctx.facing.cos(),
            y: ctx.facing.sin(),
        };
        Some(Self {
            ctx,
            direction,
            phase: Phase::Channel {
                age: 0.,
                pulses: 0,
                started: false,
            },
        })
    }
    fn transition(&self, out: &mut Outcome) {
        for id in [0, 1] {
            out.operations.push(TargetOperation {
                target: self.ctx.source,
                operation: Modification::RemoveModifier { id },
            });
        }
        out.operations.push(TargetOperation {
            target: self.ctx.source,
            operation: Modification::Register {
                id: 2,
                value: Modifier::PrimaryAttackBonus(self.ctx.values["attack_bonus"]),
                control: false,
            },
        });
        out.own_update = Some(Box::new(Phase::Buff {
            remaining: self.ctx.values["buff_duration"],
        }));
    }
}
impl State for Heat {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn cold_immunity_owner(&self) -> Option<StateId> {
        (matches!(self.phase, Phase::Channel { .. }) && super::source_control_bound(&self.ctx))
            .then_some(self.ctx.source)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        matches!(self.phase, Phase::Channel { .. })
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        let unit = view.get(self.ctx.source)?.unit()?;
        let origin = super::source_position(&self.ctx, unit.dynamic.position);
        Some(match self.phase {
            Phase::Channel { age, .. } => AreaVisual {
                half_angle: Some(self.ctx.values["half_angle"]),
                center: origin,
                source: Some(origin + self.direction * self.ctx.values["range"]),
                radius: self.ctx.values["range"],
                progress: (age / self.ctx.values["duration"]).clamp(0., 1.),
                visual: "heat_channel",
                health: None,
                max_health: None,
            },
            Phase::Buff { remaining } => AreaVisual {
                half_angle: None,
                center: origin,
                source: None,
                radius: unit.hit_radius,
                progress: (remaining / self.ctx.values["buff_duration"]).clamp(0., 1.),
                visual: "heat_buff",
                health: None,
                max_health: None,
            },
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(source) = view
            .get(self.ctx.source)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let mut out = Outcome::default();
        match self.phase {
            Phase::Buff { remaining } => {
                if remaining <= view.dt + 1e-9 {
                    out.finish = true;
                } else {
                    out.own_update = Some(Box::new(Phase::Buff {
                        remaining: remaining - view.dt,
                    }));
                }
            }
            Phase::Channel {
                age,
                pulses,
                started,
            } => {
                let bound = super::source_control_bound(&self.ctx);
                let new_cast = started && bound && view.events().any(|e| matches!(e, CardEvent::PlayerCardAccepted(ctx, _) if ctx.source == self.ctx.source));
                let knocked = bound
                    && !source.effective().control_immune
                    && view.iter().any(|(_, s)| {
                        s.as_any()
                            .downcast_ref::<crate::movement::ForcedMove>()
                            .is_some_and(|m| m.target() == self.ctx.source)
                    });
                if started && ((bound && source.effective().block_cast) || knocked || new_cast) {
                    self.transition(&mut out);
                    return out;
                }
                if !started && bound {
                    for (id, value) in [(0, Modifier::ColdImmune), (1, Modifier::BlockAttack)] {
                        out.operations.push(TargetOperation {
                            target: self.ctx.source,
                            operation: Modification::Register {
                                id,
                                value,
                                control: false,
                            },
                        });
                    }
                    out.operations.push(TargetOperation {
                        target: self.ctx.source,
                        operation: Modification::CleanseCold,
                    });
                }
                let now = age + view.dt;
                let mut count = pulses;
                let max =
                    (self.ctx.values["duration"] / self.ctx.values["interval"]).round() as u32;
                let origin = super::source_position(&self.ctx, source.dynamic.position);
                while count < max
                    && now + 1e-9 >= self.ctx.values["interval"] * f64::from(count + 1)
                {
                    for target in crate::targeting::enemies_in_circle(
                        view,
                        origin,
                        self.ctx.team,
                        self.ctx.values["range"],
                        Some(origin),
                        |_, _| true,
                    ) {
                        let Some(state) = view.get(target) else {
                            continue;
                        };
                        let (point, radius) = if let Some(u) = state.combat_target() {
                            (u.dynamic.position, u.hit_radius)
                        } else if let Some(b) = state.auxiliary_target() {
                            (b.position, b.radius)
                        } else {
                            continue;
                        };
                        let delta = point - origin;
                        let distance = delta.length();
                        let half = self.ctx.values["half_angle"];
                        let (sin, cos) = half.sin_cos();
                        let left = Point {
                            x: self.direction.x * cos - self.direction.y * sin,
                            y: self.direction.x * sin + self.direction.y * cos,
                        };
                        let right = Point {
                            x: self.direction.x * cos + self.direction.y * sin,
                            y: -self.direction.x * sin + self.direction.y * cos,
                        };
                        let inside = distance <= radius
                            || (distance > 0. && delta.dot(self.direction) / distance >= cos)
                            || segment_circle_intersect(
                                origin,
                                origin + left * self.ctx.values["range"],
                                point,
                                radius,
                            )
                            || segment_circle_intersect(
                                origin,
                                origin + right * self.ctx.values["range"],
                                point,
                                radius,
                            );
                        if inside {
                            out.operations.push(TargetOperation {
                                target,
                                operation: Modification::Damage {
                                    amount: super::invocation_damage(
                                        &self.ctx,
                                        self.ctx.values["damage"],
                                    ),
                                    source: Some(self.ctx.source),
                                },
                            });
                        }
                    }
                    count += 1;
                }
                if now + 1e-9 >= self.ctx.values["duration"] {
                    self.transition(&mut out);
                } else {
                    out.own_update = Some(Box::new(Phase::Channel {
                        age: now,
                        pulses: count,
                        started: true,
                    }));
                }
            }
        }
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(v) = update.downcast::<Phase>() {
            self.phase = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
