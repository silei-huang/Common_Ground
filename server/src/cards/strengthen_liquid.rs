//! Thrown swelling area and separate, refreshable target buffs.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team,
};
use crate::geometry::{circles_intersect, Point};
use std::{any::Any, collections::BTreeMap};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "speed",
        "radius",
        "area_base",
        "area_per_level",
        "buff_duration",
        "move_multiplier",
        "attack_multiplier",
        "collision_multiplier",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && ["splash_delay", "expand_delay"]
            .iter()
            .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v >= 0.))
        && p["move_multiplier"] >= 1.
        && p["attack_multiplier"] >= 1.
        && p["collision_multiplier"] >= 1.
}
pub struct Swell {
    ctx: CastContext,
    start: Point,
    travel: f64,
    age: f64,
}
impl Swell {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) {
            return None;
        }
        let start = ctx.origin?;
        let travel = start.distance(ctx.target) / ctx.values["speed"];
        let duration = ctx.values["area_base"] + ctx.level as f64 * ctx.values["area_per_level"];
        if !travel.is_finite() || !duration.is_finite() {
            return None;
        }
        Some(Self {
            ctx,
            start,
            travel,
            age: 0.,
        })
    }
    fn start_time(&self) -> f64 {
        self.travel + self.ctx.values["splash_delay"] + self.ctx.values["expand_delay"]
    }
    fn end_time(&self) -> f64 {
        self.start_time()
            + self.ctx.values["area_base"]
            + self.ctx.level as f64 * self.ctx.values["area_per_level"]
    }
    fn active(&self) -> bool {
        self.age + 1e-9 >= self.start_time() && self.age < self.end_time() - 1e-9
    }
}
impl State for Swell {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        (self.age < self.travel).then(|| {
            let t = if self.travel > 0. {
                self.age / self.travel
            } else {
                1.
            };
            (
                self.start + (self.ctx.target - self.start) * t,
                self.ctx.team,
                "swell_projectile",
            )
        })
    }
    fn area_visual(&self, _: &BattleView<'_>) -> Option<AreaVisual> {
        self.active().then_some(AreaVisual {
            half_angle: None,
            center: self.ctx.target,
            radius: self.ctx.values["radius"],
            progress: 0.,
            visual: "swell_area",
            health: None,
            max_health: None,
            source: None,
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let age = self.age + view.dt;
        let mut out = Outcome::default();
        if age + 1e-9 >= self.start_time() && self.age < self.end_time() {
            for (id, state) in view.iter() {
                let Some(unit) = state.unit() else { continue };
                if state.is_dead()
                    || !state.can_be_auto_target()
                    || unit.dynamic.health <= 0.
                    || unit.team != self.ctx.team
                    || !circles_intersect(
                        self.ctx.target,
                        self.ctx.values["radius"],
                        unit.dynamic.position,
                        unit.hit_radius,
                    )
                {
                    continue;
                }
                let exists = view.iter().any(|(_, s)| {
                    s.as_any()
                        .downcast_ref::<SwellBuff>()
                        .is_some_and(|b| b.target == id)
                });
                if !exists {
                    out.spawn.push(Box::new(SwellBuff {
                        target: id,
                        team: self.ctx.team,
                        remaining: self.ctx.values["buff_duration"],
                        duration: self.ctx.values["buff_duration"],
                        move_multiplier: self.ctx.values["move_multiplier"],
                        attack_multiplier: self.ctx.values["attack_multiplier"],
                        collision_multiplier: self.ctx.values["collision_multiplier"],
                        started: false,
                    }));
                }
            }
        }
        if age + 1e-9 >= self.end_time() {
            out.finish = true;
        } else {
            out.own_update = Some(Box::new(age));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(age) = u.downcast::<f64>() {
            self.age = *age;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct SwellBuff {
    target: StateId,
    team: Team,
    remaining: f64,
    duration: f64,
    move_multiplier: f64,
    attack_multiplier: f64,
    collision_multiplier: f64,
    started: bool,
}
/// Snapshot only the active swelling effect, not unrelated source modifiers.
#[derive(Clone, Copy)]
pub(crate) struct InheritedSwell {
    team: Team,
    remaining: f64,
    duration: f64,
    move_multiplier: f64,
    attack_multiplier: f64,
    collision_multiplier: f64,
}
pub(crate) fn inheritance(view: &BattleView<'_>, source: StateId) -> Option<InheritedSwell> {
    view.iter().find_map(|(_, state)| {
        let buff = state.as_any().downcast_ref::<SwellBuff>()?;
        (buff.target == source && buff.started && buff.remaining > 0.).then_some(InheritedSwell {
            team: buff.team,
            remaining: buff.remaining,
            duration: buff.duration,
            move_multiplier: buff.move_multiplier,
            attack_multiplier: buff.attack_multiplier,
            collision_multiplier: buff.collision_multiplier,
        })
    })
}
impl InheritedSwell {
    pub(crate) fn into_state(self, target: StateId) -> Box<dyn State> {
        Box::new(SwellBuff {
            target,
            team: self.team,
            remaining: self.remaining,
            duration: self.duration,
            move_multiplier: self.move_multiplier,
            attack_multiplier: self.attack_multiplier,
            collision_multiplier: self.collision_multiplier,
            started: false,
        })
    }
}
impl State for SwellBuff {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        // Simultaneous area contact and inherited creation may enqueue the same
        // target in one Grade. Preserve one independently owned buff State.
        if view.iter().any(|(other, state)| {
            other < id
                && state
                    .as_any()
                    .downcast_ref::<SwellBuff>()
                    .is_some_and(|buff| buff.target == self.target)
        }) {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let Some(unit) = view
            .get(self.target)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let inside = view.iter().any(|(_, s)| {
            s.as_any().downcast_ref::<Swell>().is_some_and(|a| {
                a.active()
                    && a.ctx.team == self.team
                    && circles_intersect(
                        a.ctx.target,
                        a.ctx.values["radius"],
                        unit.dynamic.position,
                        unit.hit_radius,
                    )
            })
        });
        let remaining = if inside {
            self.duration
        } else {
            self.remaining - view.dt
        };
        if remaining <= 1e-9 {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let mut out = Outcome {
            own_update: Some(Box::new(remaining)),
            ..Outcome::default()
        };
        if !self.started {
            for (id, value) in [
                (
                    0,
                    Modifier::GroupedMoveSpeed {
                        group: ("strengthen_liquid", 0),
                        multiplier: self.move_multiplier,
                    },
                ),
                (
                    1,
                    Modifier::GroupedAttackSpeed {
                        group: "strengthen_liquid",
                        multiplier: self.attack_multiplier,
                    },
                ),
                (
                    2,
                    Modifier::CollisionScale {
                        group: "strengthen_liquid",
                        multiplier: self.collision_multiplier,
                    },
                ),
            ] {
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation: Modification::Register {
                        id,
                        value,
                        control: false,
                    },
                });
            }
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<f64>() {
            self.remaining = *v;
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
