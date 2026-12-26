//! Throwable gift box: the box, attached control, and explosion have separate lifetimes.
use super::CastContext;
use crate::attributes::{BaseAttributes, Modifier, Modifiers};
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation, Unit,
    UnitDynamic, UnitKind, VisualEffect, UNIT_GRADE,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "speed",
        "radius",
        "pickup_radius",
        "blast_radius",
        "ground_lifetime",
        "pull_speed",
        "post_unwrap",
        "layer_1",
        "layer_2",
        "layer_3",
        "layer_4",
        "layer_5",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|x| x.is_finite() && *x > 0.))
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["max_hp", "damage"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|x| x.is_finite() && *x > 0.))
}
pub struct Throw {
    ctx: CastContext,
    position: Point,
}
impl Throw {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && values(&ctx.values)).then(|| Self {
            position: ctx.origin.unwrap_or(ctx.target),
            ctx,
        })
    }
}
impl State for Throw {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        Some((self.position, self.ctx.team, "gift_box_throw"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let delta = self.ctx.target - self.position;
        let distance = delta.length();
        let step = self.ctx.values["speed"] * view.dt;
        if distance > step && distance > 0. {
            return Outcome {
                own_update: Some(Box::new(self.position + delta * (step / distance))),
                ..Outcome::default()
            };
        }
        let mut modifiers = Modifiers::default();
        modifiers.register(StateId(0), 51, Modifier::ControlImmune, false);
        let unit = Unit {
            base: BaseAttributes {
                max_health: self.ctx.values["max_hp"],
                move_speed: 0.,
                attack_speed: 0.,
                attack_damage: 0.,
                attack_range: 0.,
            },
            dynamic: UnitDynamic {
                position: self.ctx.target,
                facing: self.ctx.facing,
                health: self.ctx.values["max_hp"],
            },
            modifiers,
            team: self.ctx.team,
            kind: UnitKind::Structure,
            height: Height::Ground,
            hit_radius: self.ctx.values["radius"],
        };
        Outcome {
            finish: true,
            spawn: vec![Box::new(Gift {
                ctx: self.ctx.clone(),
                unit,
                ground_age: 0.,
                target: None,
            })],
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(p) = update.downcast::<Point>() {
            self.position = *p;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Gift {
    ctx: CastContext,
    unit: Unit,
    ground_age: f64,
    target: Option<StateId>,
}
struct GiftUpdate {
    position: Point,
    age: f64,
    target: Option<StateId>,
}
impl State for Gift {
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn unit(&self) -> Option<&Unit> {
        Some(&self.unit)
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        Some(&mut self.unit)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn unit_visual_name(&self) -> Option<&'static str> {
        Some("礼物盒")
    }
    fn collision_profile(
        &self,
        _: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        None
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        if let Some(target) = self.target {
            let released = view.events().any(|event| matches!(event, super::CardEvent::BattleOperation { target, operation: "gift_release", .. } if *target == id));
            if released
                || view
                    .get(target)
                    .is_none_or(|s| s.is_dead() || s.unit().is_none_or(|u| u.dynamic.health <= 0.))
            {
                return Outcome {
                    own_update: Some(Box::new(GiftUpdate {
                        position: self.unit.dynamic.position,
                        age: 0.,
                        target: None,
                    })),
                    ..Outcome::default()
                };
            }
            let pos = view
                .get(target)
                .and_then(|s| s.unit())
                .map_or(self.unit.dynamic.position, |u| u.dynamic.position);
            return Outcome {
                own_update: Some(Box::new(GiftUpdate {
                    position: pos,
                    age: self.ground_age,
                    target: self.target,
                })),
                ..Outcome::default()
            };
        }
        let mut candidates: Vec<_> = view
            .iter()
            .filter_map(|(target, state)| {
                let unit = state.unit()?;
                let distance = unit.dynamic.position.distance(self.unit.dynamic.position);
                (state.player_identity().is_some()
                    && !state.is_dead()
                    && unit.dynamic.health > 0.
                    && unit.team != self.ctx.team
                    && !unit.effective().control_immune
                    && distance <= self.ctx.values["pickup_radius"] + unit.hit_radius
                    && !view.protected_from(target, self.ctx.team, self.unit.dynamic.position))
                .then_some((target, distance))
            })
            .collect();
        candidates.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        if let Some((target, _)) = candidates.first().copied() {
            let mut seed = view.config().battle_seed.unwrap_or(0)
                ^ id.0.wrapping_mul(0x9e3779b97f4a7c15)
                ^ view.tick();
            let layers = 2 + super::chain::pick(&mut seed, 4);
            let duration: f64 = (1..=layers)
                .map(|n| self.ctx.values[&format!("layer_{n}")])
                .sum();
            return Outcome {
                own_update: Some(Box::new(GiftUpdate {
                    position: self.unit.dynamic.position,
                    age: self.ground_age,
                    target: Some(target),
                })),
                spawn: vec![Box::new(Bind {
                    ctx: self.ctx.clone(),
                    gift: id,
                    target,
                    remaining: duration,
                    post: self.ctx.values["post_unwrap"],
                    started: false,
                    unlocked: false,
                })],
                ..Outcome::default()
            };
        }
        let age = self.ground_age + view.dt;
        if age + 1e-9 >= self.ctx.values["ground_lifetime"] {
            return Outcome {
                finish: true,
                spawn: vec![Box::new(Explosion {
                    ctx: self.ctx.clone(),
                    center: self.unit.dynamic.position,
                })],
                ..Outcome::default()
            };
        }
        Outcome {
            own_update: Some(Box::new(GiftUpdate {
                position: self.unit.dynamic.position,
                age,
                target: None,
            })),
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(u) = update.downcast::<GiftUpdate>() {
            self.unit.dynamic.position = u.position;
            self.ground_age = u.age;
            self.target = u.target;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Bind {
    ctx: CastContext,
    gift: StateId,
    target: StateId,
    remaining: f64,
    post: f64,
    started: bool,
    unlocked: bool,
}
#[derive(Clone, Copy)]
struct BindUpdate {
    remaining: f64,
    post: f64,
    started: bool,
    unlocked: bool,
}
impl State for Bind {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn permits_owned_forced_move(&self, view: &BattleView<'_>) -> bool {
        !self.unlocked
            && view
                .get(self.gift)
                .is_some_and(|s| !s.is_dead() && s.unit().is_some_and(|u| u.dynamic.health > 0.))
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome::default();
        let valid_gift = view
            .get(self.gift)
            .is_some_and(|s| !s.is_dead() && s.unit().is_some_and(|u| u.dynamic.health > 0.));
        let target = view
            .get(self.target)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.);
        if !valid_gift || target.is_none() || target.is_some_and(|u| u.effective().control_immune) {
            if self.started && !self.unlocked {
                for modifier in 0..4 {
                    out.operations.push(TargetOperation {
                        target: self.target,
                        operation: Modification::RemoveModifier { id: modifier },
                    });
                }
            }
            if valid_gift {
                out.events.push(super::CardEvent::BattleOperation {
                    context: self.ctx.clone(),
                    target: self.gift,
                    operation: "gift_release",
                });
            }
            out.finish = true;
            return out;
        }
        let target = target.unwrap();
        let mut next = BindUpdate {
            remaining: self.remaining,
            post: self.post,
            started: true,
            unlocked: self.unlocked,
        };
        if !self.started {
            for (modifier, value) in [
                (0, Modifier::BlockMove),
                (1, Modifier::BlockCast),
                (2, Modifier::BlockAttack),
                (3, Modifier::BlockRescue),
            ] {
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation: Modification::Register {
                        id: modifier,
                        value,
                        control: true,
                    },
                });
            }
            for operation in [
                Modification::InterruptRescue,
                Modification::InterruptCast,
                Modification::TerminateMove,
                Modification::InterruptKnockback,
            ] {
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation,
                });
            }
            let from = target.dynamic.position;
            let to = Point {
                x: view.battlefield_bounds().max.x * 0.5,
                y: from.y,
            };
            let distance = from.distance(to);
            if distance > 1e-9 {
                if let Some(motion) = crate::movement::ForcedMove::new(
                    self.target,
                    from,
                    to,
                    distance / self.ctx.values["pull_speed"],
                ) {
                    out.spawn.push(Box::new(
                        motion
                            .with_source(self.ctx.owner, "controlling_box")
                            .within_own_half()
                            .while_alive(id),
                    ));
                }
            }
        }
        if !self.unlocked {
            next.remaining = (self.remaining - view.dt).max(0.);
            if next.remaining <= 1e-9 {
                for modifier in 0..4 {
                    out.operations.push(TargetOperation {
                        target: self.target,
                        operation: Modification::RemoveModifier { id: modifier },
                    });
                }
                next.unlocked = true;
            }
        } else {
            next.post = (self.post - view.dt).max(0.);
            if next.post <= 1e-9 {
                out.spawn.push(Box::new(Explosion {
                    ctx: self.ctx.clone(),
                    center: target.dynamic.position,
                }));
                out.operations.push(TargetOperation {
                    target: self.gift,
                    operation: Modification::Clear,
                });
                out.finish = true;
            }
        }
        out.own_update = Some(Box::new(next));
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(u) = update.downcast::<BindUpdate>() {
            self.remaining = u.remaining;
            self.post = u.post;
            self.started = u.started;
            self.unlocked = u.unlocked;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Explosion {
    ctx: CastContext,
    center: Point,
}
impl State for Explosion {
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
        let operations = crate::targeting::enemies_in_circle(
            view,
            self.center,
            self.ctx.team,
            self.ctx.values["blast_radius"],
            self.ctx.origin,
            |_, _| true,
        )
        .into_iter()
        .map(|target| TargetOperation {
            target,
            operation: Modification::Damage {
                amount: self.ctx.values["damage"],
                source: Some(self.ctx.source),
            },
        })
        .collect();
        Outcome {
            operations,
            visuals: vec![VisualEffect {
                id: 0,
                kind: "gift_box_impact",
                origin: self.center,
                direction: Point { x: 0., y: 0. },
                width: self.ctx.values["blast_radius"],
                tick: 0,
                amount: 0.,
            }],
            finish: true,
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
