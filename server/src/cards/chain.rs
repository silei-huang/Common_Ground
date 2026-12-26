//! Directional first shot and independently tracked ricochets, resolved in Battle's Grade.
use super::CastContext;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team,
};
use crate::geometry::{circles_intersect, moving_circles_first_contact, Point};
use std::{any::Any, collections::BTreeMap};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "first_speed",
        "bounce_speed",
        "bounce_range",
        "first_radius",
        "lifetime",
        "max_hits",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p.get("max_hits")
            .is_some_and(|v| v.fract() == 0. && *v <= 8.)
        && p.get("seed").is_some_and(|v| {
            v.is_finite() && *v >= 0. && v.fract() == 0. && *v <= 9007199254740991.
        })
        && p.get("area_radius")
            .is_some_and(|v| v.is_finite() && *v >= 0.)
        && p.get("shield_multiplier")
            .is_some_and(|v| v.is_finite() && *v >= 1.)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage").is_some_and(|v| v.is_finite() && *v > 0.)
}
#[derive(Clone)]
struct Progress {
    position: Point,
    target: Option<StateId>,
    hits: u8,
    age: f64,
    rng: u64,
}
pub struct Chain {
    ctx: CastContext,
    progress: Progress,
    direction: Point,
}
impl Chain {
    pub fn new(mut ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values)
            || if ctx.effect_id == "bouncing_control" {
                !super::bouncing_control::valid(&ctx.values)
                    || !super::bouncing_control::values(&ctx.values)
            } else {
                !values(&ctx.values)
            }
        {
            return None;
        }
        ctx.runtime.redirected_barrier_damage = (ctx.effect_id == "bouncing_aoe")
            .then(|| ctx.values["damage"] * ctx.values["shield_multiplier"]);
        let position = ctx.origin?;
        let direction = (ctx.target - position).normalized()?;
        let rng =
            ctx.values["seed"] as u64 ^ ((ctx.owner as u64) << 32) ^ ctx.instance_id.unwrap_or(0);
        Some(Self {
            ctx,
            progress: Progress {
                position,
                target: None,
                hits: 0,
                age: 0.,
                rng,
            },
            direction,
        })
    }
}
pub(super) fn pick(seed: &mut u64, n: usize) -> usize {
    let n = n as u64;
    let threshold = n.wrapping_neg() % n;
    loop {
        *seed = seed.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = *seed;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^= x >> 31;
        if x >= threshold {
            return (x % n) as usize;
        }
    }
}
impl State for Chain {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        if self.ctx.effect_id != "bouncing_aoe" {
            return None;
        }
        let target = view.get(self.progress.target?)?.combat_target()?;
        Some(AreaVisual {
            half_angle: None,
            center: target.dynamic.position,
            radius: target.hit_radius + 3.,
            progress: 0.,
            visual: "chain_lock",
            health: None,
            max_health: None,
            source: None,
        })
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((
            self.progress.position,
            self.ctx.team,
            if self.ctx.effect_id == "bouncing_control" {
                "bouncing_control"
            } else if self.ctx.effect_id == "bouncing_dart" {
                "bouncing_dart"
            } else {
                "bouncing_aoe"
            },
        ))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut next = self.progress.clone();
        next.age += view.dt;
        if next.age > self.ctx.values["lifetime"] {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        }
        let direction = if let Some(id) = next.target {
            let Some(s) = view.get(id) else {
                return Outcome {
                    finish: true,
                    ..Default::default()
                };
            };
            let Some(u) = s.combat_target() else {
                return Outcome {
                    finish: true,
                    ..Default::default()
                };
            };
            if s.is_dead() || u.dynamic.health <= 0. {
                return Outcome {
                    finish: true,
                    ..Default::default()
                };
            };
            (u.dynamic.position - next.position)
                .normalized()
                .unwrap_or(Point { x: 0., y: 0. })
        } else {
            self.direction
        };
        let speed = if next.target.is_some() {
            self.ctx.values["bounce_speed"]
        } else {
            self.ctx.values["first_speed"]
        };
        let delta = direction * (speed * view.dt);
        let mut hits = Vec::new();
        for (id, s) in view.iter() {
            let Some(u) = s.combat_target() else { continue };
            if s.is_dead()
                || u.dynamic.health <= 0.
                || u.team == self.ctx.team
                || view.protected_from(id, self.ctx.team, self.ctx.origin.unwrap_or(next.position))
                || next.target.is_some_and(|t| t != id)
            {
                continue;
            }
            let radius = u.hit_radius
                + if next.target.is_none() {
                    self.ctx.values["first_radius"]
                } else {
                    0.
                };
            if let Some(t) = moving_circles_first_contact(
                next.position,
                delta,
                u.dynamic.position,
                Point { x: 0., y: 0. },
                radius,
            ) {
                hits.push((t, id, u.dynamic.position));
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut out = Outcome::default();
        if let Some((t, id, center)) = hits.first().copied() {
            next.position = next.position + delta * t;
            next.hits += 1;
            if self.ctx.effect_id == "bouncing_control" {
                out.spawn
                    .push(Box::new(super::bouncing_control::Control::new(
                        self.ctx.clone(),
                        id,
                    )));
            } else {
                for (target, s) in view.iter() {
                    let Some(u) = s.combat_target() else { continue };
                    let hit = if self.ctx.effect_id == "bouncing_aoe" {
                        circles_intersect(
                            center,
                            self.ctx.values["area_radius"],
                            u.dynamic.position,
                            u.hit_radius,
                        )
                    } else {
                        target == id
                    };
                    if hit
                        && u.team != self.ctx.team
                        && !s.is_dead()
                        && u.dynamic.health > 0.
                        && !view.protected_from(
                            target,
                            self.ctx.team,
                            self.ctx.origin.unwrap_or(next.position),
                        )
                    {
                        let factor = if s.is_shield_target() || u.modifiers.shield_total() > 0. {
                            self.ctx.values["shield_multiplier"]
                        } else {
                            1.
                        };
                        out.operations.push(TargetOperation {
                            target,
                            operation: Modification::Damage {
                                amount: super::invocation_damage(
                                    &self.ctx,
                                    self.ctx.values["damage"] * factor,
                                ),
                                source: Some(self.ctx.source),
                            },
                        });
                    }
                }
            }
            if next.hits >= self.ctx.values["max_hits"] as u8 {
                out.finish = true;
            } else {
                let candidates: Vec<_> = view
                    .iter()
                    .filter_map(|(other, s)| {
                        let u = s.combat_target()?;
                        (other != id
                            && u.team != self.ctx.team
                            && !view.protected_from(
                                other,
                                self.ctx.team,
                                self.ctx.origin.unwrap_or(next.position),
                            )
                            && !s.is_dead()
                            && u.dynamic.health > 0.
                            && !u.effective().invisible
                            && center.distance(u.dynamic.position)
                                <= self.ctx.values["bounce_range"])
                            .then_some(other)
                    })
                    .collect();
                if candidates.is_empty() {
                    out.finish = true
                } else {
                    next.target = Some(candidates[pick(&mut next.rng, candidates.len())]);
                }
            }
        } else {
            next.position = next.position + delta;
            let b = view.battlefield_bounds();
            if next.target.is_none()
                && (next.position.x < b.min.x
                    || next.position.x > b.max.x
                    || next.position.y < b.min.y
                    || next.position.y > b.max.y)
            {
                out.finish = true;
            }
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
