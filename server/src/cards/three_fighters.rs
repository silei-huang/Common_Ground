//! Three separately simulated companions linked to one committed health pool.
use super::CastContext;
use crate::battle::{BattleView, Grade, Outcome, State, StateId, Unit, UNIT_GRADE};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    super::troll::valid(p)
        && [
            "formation_forward",
            "formation_side",
            "leader_speed",
            "aide_speed",
            "leader_radius",
            "aide_radius",
            "leader_range",
            "aide_range",
            "leader_period",
            "aide_period",
            "leader_fixed",
            "aide_fixed",
            "projectile_speed",
            "intercept_radius",
            "aide_visible_1",
            "aide_visible_2",
        ]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["aide_visible_1"] <= p["spawn_windup"]
        && p["aide_visible_2"] <= p["spawn_windup"]
        && ["leader", "aide"].iter().all(|prefix| {
            crate::attack::AttackTiming::cycle(
                p["attack_windup"],
                p[&format!("{prefix}_period")],
                p[&format!("{prefix}_fixed")],
            )
            .valid()
        })
}
pub struct Trio(CastContext);
impl Trio {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && super::troll::values(&ctx.values) && ctx.origin.is_some())
            .then_some(Self(ctx))
    }
}
impl State for Trio {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let origin = self.0.origin.unwrap();
        let d = (self.0.target - origin).normalized().unwrap_or(Point {
            x: self.0.facing.cos(),
            y: self.0.facing.sin(),
        });
        let n = Point { x: -d.y, y: d.x };
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        for member in 0..3 {
            let mut ctx = self.0.clone();
            let leader = member == 0;
            ctx.effect_id = if leader {
                "three_fighters_leader"
            } else {
                "three_fighters_aide"
            }
            .into();
            let pos = if leader {
                ctx.target
            } else {
                ctx.target
                    + d * ctx.values["formation_forward"]
                    + n * (ctx.values["formation_side"] * if member == 1 { 1. } else { -1. })
            };
            ctx.target = view.battlefield_bounds().clamp(pos);
            let prefix = if leader { "leader" } else { "aide" };
            for key in ["speed", "radius", "range", "period", "fixed"] {
                let dest = match key {
                    "speed" => "move_speed",
                    "range" => "attack_range",
                    "period" => "attack_period",
                    "fixed" => "attack_fixed",
                    _ => key,
                };
                let value = ctx.values[&format!("{prefix}_{key}")];
                ctx.values.insert(dest.into(), value);
            }
            ctx.values.insert(
                "visible_delay".into(),
                if leader {
                    ctx.values["visible_delay"]
                } else if member == 1 {
                    ctx.values["aide_visible_1"]
                } else {
                    ctx.values["aide_visible_2"]
                },
            );
            if let Some(inner) = super::troll::Troll::new(ctx.clone()) {
                out.spawn.push(Box::new(Member {
                    inner,
                    ctx,
                    group: id,
                }));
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
struct Member {
    inner: super::troll::Troll,
    ctx: CastContext,
    group: StateId,
}
impl State for Member {
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn unit(&self) -> Option<&Unit> {
        self.inner.unit()
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        self.inner.unit_mut()
    }
    fn shared_health_group(&self) -> Option<StateId> {
        Some(self.group)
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
        self.inner.autonomous_displacement(id, view)
    }
    fn collision_committed_update(&self, u: Box<dyn Any + Send>) -> Box<dyn Any + Send> {
        self.inner.collision_committed_update(u)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        self.inner.step(id, view)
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
