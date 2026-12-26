//! TeleportingCompanion companion: an independent follower and resource provider.
use super::CastContext;
use crate::attributes::{BaseAttributes, Modifiers};
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation, Unit,
    UnitDynamic, UnitKind, UNIT_GRADE,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "visible_delay",
        "first",
        "period",
        "follow_speed",
        "follow_distance",
        "cost0",
        "cost1",
        "cost2",
        "cost3",
        "cost4",
    ]
    .iter()
    .all(|key| p.get(*key).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("max_hp").is_some_and(|v| v.is_finite() && *v > 0.)
}
pub struct TeleportingCompanion {
    ctx: CastContext,
    unit: Unit,
    age: f64,
    count: u32,
    activated: bool,
}
impl TeleportingCompanion {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let p = &ctx.values;
        let unit = Unit {
            base: BaseAttributes {
                max_health: p["max_hp"],
                move_speed: p["follow_speed"],
                attack_speed: 0.,
                attack_damage: 0.,
                attack_range: 0.,
            },
            dynamic: UnitDynamic {
                position: ctx.target,
                facing: ctx.facing,
                health: p["max_hp"],
            },
            modifiers: Modifiers::default(),
            team: ctx.team,
            kind: UnitKind::Companion,
            height: Height::Ground,
            hit_radius: p["radius"],
        };
        Some(Self {
            ctx,
            unit,
            age: 0.,
            count: 0,
            activated: false,
        })
    }
}
impl State for TeleportingCompanion {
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
    fn unit_visual_name(&self) -> Option<&'static str> {
        (self.age + 1e-9 >= self.ctx.values["visible_delay"]).then_some("teleporting_companion")
    }
    fn collision_profile(
        &self,
        _: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        Some(crate::collision::Profile {
            radius: self.ctx.values["radius"],
            placement_radius: Some(self.ctx.values["radius"]),
            separates: true,
            accepts_displacement: true,
            special_stationary: false,
        })
    }
    fn autonomous_displacement(&self, _: StateId, view: &BattleView<'_>) -> Point {
        if self.age + 1e-9 < self.ctx.values["visible_delay"] || self.unit.effective().block_move {
            return Point { x: 0., y: 0. };
        }
        let Some(owner) = view
            .get(self.ctx.source)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            return Point { x: 0., y: 0. };
        };
        let delta = owner.dynamic.position - self.unit.dynamic.position;
        let distance = delta.length();
        delta.normalized().unwrap_or(Point { x: 0., y: 0. })
            * (distance - self.ctx.values["follow_distance"]).max(0.).min(
                self.unit.base.move_speed * self.unit.effective().move_speed_multiplier * view.dt,
            )
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let age = self.age + view.dt;
        let mut count = self.count;
        let mut activated = self.activated;
        let mut out = Outcome::default();
        if !activated && age + 1e-9 >= self.ctx.values["visible_delay"] {
            activated = true;
            out.spawn.push(Box::new(ProviderAction {
                partner: id,
                source: self.ctx.source,
                owner: self.ctx.owner,
                activate: true,
                cost: 0.,
            }));
        }
        while age + 1e-9 >= self.ctx.values["first"] + f64::from(count) * self.ctx.values["period"]
            && count < 10000
        {
            let tier = (count / 5).min(4);
            let cost =
                (self.unit.base.max_health * self.ctx.values[&format!("cost{tier}")]).round();
            count += 1;
            out.spawn.push(Box::new(ProviderAction {
                partner: id,
                source: self.ctx.source,
                owner: self.ctx.owner,
                activate: false,
                cost,
            }));
        }
        out.own_update = Some(Box::new((age, count, activated)));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, u32, bool)>() {
            (self.age, self.count, self.activated) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct ProviderAction {
    partner: StateId,
    source: StateId,
    owner: usize,
    activate: bool,
    cost: f64,
}
impl State for ProviderAction {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        if !view
            .get(self.partner)
            .is_some_and(|s| s.unit().is_some_and(|u| u.dynamic.health > 0.))
        {
            return out;
        }
        if view
            .get(self.source)
            .is_some_and(|s| s.player_identity() == Some(self.owner))
        {
            out.operations.push(TargetOperation {
                target: self.source,
                operation: if self.activate {
                    Modification::RegisterApparitionProvider {
                        provider: self.partner,
                        minimum_moves: 6,
                    }
                } else {
                    Modification::AddMoves { amount: 1 }
                },
            });
        }
        if !self.activate {
            out.operations.push(TargetOperation {
                target: self.partner,
                operation: Modification::HealthCost { amount: self.cost },
            });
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
