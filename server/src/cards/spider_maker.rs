//! Each nest owns exactly its own hatch/death chain; spiders and poison outlive it.
use super::{CardEvent, CastContext};
use crate::attributes::{BaseAttributes, Modifier, Modifiers};
use crate::battle::{
    AreaVisual, BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation,
    Unit, UnitDynamic, UnitKind, UNIT_GRADE,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "visible_delay",
        "first_hatch",
        "next_hatch",
        "spider_radius",
        "spider_speed",
        "spider_attack_range",
        "spider_attack_period",
        "spider_attack_fixed",
        "spider_attack_windup",
        "poison_radius",
        "poison_interval",
        "poison_ticks",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["visible_delay"] <= p["first_hatch"]
        && p["poison_ticks"].fract() == 0.
        && p["poison_ticks"] <= 1000.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    [
        "max_hp",
        "hatch_cost",
        "spider_hp",
        "spider_damage",
        "poison_damage",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
#[derive(Clone, Copy)]
enum Phase {
    Timer(f64),
    Waiting,
}
pub struct Nest {
    ctx: CastContext,
    unit: Unit,
    age: f64,
    phase: Phase,
}
impl Nest {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let p = &ctx.values;
        let mut modifiers = Modifiers::default();
        modifiers.register(StateId(0), 51, Modifier::ControlImmune, false);
        let unit = Unit {
            base: BaseAttributes {
                max_health: p["max_hp"],
                move_speed: 0.,
                attack_speed: 0.,
                attack_damage: 0.,
                attack_range: 0.,
            },
            dynamic: UnitDynamic {
                position: ctx.target,
                facing: ctx.facing,
                health: p["max_hp"],
            },
            modifiers,
            team: ctx.team,
            kind: UnitKind::Structure,
            height: Height::Ground,
            hit_radius: p["radius"],
        };
        Some(Self {
            phase: Phase::Timer(p["first_hatch"]),
            ctx,
            unit,
            age: 0.,
        })
    }
}
impl State for Nest {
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
        (self.age + 1e-9 >= self.ctx.values["visible_delay"]).then_some("蜘蛛窝")
    }
    fn collision_profile(
        &self,
        _: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        Some(crate::collision::Profile {
            radius: self.unit.hit_radius,
            placement_radius: Some(self.unit.hit_radius),
            separates: true,
            accepts_displacement: false,
            special_stationary: true,
        })
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let age = self.age + view.dt;
        let mut phase = self.phase;
        let mut health = self.unit.dynamic.health;
        let mut out = Outcome::default();
        match self.phase {
            Phase::Timer(left) => {
                let left = left - view.dt;
                if left <= 1e-9 {
                    let mut ctx = self.ctx.clone();
                    ctx.effect_id = "nest_spider".into();
                    ctx.target = self.unit.dynamic.position;
                    ctx.origin = Some(self.unit.dynamic.position);
                    for (key, value) in [
                        ("radius", self.ctx.values["spider_radius"]),
                        ("move_speed", self.ctx.values["spider_speed"]),
                        ("attack_range", self.ctx.values["spider_attack_range"]),
                        ("attack_period", self.ctx.values["spider_attack_period"]),
                        ("attack_fixed", self.ctx.values["spider_attack_fixed"]),
                        ("attack_windup", self.ctx.values["spider_attack_windup"]),
                        ("spawn_windup", 0.),
                        ("visible_delay", 0.),
                        ("third_multiplier", 1.),
                        ("summon_team_limit", 1.),
                        ("max_hp", self.ctx.values["spider_hp"]),
                        ("damage", self.ctx.values["spider_damage"]),
                    ] {
                        ctx.values.insert(key.into(), value);
                    }
                    if let Some(inner) = super::troll::Troll::new(ctx) {
                        out.spawn.push(Box::new(NestSpider {
                            inner,
                            parent: id,
                            original: self.ctx.clone(),
                        }));
                        health = (health - self.ctx.values["hatch_cost"]).max(0.);
                        phase = Phase::Waiting;
                    }
                } else {
                    phase = Phase::Timer(left);
                }
            }
            Phase::Waiting => {
                if view
                    .events()
                    .any(|e| matches!(e,CardEvent::OwnedSummonDied{parent,..} if *parent==id))
                {
                    phase = Phase::Timer(self.ctx.values["next_hatch"]);
                }
            }
        }
        out.own_update = Some(Box::new((age, phase, health)));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, Phase, f64)>() {
            (self.age, self.phase, self.unit.dynamic.health) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct NestSpider {
    inner: super::troll::Troll,
    parent: StateId,
    original: CastContext,
}
impl State for NestSpider {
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
        self.inner.effect_context()
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn unit_visual_name(&self) -> Option<&'static str> {
        Some("巢穴蜘蛛")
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
    fn death_outcome(&self, id: StateId) -> Outcome {
        let center = self.inner.unit().unwrap().dynamic.position;
        let mut context = self.original.clone();
        context.origin = Some(center);
        context.target = center;
        context.source = id;
        context.invocation = super::Invocation::Effect;
        Outcome {
            finish: true,
            events: vec![CardEvent::OwnedSummonDied {
                parent: self.parent,
                unit: id,
            }],
            spawn: vec![Box::new(DeathPoison {
                ctx: context,
                center,
                source: id,
                age: 0.,
                ticks: 0,
            })],
            ..Outcome::default()
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct DeathPoison {
    ctx: CastContext,
    center: Point,
    source: StateId,
    age: f64,
    ticks: u32,
}
impl State for DeathPoison {
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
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
            radius: self.ctx.values["poison_radius"],
            progress: (self.ticks as f64 / self.ctx.values["poison_ticks"]).clamp(0., 1.),
            visual: "nest_poison",
            health: None,
            max_health: None,
            source: None,
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let age = self.age + view.dt;
        let mut ticks = self.ticks;
        let mut out = Outcome::default();
        while ticks < self.ctx.values["poison_ticks"] as u32
            && age + 1e-9 >= (ticks + 1) as f64 * self.ctx.values["poison_interval"]
        {
            ticks += 1;
            for target in crate::targeting::enemies_in_circle(
                view,
                self.center,
                self.ctx.team,
                self.ctx.values["poison_radius"],
                Some(self.center),
                |_, _| true,
            ) {
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: self.ctx.values["poison_damage"],
                        source: Some(self.source),
                    },
                });
            }
        }
        if ticks >= self.ctx.values["poison_ticks"] as u32 {
            out.finish = true;
        } else {
            out.own_update = Some(Box::new((age, ticks)));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, u32)>() {
            (self.age, self.ticks) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
