//! Persistent forward wind region. Each entrant receives one bounded motion;
//! periodic damage is independent of the control lifecycle.
use super::CastContext;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use crate::geometry::{oriented_rect_circle_intersect, Point};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "width",
        "length",
        "lifetime",
        "interval",
        "push_speed",
        "shield_multiplier",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["shield_multiplier"] >= 1.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage").is_some_and(|v| v.is_finite() && *v >= 0.)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Member {
    Active,
    Waiting,
    Completed,
}
#[derive(Clone)]
struct Progress {
    age: f64,
    next_damage: f64,
    members: BTreeMap<StateId, Member>,
}
pub struct BlowingWind {
    ctx: CastContext,
    origin: Point,
    direction: Point,
    progress: Progress,
}
impl BlowingWind {
    pub fn new(mut ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let origin = ctx.origin?;
        let direction = (ctx.target - origin).normalized().unwrap_or(Point {
            x: ctx.facing.cos(),
            y: ctx.facing.sin(),
        });
        let interval = ctx.values["interval"];
        ctx.runtime.shield_damage =
            super::ShieldDamagePolicy::Amplified(ctx.values["shield_multiplier"]);
        Some(Self {
            ctx,
            origin,
            direction,
            progress: Progress {
                age: 0.,
                next_damage: interval,
                members: BTreeMap::new(),
            },
        })
    }
}
impl State for BlowingWind {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn area_visual(&self, _: &BattleView<'_>) -> Option<AreaVisual> {
        Some(AreaVisual {
            half_angle: None,
            center: self.origin,
            radius: self.ctx.values["width"] * 0.5,
            progress: (self.progress.age / self.ctx.values["lifetime"]).clamp(0., 1.),
            visual: "blowing_wind",
            health: None,
            max_health: None,
            source: Some(self.origin + self.direction * self.ctx.values["length"]),
        })
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let p = &self.ctx.values;
        let mut next = self.progress.clone();
        let mut out = Outcome::default();
        next.age = (next.age + view.dt).min(p["lifetime"]);
        let center = self.origin + self.direction * (p["length"] * 0.5);
        let half = Point {
            x: p["length"] * 0.5,
            y: p["width"] * 0.5,
        };
        let angle = self.direction.y.atan2(self.direction.x);
        let due = next.age + 1e-9 >= next.next_damage;
        let mut inside = BTreeMap::new();
        for (target, state) in view.iter() {
            if let Some((position, team, radius, _)) = state.barrier() {
                if due
                    && team != self.ctx.team
                    && oriented_rect_circle_intersect(center, half, angle, position, radius)
                {
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::Damage {
                            amount: p["damage"],
                            source: Some(self.ctx.source),
                        },
                    });
                }
                continue;
            }
            // Auxiliary bodies can receive damage without being Units. They
            // have no ordinary movement state to submit a forced move to.
            if let Some(body) = state.auxiliary_target() {
                if due
                    && !state.is_dead()
                    && body.team != self.ctx.team
                    && !view.protected_from(target, self.ctx.team, self.origin)
                    && oriented_rect_circle_intersect(
                        center,
                        half,
                        angle,
                        body.position,
                        body.radius,
                    )
                {
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::Damage {
                            amount: p["damage"],
                            source: Some(self.ctx.source),
                        },
                    });
                }
                continue;
            }
            let Some(unit) = state.combat_target() else {
                continue;
            };
            if state.is_dead()
                || unit.dynamic.health <= 0.
                || unit.team == self.ctx.team
                || !oriented_rect_circle_intersect(
                    center,
                    half,
                    angle,
                    unit.dynamic.position,
                    unit.hit_radius,
                )
                || view.protected_from(target, self.ctx.team, self.origin)
            {
                continue;
            }
            let previous = self.progress.members.get(&target).copied();
            let mut own_control = false;
            let mut other_control = false;
            for (_, state) in view.iter() {
                let Some(control) = state.as_any().downcast_ref::<crate::movement::ForcedMove>()
                else {
                    continue;
                };
                if control.target() != target || control.reject_pending(view) {
                    continue;
                }
                if control.region_owner() == Some(id) {
                    own_control = true;
                } else {
                    other_control = true;
                }
            }
            let immune = unit.effective().control_immune;
            let phase = if immune {
                Member::Waiting
            } else {
                match previous {
                    None => Member::Waiting,
                    Some(Member::Active) if own_control => Member::Active,
                    Some(Member::Active) if other_control => Member::Waiting,
                    Some(Member::Active) => Member::Completed,
                    Some(phase) => phase,
                }
            };
            let mut phase = phase;
            if phase == Member::Waiting
                && !immune
                && (!other_control || previous.is_none())
                && next.age < p["lifetime"]
            {
                let along = (unit.dynamic.position - self.origin).dot(self.direction);
                let remaining = (p["length"] + unit.hit_radius - along).max(0.);
                let duration = (remaining / p["push_speed"]).min(p["lifetime"] - next.age);
                if let Some(motion) = crate::movement::ForcedMove::new(
                    target,
                    unit.dynamic.position,
                    unit.dynamic.position + self.direction * (duration * p["push_speed"]),
                    duration,
                ) {
                    let motion = motion
                        .relative()
                        .with_source(self.ctx.owner, "blowing_wind")
                        .while_inside(id, center, half, angle);
                    let motion = if unit.kind == UnitKind::Player {
                        motion.within_own_half()
                    } else {
                        motion
                    };
                    out.spawn.push(Box::new(motion));
                    phase = Member::Active;
                } else {
                    phase = Member::Completed;
                }
            }
            inside.insert(target, phase);
            if due {
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: p["damage"],
                        source: Some(self.ctx.source),
                    },
                });
            }
        }
        next.members = inside;
        if due {
            next.next_damage += p["interval"];
        }
        out.finish = next.age + 1e-9 >= p["lifetime"];
        out.own_update = Some(Box::new(next));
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
