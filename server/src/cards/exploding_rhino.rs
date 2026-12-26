//! A charging summon followed by the shared ground-unit AI.
use super::CastContext;
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation, Unit,
    UnitKind, VisualEffect, UNIT_GRADE,
};
use crate::geometry::{moving_circles_first_contact, Point};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    super::troll::valid(p)
        && [
            "charge_speed",
            "charge_duration",
            "blast_radius",
            "stun_duration",
            "growth",
        ]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p.get("prefer_wizard") == Some(&1.)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    super::troll::values(p)
        && p.get("magic_damage")
            .is_some_and(|v| v.is_finite() && *v > 0.)
}
pub struct Rhino {
    inner: super::troll::Troll,
    ctx: CastContext,
    charging: bool,
    age: f64,
}
enum Update {
    Charge {
        age: f64,
        position: Point,
        facing: f64,
        finished: bool,
    },
    Normal(Box<dyn Any + Send>),
}
impl Rhino {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        Some(Self {
            inner: super::troll::Troll::new(ctx.clone())?,
            ctx,
            charging: true,
            age: 0.,
        })
    }
    fn target(&self, view: &BattleView<'_>) -> Option<(StateId, Point, f64)> {
        let u = self.inner.unit()?;
        let pos = u.dynamic.position;
        let mut candidates = crate::targeting::ranked_combat_targets(
            view,
            pos,
            u.team,
            f64::MAX,
            |_, h| h == Height::Ground,
            |k| {
                if matches!(k, UnitKind::Player | UnitKind::Clone) {
                    0
                } else {
                    1
                }
            },
        );
        if let Some(forced) = crate::targeting::nearest_forced_target(&u.modifiers, view, pos) {
            candidates.retain(|c| c.id == forced);
        }
        let c = candidates.first()?;
        let state = view.get(c.id)?;
        let (target, radius) = if let Some(target) = state.combat_target() {
            (target.dynamic.position, target.hit_radius)
        } else {
            let target = state.auxiliary_target()?;
            (target.position, target.radius)
        };
        let radius = state
            .effective_collision_profile(view.config().collision)
            .map_or(radius, |profile| profile.radius);
        Some((c.id, target, radius))
    }
    fn desired(&self, view: &BattleView<'_>) -> Point {
        let Some(unit) = self.inner.unit() else {
            return Point { x: 0., y: 0. };
        };
        if unit.effective().block_move {
            return Point { x: 0., y: 0. };
        }
        self.target(view)
            .and_then(|(_, position, _)| (position - unit.dynamic.position).normalized())
            .map_or(Point { x: 0., y: 0. }, |d| {
                d * (crate::attributes::effective_move_speed(
                    self.ctx.values["charge_speed"],
                    unit.effective().move_speed_multiplier,
                ) * view.dt)
            })
    }
    /// Navigation chooses a preferred target; contact may be with another
    /// enemy body encountered along the swept path.
    fn first_contact(&self, view: &BattleView<'_>, origin: Point, delta: Point) -> Option<f64> {
        let own_radius = self
            .effective_collision_profile(view.config().collision)
            .map_or(self.inner.unit()?.hit_radius, |profile| profile.radius);
        view.iter()
            .filter_map(|(id, state)| {
                let (team, height, position, hit_radius, alive) =
                    if let Some(unit) = state.combat_target() {
                        (
                            unit.team,
                            unit.height,
                            unit.dynamic.position,
                            unit.hit_radius,
                            unit.dynamic.health > 0.,
                        )
                    } else {
                        let body = state.auxiliary_target()?;
                        (body.team, body.height, body.position, body.radius, true)
                    };
                if team == self.ctx.team
                    || height != Height::Ground
                    || !alive
                    || state.is_dead()
                    || view.protected_from(id, self.ctx.team, origin)
                {
                    return None;
                }
                let radius = state
                    .effective_collision_profile(view.config().collision)
                    .map_or(hit_radius, |profile| profile.radius);
                let other_delta = if let Some(other) = state.as_any().downcast_ref::<Rhino>() {
                    if other.charging {
                        other.desired(view)
                    } else {
                        other.inner.autonomous_displacement(id, view)
                    }
                } else {
                    state.autonomous_displacement(id, view)
                };
                moving_circles_first_contact(
                    origin,
                    delta,
                    position,
                    other_delta,
                    own_radius + radius,
                )
            })
            .min_by(f64::total_cmp)
    }
}
impl State for Rhino {
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn unit(&self) -> Option<&Unit> {
        self.inner.unit()
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        self.inner.unit_mut()
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn unit_visual_name(&self) -> Option<&'static str> {
        self.inner.unit_visual_name()
    }
    fn collision_profile(
        &self,
        p: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        self.inner.collision_profile(p)
    }
    fn autonomous_displacement(&self, id: StateId, view: &BattleView<'_>) -> Point {
        if self.charging {
            self.desired(view)
        } else {
            self.inner.autonomous_displacement(id, view)
        }
    }
    fn collision_committed_update(&self, u: Box<dyn Any + Send>) -> Box<dyn Any + Send> {
        match u.downcast::<Update>() {
            Ok(v) => match *v {
                Update::Charge {
                    age,
                    facing,
                    finished,
                    ..
                } => Box::new(Update::Charge {
                    age,
                    position: self.inner.unit().unwrap().dynamic.position,
                    facing,
                    finished,
                }),
                Update::Normal(u) => {
                    Box::new(Update::Normal(self.inner.collision_committed_update(u)))
                }
            },
            Err(u) => u,
        }
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        if !self.charging {
            let mut out = self.inner.step(id, view);
            if let Some(u) = out.own_update.take() {
                out.own_update = Some(Box::new(Update::Normal(u)));
            }
            return out;
        }
        let unit = self.inner.unit().unwrap();
        let origin = unit.dynamic.position;
        let delta = self.desired(view);
        let contact = self.first_contact(view, origin, delta);
        let elapsed = self.age + view.dt;
        let trigger = contact.is_some() || elapsed + 1e-9 >= self.ctx.values["charge_duration"];
        let charge_time = contact
            .map_or(elapsed, |t| self.age + view.dt * t)
            .min(self.ctx.values["charge_duration"]);
        let facing = delta
            .normalized()
            .map_or(unit.dynamic.facing, |d| d.y.atan2(d.x));
        let mut out = Outcome::default();
        if trigger {
            out.spawn.push(Box::new(Blast {
                ctx: self.ctx.clone(),
                source: id,
                charge_time,
            }));
        }
        out.own_update = Some(Box::new(Update::Charge {
            age: elapsed,
            position: origin + delta,
            facing,
            finished: trigger,
        }));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<Update>() {
            match *v {
                Update::Charge {
                    age,
                    position,
                    facing,
                    finished,
                } => {
                    self.age = age;
                    let unit = self.inner.unit_mut().unwrap();
                    unit.dynamic.position = position;
                    unit.dynamic.facing = facing;
                    if finished {
                        self.charging = false;
                    }
                }
                Update::Normal(u) => self.inner.apply_update(u),
            }
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Blast {
    ctx: CastContext,
    source: StateId,
    charge_time: f64,
}
impl State for Blast {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(unit) = view
            .get(self.source)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let center = unit.dynamic.position;
        let amount = super::invocation_damage(
            &self.ctx,
            (self.ctx.values["magic_damage"] * (1. + self.ctx.values["growth"] * self.charge_time))
                .round(),
        );
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        out.visuals.push(VisualEffect {
            id: 0,
            kind: "sand_impact",
            origin: center,
            direction: Point { x: 0., y: 0. },
            width: self.ctx.values["blast_radius"],
            tick: 0,
            amount: 0.,
        });
        out.operations.push(TargetOperation {
            target: self.source,
            operation: Modification::Damage {
                amount,
                source: Some(self.source),
            },
        });
        for target in crate::targeting::enemies_in_circle(
            view,
            center,
            self.ctx.team,
            self.ctx.values["blast_radius"],
            Some(center),
            |_, height| height == Height::Ground,
        ) {
            out.operations.push(TargetOperation {
                target,
                operation: Modification::Damage {
                    amount,
                    source: Some(self.source),
                },
            });
            if view
                .get(target)
                .and_then(|s| s.unit())
                .is_some_and(|u| !u.effective().control_immune)
            {
                out.spawn.push(Box::new(super::status::Stun::new(
                    target,
                    self.ctx.values["stun_duration"],
                )));
            }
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
