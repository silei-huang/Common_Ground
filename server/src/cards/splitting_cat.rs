//! Three independently owned feline stages; splitting replaces the living parent.
use super::{CastContext, Invocation};
use crate::battle::{BattleView, Grade, Outcome, State, StateId, Unit, UNIT_GRADE};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    super::troll::valid(p)
        && [
            "projectile_speed",
            "middle_radius",
            "small_radius",
            "split_distance",
            "split_angle",
            "child_activation",
        ]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    super::troll::values(p)
        && ["middle_hp", "small_hp"]
            .iter()
            .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub struct Feline {
    inner: super::troll::Troll,
    ctx: CastContext,
    stage: u8,
}
impl Feline {
    pub fn new(ctx: CastContext) -> Option<Self> {
        Self::stage(ctx, 0)
    }
    fn stage(ctx: CastContext, stage: u8) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        Some(Self {
            inner: super::troll::Troll::new(ctx.clone())?,
            ctx,
            stage,
        })
    }
}
impl State for Feline {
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
        self.stage == 0
    }
    fn unit_visual_name(&self) -> Option<&'static str> {
        self.inner.unit_visual_name().map(|_| match self.stage {
            0 => "大猫",
            1 => "中猫",
            _ => "小猫",
        })
    }
    fn collision_profile(
        &self,
        p: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        self.inner.collision_profile(p)
    }
    fn autonomous_displacement(&self, id: StateId, view: &BattleView<'_>) -> Point {
        let unit = self.inner.unit().unwrap();
        if self.stage < 2
            && unit.dynamic.health > 0.
            && unit.dynamic.health <= unit.base.max_health * 0.5
        {
            Point { x: 0., y: 0. }
        } else {
            self.inner.autonomous_displacement(id, view)
        }
    }
    fn collision_committed_update(&self, u: Box<dyn Any + Send>) -> Box<dyn Any + Send> {
        self.inner.collision_committed_update(u)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let unit = self.inner.unit().unwrap();
        if self.stage < 2
            && unit.dynamic.health > 0.
            && unit.dynamic.health <= unit.base.max_health * 0.5
        {
            let mut out = Outcome {
                finish: true,
                ..Outcome::default()
            };
            for sign in [-1., 1.] {
                let angle = unit.dynamic.facing
                    + std::f64::consts::PI
                    + sign * self.ctx.values["split_angle"];
                let mut ctx = self.ctx.clone();
                ctx.origin = Some(unit.dynamic.position);
                ctx.target = view.battlefield_bounds().clamp(
                    unit.dynamic.position
                        + Point {
                            x: angle.cos(),
                            y: angle.sin(),
                        } * ctx.values["split_distance"],
                );
                ctx.facing = unit.dynamic.facing;
                ctx.invocation = Invocation::Effect;
                let next = self.stage + 1;
                ctx.values.insert(
                    "max_hp".into(),
                    self.ctx.values[if next == 1 { "middle_hp" } else { "small_hp" }],
                );
                ctx.values.insert(
                    "radius".into(),
                    self.ctx.values[if next == 1 {
                        "middle_radius"
                    } else {
                        "small_radius"
                    }],
                );
                ctx.values
                    .insert("spawn_windup".into(), self.ctx.values["child_activation"]);
                ctx.values.insert("visible_delay".into(), 0.);
                if let Some(child) = Self::stage(ctx, next) {
                    out.spawn.push(Box::new(child));
                }
            }
            out
        } else {
            self.inner.step(id, view)
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        self.inner.apply_update(u)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
