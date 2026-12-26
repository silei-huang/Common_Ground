//! Independent protective dome. Battle redirects eligible external damage to it.
use super::CastContext;
use crate::attributes::{BaseAttributes, Modifiers};
use crate::battle::{
    AreaVisual, BattleView, Grade, Height, Outcome, State, StateId, Team, Unit, UnitDynamic,
    UnitKind,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    ["radius", "decay_interval", "decay_fraction"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["decay_fraction"] <= 1.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("health").is_some_and(|v| v.is_finite() && *v > 0.)
}
pub struct Dome {
    ctx: CastContext,
    target: Unit,
    age: f64,
    decays: u64,
}
impl Dome {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        Some(Self {
            target: Unit {
                base: BaseAttributes {
                    max_health: ctx.values["health"],
                    move_speed: 0.,
                    attack_speed: 0.,
                    attack_damage: 0.,
                    attack_range: 0.,
                },
                dynamic: UnitDynamic {
                    position: ctx.target,
                    facing: 0.,
                    health: ctx.values["health"],
                },
                modifiers: Modifiers::default(),
                team: ctx.team,
                kind: UnitKind::Structure,
                height: Height::Ground,
                hit_radius: ctx.values["radius"],
            },
            ctx,
            age: 0.,
            decays: 0,
        })
    }
}
impl State for Dome {
    fn unit_visual_name(&self) -> Option<&'static str> {
        Some("big_shield")
    }
    fn grade(&self) -> Grade {
        Grade(1)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn combat_target(&self) -> Option<&Unit> {
        (self.target.dynamic.health > 0.).then_some(&self.target)
    }
    fn position(&self) -> Option<Point> {
        self.combat_target().map(|unit| unit.dynamic.position)
    }
    fn is_shield_target(&self) -> bool {
        true
    }
    fn barrier(&self) -> Option<(Point, Team, f64, f64)> {
        (self.target.dynamic.health > 0.).then_some((
            self.ctx.target,
            self.ctx.team,
            self.ctx.values["radius"],
            self.target.dynamic.health,
        ))
    }
    fn damage_barrier(&mut self, amount: f64) -> Option<(Point, f64)> {
        if !amount.is_finite() || amount < 0. || self.target.dynamic.health <= 0. {
            return None;
        }
        let before = self.target.dynamic.health;
        self.target.dynamic.health = (before - amount).max(0.);
        Some((self.ctx.target, before - self.target.dynamic.health))
    }
    fn area_visual(&self, _: &BattleView<'_>) -> Option<AreaVisual> {
        (self.target.dynamic.health > 0.).then_some(AreaVisual {
            half_angle: None,
            source: None,
            health: Some(self.target.dynamic.health),
            max_health: Some(self.ctx.values["health"]),
            center: self.ctx.target,
            radius: self.ctx.values["radius"],
            progress: (self.target.dynamic.health / self.ctx.values["health"]).clamp(0., 1.),
            visual: "big_shield",
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let age = self.age + view.dt;
        let mut count = self.decays;
        let mut hp = self.target.dynamic.health;
        let mut out = Outcome::default();
        let interval = self.ctx.values["decay_interval"];
        let amount = (self.ctx.values["health"] * self.ctx.values["decay_fraction"]).round();
        while age + 1e-9 >= (count + 1) as f64 * interval && hp > 0. {
            count += 1;
            hp = (hp - amount).max(0.);
            out.visuals.push(crate::battle::VisualEffect {
                id: 0,
                kind: "damage",
                origin: self.ctx.target,
                direction: Point { x: 0., y: 0. },
                width: 0.,
                tick: 0,
                amount,
            });
        }
        out.finish = hp <= 0.;
        out.own_update = Some(Box::new((age, count, hp)));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, u64, f64)>() {
            (self.age, self.decays, self.target.dynamic.health) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
