//! A piercing ground projectile creates independent timed ice zones.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation,
    UnitKind,
};
use crate::geometry::{circles_intersect, moving_circles_first_contact, Point};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

pub fn valid(v: &BTreeMap<String, f64>) -> bool {
    [
        "speed",
        "width",
        "area_radius",
        "area_duration",
        "slow_multiplier",
        "wizard_factor",
        "stun_duration",
        "max_hits",
    ]
    .iter()
    .all(|k| v.get(*k).is_some_and(|x| x.is_finite() && *x > 0.))
        && v["slow_multiplier"] <= 1.
        && v["wizard_factor"] <= 1.
        && v["max_hits"].fract() == 0.
        && v["max_hits"] <= 1000.
}
pub fn values(v: &BTreeMap<String, f64>) -> bool {
    ["initial_damage", "burst_damage"]
        .iter()
        .all(|k| v.get(*k).is_some_and(|x| x.is_finite() && *x >= 0.))
}
pub struct Freeze {
    ctx: CastContext,
    position: Point,
    direction: Point,
    hits: BTreeSet<StateId>,
}
impl Freeze {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let position = ctx.origin?;
        let direction = (ctx.target - position).normalized().unwrap_or(Point {
            x: ctx.facing.cos(),
            y: ctx.facing.sin(),
        });
        Some(Self {
            ctx,
            position,
            direction,
            hits: BTreeSet::new(),
        })
    }
}
impl State for Freeze {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        Some((self.position, self.ctx.team, "freeze_projectile"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let end = crate::geometry::clip_displacement(
            self.position,
            self.position + self.direction * (self.ctx.values["speed"] * view.dt),
            view.battlefield_bounds(),
        );
        let delta = end - self.position;
        let mut candidates = Vec::new();
        for (id, state) in view.iter() {
            let (team, height, position, radius, alive) = if let Some(unit) = state.combat_target()
            {
                (
                    unit.team,
                    unit.height,
                    unit.dynamic.position,
                    unit.hit_radius,
                    unit.dynamic.health > 0.,
                )
            } else if let Some(body) = state.auxiliary_target() {
                (body.team, body.height, body.position, body.radius, true)
            } else {
                continue;
            };
            if self.hits.contains(&id)
                || state.is_dead()
                || !alive
                || team == self.ctx.team
                || height != Height::Ground
                || view.protected_from(id, self.ctx.team, self.position)
            {
                continue;
            }
            if let Some(t) = moving_circles_first_contact(
                self.position,
                delta,
                position,
                Point { x: 0., y: 0. },
                self.ctx.values["width"] / 2. + radius,
            ) {
                candidates.push((t, id));
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut hits = self.hits.clone();
        let mut out = Outcome::default();
        for (t, target) in candidates {
            if hits.len() >= self.ctx.values["max_hits"] as usize {
                break;
            }
            hits.insert(target);
            out.operations.push(TargetOperation {
                target,
                operation: Modification::Damage {
                    amount: self.ctx.values["initial_damage"],
                    source: Some(self.ctx.source),
                },
            });
            out.spawn.push(Box::new(IceZone {
                ctx: self.ctx.clone(),
                center: self.position + delta * t,
                age: 0.,
                inside: BTreeMap::new(),
            }));
        }
        let ends = hits.len() >= self.ctx.values["max_hits"] as usize
            || delta.length() + 1e-9 < self.ctx.values["speed"] * view.dt;
        if ends {
            out.finish = true;
        } else {
            out.own_update = Some(Box::new((end, hits)));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Point, BTreeSet<StateId>)>() {
            (self.position, self.hits) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct IceZone {
    ctx: CastContext,
    center: Point,
    age: f64,
    inside: BTreeMap<StateId, f64>,
}
impl State for IceZone {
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
        Some(AreaVisual {
            half_angle: None,
            center: self.center,
            radius: self.ctx.values["area_radius"],
            progress: (self.age / self.ctx.values["area_duration"]).clamp(0., 1.),
            visual: "freeze_area",
            health: None,
            max_health: None,
            source: None,
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let age = self.age + view.dt;
        let breaking = age + 1e-9 >= self.ctx.values["area_duration"];
        let mut inside = BTreeMap::new();
        let mut out = Outcome::default();
        for (id, state) in view.iter() {
            let Some(unit) = state.unit() else { continue };
            if state.is_dead()
                || unit.dynamic.health <= 0.
                || unit.team == self.ctx.team
                || !circles_intersect(
                    self.center,
                    self.ctx.values["area_radius"],
                    unit.dynamic.position,
                    unit.hit_radius,
                )
            {
                continue;
            }
            let previous = self.inside.get(&id).copied().unwrap_or(0.);
            let elapsed = previous + view.dt;
            let protected =
                view.protected_from(id, self.ctx.team, self.ctx.origin.unwrap_or(self.center));
            if !protected {
                inside.insert(id, elapsed);
            }
            if breaking {
                out.operations.push(TargetOperation {
                    target: id,
                    operation: Modification::Damage {
                        amount: self.ctx.values["burst_damage"],
                        source: Some(self.ctx.source),
                    },
                });
                if !protected && !unit.effective().control_immune {
                    let duration = self.ctx.values["stun_duration"]
                        * if unit.kind == UnitKind::Player {
                            self.ctx.values["wizard_factor"]
                        } else {
                            1.
                        };
                    out.spawn.push(Box::new(IceStun {
                        target: id,
                        remaining: duration,
                        started: false,
                    }));
                }
            } else if !protected {
                let limit = if unit.kind == UnitKind::Player {
                    self.ctx.values["area_duration"] * self.ctx.values["wizard_factor"]
                } else {
                    f64::INFINITY
                };
                if previous < limit && elapsed + 1e-9 < limit {
                    out.operations.push(TargetOperation {
                        target: id,
                        operation: Modification::Register {
                            id: 0,
                            value: Modifier::GroupedMoveSpeed {
                                group: ("freezing_zone", 0),
                                multiplier: self.ctx.values["slow_multiplier"],
                            },
                            control: true,
                        },
                    });
                } else if previous < limit {
                    out.operations.push(TargetOperation {
                        target: id,
                        operation: Modification::RemoveModifier { id: 0 },
                    });
                }
            }
        }
        for &target in self.inside.keys() {
            if breaking || !inside.contains_key(&target) {
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::RemoveModifier { id: 0 },
                });
            }
        }
        if breaking {
            out.finish = true;
        } else {
            out.own_update = Some(Box::new((age, inside)));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, BTreeMap<StateId, f64>)>() {
            (self.age, self.inside) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
pub(crate) struct IceStun {
    target: StateId,
    remaining: f64,
    started: bool,
}
impl IceStun {
    pub(crate) fn new(target: StateId, remaining: f64) -> Self {
        Self {
            target,
            remaining,
            started: false,
        }
    }
}
impl State for IceStun {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome::default();
        let valid = view.get(self.target).is_some_and(|s| {
            !s.is_dead()
                && s.unit().is_some_and(|u| {
                    u.dynamic.health > 0.
                        && !u.effective().control_immune
                        && !u.effective().cold_immune
                })
        });
        let valid = valid
            && !view
                .iter()
                .any(|(_, state)| state.cold_immunity_owner() == Some(self.target));
        if !valid || self.remaining <= view.dt + 1e-9 {
            if self.started {
                for id in 0..4 {
                    out.operations.push(TargetOperation {
                        target: self.target,
                        operation: Modification::RemoveModifier { id },
                    });
                }
            }
            out.finish = true;
        } else {
            if !self.started {
                for (id, value) in [
                    (0, Modifier::FrozenMove),
                    (1, Modifier::FrozenCast),
                    (2, Modifier::FrozenAttack),
                    (3, Modifier::FrozenRescue),
                ] {
                    out.operations.push(TargetOperation {
                        target: self.target,
                        operation: Modification::Register {
                            id,
                            value,
                            control: true,
                        },
                    });
                }
                for operation in [
                    Modification::InterruptCast,
                    Modification::InterruptRescue,
                    Modification::TerminateMove,
                ] {
                    out.operations.push(TargetOperation {
                        target: self.target,
                        operation,
                    });
                }
            }
            out.own_update = Some(Box::new((self.remaining - view.dt, true)));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, bool)>() {
            (self.remaining, self.started) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
