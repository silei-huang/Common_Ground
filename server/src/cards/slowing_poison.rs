//! Original poison and its two bounded generations of independently living spiders.
use super::{CardEvent, CastContext, Invocation};
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation,
    UNIT_GRADE,
};
use crate::geometry::Point;
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "duration",
        "interval",
        "ticks",
        "slow",
        "child_radius",
        "grandchild_radius",
        "child_area_radius",
        "child_interval",
        "child_ticks",
        "spider_speed",
        "spider_range",
        "spider_period",
        "spider_fixed",
        "spider_windup",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["slow"] <= 1.
        && p["ticks"].fract() == 0.
        && p["child_ticks"].fract() == 0.
        && p["ticks"] <= 1000.
        && p["child_ticks"] <= 1000.
        && p.get("tick_growth")
            .is_none_or(|v| v.is_finite() && *v >= 0.)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["damage", "spider_hp", "spider_damage"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub struct Poison {
    ctx: CastContext,
    center: Point,
    generation: u8,
    age: f64,
    ticks: u32,
    inside: BTreeSet<StateId>,
}
impl Poison {
    #[cfg(test)]
    pub(crate) fn first_hit_due(&self, dt: f64) -> bool {
        self.generation == 0
            && self.ticks == 0
            && self.age + dt + 1e-9 >= self.ctx.values["interval"]
    }
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && values(&ctx.values)).then(|| Self {
            center: ctx.target,
            ctx,
            generation: 0,
            age: 0.,
            ticks: 0,
            inside: BTreeSet::new(),
        })
    }
    fn child(ctx: CastContext, center: Point, generation: u8) -> Self {
        Self {
            ctx,
            center,
            generation,
            age: 0.,
            ticks: 0,
            inside: BTreeSet::new(),
        }
    }
}
impl State for Poison {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        self.generation == 0
    }
    fn area_visual(&self, _: &BattleView<'_>) -> Option<AreaVisual> {
        Some(AreaVisual {
            half_angle: None,
            center: self.center,
            radius: if self.generation == 0 {
                self.ctx.values["radius"]
            } else {
                self.ctx.values["child_area_radius"]
            },
            progress: 0.,
            visual: "nest_poison",
            health: None,
            max_health: None,
            source: None,
        })
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let p = &self.ctx.values;
        let original = self.generation == 0;
        let radius = if original {
            p["radius"]
        } else {
            p["child_area_radius"]
        };
        let interval = if original {
            p["interval"]
        } else {
            p["child_interval"]
        };
        let limit = if original {
            p["ticks"] as u32
        } else {
            p["child_ticks"] as u32
        };
        let lifetime = if original {
            p["duration"]
        } else {
            interval * f64::from(limit)
        };
        let age = self.age + view.dt;
        let mut ticks = self.ticks;
        let mut out = Outcome::default();
        let hits = crate::targeting::enemies_in_circle(
            view,
            self.center,
            self.ctx.team,
            radius,
            Some(self.center),
            |_, height| height == Height::Ground,
        );
        let inside: BTreeSet<_> = if original {
            hits.iter()
                .copied()
                .filter(|id| {
                    view.get(*id)
                        .and_then(|s| s.unit())
                        .is_some_and(|u| !u.effective().control_immune)
                })
                .collect()
        } else {
            BTreeSet::new()
        };
        for &target in inside.difference(&self.inside) {
            out.operations.push(TargetOperation {
                target,
                operation: Modification::Register {
                    id: 0,
                    value: Modifier::GroupedMoveSpeed {
                        group: ("slowing_poison", 0),
                        multiplier: p["slow"],
                    },
                    control: true,
                },
            });
        }
        for &target in self.inside.difference(&inside) {
            out.operations.push(TargetOperation {
                target,
                operation: Modification::RemoveModifier { id: 0 },
            });
        }
        let mut candidates = BTreeSet::new();
        while ticks < limit && age + 1e-9 >= f64::from(ticks + 1) * interval {
            let amount = if original {
                (p["damage"]
                    * (1. + p.get("tick_growth").copied().unwrap_or(0.1) * f64::from(ticks)))
                .round()
            } else {
                p["damage"]
            };
            ticks += 1;
            for &target in &hits {
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: super::invocation_damage(&self.ctx, amount),
                        source: Some(self.ctx.source),
                    },
                });
                if self.generation < 2
                    && !view
                        .get(target)
                        .is_some_and(|state| state.as_any().is::<super::afterimage::Afterimage>())
                {
                    candidates.insert(target);
                }
            }
        }
        if !candidates.is_empty() {
            out.spawn.push(Box::new(KillVerifier {
                emitter: id,
                ctx: self.ctx.clone(),
                generation: self.generation,
                candidates,
            }));
        }
        if age + 1e-9 >= lifetime {
            out.finish = true;
        } else {
            out.own_update = Some(Box::new((age, ticks, inside)));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, u32, BTreeSet<StateId>)>() {
            (self.age, self.ticks, self.inside) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct KillVerifier {
    emitter: StateId,
    ctx: CastContext,
    generation: u8,
    candidates: BTreeSet<StateId>,
}
impl State for KillVerifier {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        let mut awarded = BTreeSet::new();
        for event in view.events() {
            let (target, center) = match event {
                CardEvent::AuxiliaryTargetDefeated {
                    emitter,
                    target,
                    position,
                    ..
                } if *emitter == self.emitter => (*target, *position),
                CardEvent::DamageResolved {
                    emitter,
                    target,
                    before,
                    after,
                    credit_eligible: true,
                    ..
                } if *emitter == self.emitter
                    && *before > 0.
                    && *after <= 0.
                    && !view.get(*target).is_some_and(|s| {
                        !s.is_dead() && s.unit().is_some_and(|u| u.dynamic.health > 0.)
                    }) =>
                {
                    let Some(center) = view.events().find_map(|event| match event {
                        CardEvent::UnitDefeated {
                            target: victim,
                            position,
                        } if victim == target => Some(*position),
                        _ => None,
                    }) else {
                        continue;
                    };
                    (*target, center)
                }
                _ => continue,
            };
            if !self.candidates.contains(&target) || !awarded.insert(target) {
                continue;
            }
            let mut ctx = self.ctx.clone();
            ctx.effect_id = "poison_spider".into();
            ctx.target = center;
            ctx.origin = Some(center);
            ctx.invocation = Invocation::Effect;
            for (k, v) in [
                (
                    "radius",
                    if self.generation == 0 {
                        ctx.values["child_radius"]
                    } else {
                        ctx.values["grandchild_radius"]
                    },
                ),
                ("move_speed", ctx.values["spider_speed"]),
                ("attack_range", ctx.values["spider_range"]),
                ("attack_period", ctx.values["spider_period"]),
                ("attack_fixed", ctx.values["spider_fixed"]),
                ("attack_windup", ctx.values["spider_windup"]),
                ("spawn_windup", 0.),
                ("visible_delay", 0.),
                ("third_multiplier", 1.),
                ("summon_team_limit", 1.),
                ("max_hp", ctx.values["spider_hp"]),
                ("damage", ctx.values["spider_damage"]),
            ] {
                ctx.values.insert(k.into(), v);
            }
            if let Some(inner) = super::troll::Troll::new(ctx) {
                out.spawn.push(Box::new(PoisonSpider {
                    inner,
                    original: self.ctx.clone(),
                    generation: self.generation + 1,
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
struct PoisonSpider {
    inner: super::troll::Troll,
    original: CastContext,
    generation: u8,
}
impl State for PoisonSpider {
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn unit(&self) -> Option<&crate::battle::Unit> {
        self.inner.unit()
    }
    fn unit_mut(&mut self) -> Option<&mut crate::battle::Unit> {
        self.inner.unit_mut()
    }
    fn effect_context(&self) -> Option<&CastContext> {
        self.inner.effect_context()
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn unit_visual_name(&self) -> Option<&'static str> {
        Some(if self.generation == 1 {
            "剧毒蜘蛛"
        } else {
            "剧毒小蜘蛛"
        })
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
    fn death_outcome(&self, _: StateId) -> Outcome {
        let center = self.inner.unit().unwrap().dynamic.position;
        let mut ctx = self.original.clone();
        ctx.origin = Some(center);
        ctx.target = center;
        ctx.invocation = Invocation::Effect;
        Outcome {
            finish: true,
            spawn: vec![Box::new(Poison::child(ctx, center, self.generation))],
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
