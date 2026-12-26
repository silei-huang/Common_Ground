//! Orbiting defensive flock and independent homing area shots.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team,
    UnitKind,
};
use crate::geometry::{circles_intersect, moving_circles_first_contact, Point};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "orbit_seconds",
        "interval",
        "speed",
        "radius",
        "move_multiplier",
        "count",
        "lifetime",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["count"].fract() == 0.
        && p["count"] <= 32.
        && p["move_multiplier"] >= 1.
        && p.get("orbit_visual_radius")
            .is_none_or(|v| v.is_finite() && *v > 0.)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    (1..=6).all(|i| {
        p.get(&format!("damage{i}"))
            .is_some_and(|v| v.is_finite() && *v > 0.)
    }) && p
        .get("reduction")
        .is_some_and(|v| v.is_finite() && (0. ..=1.).contains(v))
}
pub struct Flock {
    ctx: CastContext,
    age: f64,
    started: bool,
    left: u8,
    launched: u8,
    releasing: bool,
    state_id: Option<StateId>,
}
impl Flock {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && values(&ctx.values) && ctx.values["count"] <= 6.).then_some(Self {
            ctx,
            age: 0.,
            started: false,
            left: 0,
            launched: 0,
            releasing: false,
            state_id: None,
        })
    }
}
impl State for Flock {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        if self.age >= self.ctx.values["orbit_seconds"] {
            return None;
        }
        let center = view.get(self.ctx.source)?.position()?;
        let count = view
            .get(self.ctx.source)?
            .unit()?
            .modifiers
            .bird_flocks
            .get(&self.state_id?)?
            .0;
        Some(AreaVisual {
            half_angle: None,
            center,
            radius: self
                .ctx
                .values
                .get("orbit_visual_radius")
                .copied()
                .unwrap_or(8.),
            progress: self.age / self.ctx.values["orbit_seconds"],
            visual: "flock_orbit",
            health: Some(count as f64),
            max_health: None,
            source: None,
        })
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(unit) = view.get(self.ctx.source).and_then(|s| s.unit()) else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        if unit.dynamic.health <= 0. {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let p = &self.ctx.values;
        let age = self.age + view.dt;
        let mut left = self.left;
        let mut launched = self.launched;
        let mut releasing = self.releasing;
        let mut out = Outcome::default();
        if !self.started {
            out.operations.push(TargetOperation {
                target: self.ctx.source,
                operation: Modification::RegisterBirdFlock {
                    count: p["count"] as u8,
                    reduction: p["reduction"],
                },
            });
            out.operations.push(TargetOperation {
                target: self.ctx.source,
                operation: Modification::Register {
                    id: 0,
                    value: Modifier::GroupedMoveSpeed {
                        group: ("protective_bird", 0),
                        multiplier: p["move_multiplier"],
                    },
                    control: false,
                },
            });
        }
        if !self.releasing && age + 1e-9 >= p["orbit_seconds"] {
            releasing = true;
            left = unit.modifiers.bird_flocks.get(&id).map_or(0, |g| g.0);
            out.operations.push(TargetOperation {
                target: self.ctx.source,
                operation: Modification::RemoveBirdFlock,
            });
            out.operations.push(TargetOperation {
                target: self.ctx.source,
                operation: Modification::RemoveModifier { id: 0 },
            });
        }
        if self.releasing
            && left > 0
            && age + 1e-9 >= p["orbit_seconds"] + (launched as f64 + 1.) * p["interval"]
        {
            left -= 1;
            let target = crate::targeting::ranked_combat_targets(
                view,
                unit.dynamic.position,
                unit.team,
                f64::MAX,
                |_, _| true,
                |kind| {
                    if matches!(kind, UnitKind::Player | UnitKind::Clone) {
                        0
                    } else {
                        1
                    }
                },
            )
            .first()
            .map(|c| c.id);
            if let Some(target) = target {
                launched += 1;
                out.spawn.push(Box::new(Shot {
                    ctx: self.ctx.clone(),
                    position: unit.dynamic.position,
                    origin: unit.dynamic.position,
                    target,
                    damage: p[&format!("damage{launched}")],
                    remaining: p["lifetime"],
                }));
            } else {
                // No target: remaining birds disappear instead of delaying indefinitely.
                left = 0;
            }
        }
        out.finish = releasing && left == 0;
        if !out.finish {
            out.own_update = Some(Box::new((age, left, launched, releasing, id)));
        }
        out
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<(f64, u8, u8, bool, StateId)>() {
            let (age, left, launched, releasing, id) = *v;
            (self.age, self.left, self.launched, self.releasing) = (age, left, launched, releasing);
            self.state_id = Some(id);
            self.started = true;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Shot {
    ctx: CastContext,
    position: Point,
    origin: Point,
    target: StateId,
    damage: f64,
    remaining: f64,
}
impl State for Shot {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn position(&self) -> Option<Point> {
        Some(self.position)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((self.position, self.ctx.team, "bird"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        if view.protected_from(self.target, self.ctx.team, self.origin) {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let Some(target) = view
            .get(self.target)
            .filter(|s| !s.is_dead() && s.tracking_target_available())
            .and_then(|s| {
                s.combat_target()
                    .map(|u| (u.dynamic.position, u.hit_radius))
                    .or_else(|| s.auxiliary_target().map(|u| (u.position, u.radius)))
            })
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let delta = (target.0 - self.position)
            .normalized()
            .unwrap_or(Point { x: 0., y: 0. })
            * (self.ctx.values["speed"] * view.dt);
        if let Some(t) = moving_circles_first_contact(
            self.position,
            delta,
            target.0,
            Point { x: 0., y: 0. },
            target.1,
        ) {
            let impact = self.position + delta * t;
            let operations = view
                .iter()
                .filter_map(|(id, s)| {
                    let (team, position, radius, alive) = if let Some(u) = s.combat_target() {
                        (
                            u.team,
                            u.dynamic.position,
                            u.hit_radius,
                            u.dynamic.health > 0.,
                        )
                    } else {
                        let u = s.auxiliary_target()?;
                        (u.team, u.position, u.radius, true)
                    };
                    (!s.is_dead()
                        && alive
                        && team != self.ctx.team
                        && !view.protected_from(id, self.ctx.team, self.origin)
                        && circles_intersect(impact, self.ctx.values["radius"], position, radius))
                    .then_some(TargetOperation {
                        target: id,
                        operation: Modification::Damage {
                            amount: self.damage,
                            source: Some(self.ctx.source),
                        },
                    })
                })
                .collect();
            Outcome {
                finish: true,
                operations,
                ..Outcome::default()
            }
        } else {
            let remaining = self.remaining - view.dt;
            Outcome {
                finish: remaining <= 0.,
                own_update: Some(Box::new((self.position + delta, remaining))),
                ..Outcome::default()
            }
        }
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<(Point, f64)>() {
            (self.position, self.remaining) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
