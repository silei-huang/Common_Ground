//! Egg and hatchling: normal Unit lifecycle, with deferred regeneration and fire.
use super::{CardEvent, CastContext};
use crate::attributes::{BaseAttributes, Modifiers};
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation, Unit,
    UnitDynamic, UnitKind, UNIT_GRADE,
};
use crate::geometry::Point;
use rand::{Rng, SeedableRng};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "dragon_radius",
        "move_speed",
        "attack_range",
        "attack_period",
        "attack_fixed",
        "attack_windup",
        "spawn_windup",
        "visible_delay",
        "third_multiplier",
        "projectile_speed",
        "fire_speed",
        "fire_radius",
        "fire_delay",
        "fire_interval",
        "initial_fraction",
        "regen_fraction",
        "stop_fraction",
    ]
    .iter()
    .all(|k| {
        p.get(*k).is_some_and(|v| {
            v.is_finite() && *v > 0.
                || *v == 0. && matches!(*k, "attack_windup" | "spawn_windup" | "visible_delay")
        })
    }) && p.get("initial_fraction").is_some_and(|v| *v <= 1.)
        && super::troll::valid(p)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["max_hp", "dragon_hp", "damage", "magic_damage"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub struct Egg {
    ctx: CastContext,
    unit: Unit,
    started: bool,
    damage: f64,
}
impl Egg {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let p = &ctx.values;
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
                health: (p["max_hp"] * p["initial_fraction"]).round(),
            },
            modifiers: Modifiers::default(),
            team: ctx.team,
            kind: UnitKind::Animal,
            height: Height::Ground,
            hit_radius: p["radius"],
        };
        Some(Self {
            ctx,
            unit,
            started: false,
            damage: 0.,
        })
    }
}
impl State for Egg {
    fn five_cost_animal_strengthener_castle_adds_health(&self) -> bool {
        true
    }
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
        Some(
            if self.damage > self.unit.base.max_health * self.ctx.values["stop_fraction"] + 1e-9 {
                "龙蛋（恢复停止）"
            } else {
                "龙蛋"
            },
        )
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
        let mut out = Outcome::default();
        let damage = self.damage + received_damage(view, id);
        if self.unit.dynamic.health >= self.unit.base.max_health {
            let mut ctx = self.ctx.clone();
            ctx.effect_id = "hatched_dragon".into();
            ctx.target = self.unit.dynamic.position;
            ctx.values
                .insert("max_hp".into(), self.ctx.values["dragon_hp"]);
            ctx.values
                .insert("radius".into(), self.ctx.values["dragon_radius"]);
            if let Some(dragon) = Dragon::new(ctx) {
                out.spawn.push(Box::new(dragon));
                out.finish = true;
            }
        } else if !self.started {
            out.spawn.push(Box::new(Regen {
                target: id,
                elapsed: 0.,
            }));
        }
        if !out.finish {
            out.own_update = Some(Box::new((true, damage)));
        }
        out
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<(bool, f64)>() {
            (self.started, self.damage) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Regen {
    target: StateId,
    elapsed: f64,
}
fn received_damage(view: &BattleView<'_>, id: StateId) -> f64 {
    view.events()
        .filter_map(|event| match event {
            CardEvent::DamageResolved {
                target,
                before,
                after,
                ..
            } if *target == id => Some((before - after).max(0.)),
            _ => None,
        })
        .sum()
}
impl State for Regen {
    fn grade(&self) -> Grade {
        Grade(1)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(egg) = view
            .get(self.target)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.as_any().downcast_ref::<Egg>())
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        if egg.unit.dynamic.health <= 0. {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let damage = egg.damage + received_damage(view, self.target);
        let stopped = damage > egg.unit.base.max_health * egg.ctx.values["stop_fraction"] + 1e-9;
        let mut elapsed = self.elapsed + view.dt;
        let mut out = Outcome::default();
        if elapsed + 1e-9 >= 1. {
            elapsed -= 1.;
            if !stopped {
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation: Modification::Heal {
                        amount: (egg.unit.base.max_health * egg.ctx.values["regen_fraction"])
                            .round(),
                        source: None,
                    },
                });
            }
        }
        out.own_update = Some(Box::new(elapsed));
        out
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<f64>() {
            self.elapsed = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Dragon {
    inner: super::troll::Troll,
    ctx: CastContext,
    started: bool,
}
impl Dragon {
    fn new(ctx: CastContext) -> Option<Self> {
        Some(Self {
            inner: super::troll::Troll::new(ctx.clone())?,
            ctx,
            started: false,
        })
    }
}
impl State for Dragon {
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
        Some("孵化幼龙")
    }
    fn collision_profile(
        &self,
        p: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        self.inner.collision_profile(p)
    }
    fn autonomous_displacement(&self, id: StateId, v: &BattleView<'_>) -> Point {
        self.inner.autonomous_displacement(id, v)
    }
    fn collision_committed_update(&self, v: Box<dyn Any + Send>) -> Box<dyn Any + Send> {
        match v.downcast::<(Option<Box<dyn Any + Send>>, bool)>() {
            Ok(v) => Box::new((v.0.map(|x| self.inner.collision_committed_update(x)), v.1)),
            Err(v) => v,
        }
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = self.inner.step(id, view);
        if !self.started {
            out.spawn.push(Box::new(Breath {
                source: id,
                ctx: self.ctx.clone(),
                remaining: self.ctx.values["fire_delay"],
                shots: 0,
                seed: self.ctx.instance_id.unwrap_or(0) ^ id.0,
            }));
        }
        out.own_update = Some(Box::new((out.own_update.take(), true)));
        out
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<(Option<Box<dyn Any + Send>>, bool)>() {
            let (inner, started) = *v;
            if let Some(inner) = inner {
                self.inner.apply_update(inner)
            }
            self.started = started;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Breath {
    source: StateId,
    ctx: CastContext,
    remaining: f64,
    shots: u8,
    seed: u64,
}
impl State for Breath {
    fn grade(&self) -> Grade {
        Grade(2)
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
        if self.remaining > view.dt + 1e-9 {
            return Outcome {
                own_update: Some(Box::new((self.remaining - view.dt, self.shots, self.seed))),
                ..Outcome::default()
            };
        }
        let candidates = crate::targeting::ranked_combat_targets(
            view,
            unit.dynamic.position,
            unit.team,
            f64::MAX,
            |_, _| true,
            |_| 0,
        );
        let mut rng = rand::rngs::StdRng::seed_from_u64(self.seed);
        let mut out = Outcome::default();
        if !candidates.is_empty() {
            let c = &candidates[rng.random_range(0..candidates.len())];
            if let Some(position) = view.get(c.id).and_then(|s| s.position()) {
                out.spawn.push(Box::new(Fire {
                    source: self.source,
                    team: unit.team,
                    position: unit.dynamic.position,
                    destination: position,
                    speed: self.ctx.values["fire_speed"],
                    radius: self.ctx.values["fire_radius"],
                    damage: self.ctx.values["magic_damage"],
                }));
            }
        }
        let shots = self.shots + 1;
        out.finish = shots == 3;
        if !out.finish {
            out.own_update = Some(Box::new((
                self.ctx.values["fire_interval"],
                shots,
                rng.random::<u64>(),
            )))
        }
        out
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<(f64, u8, u64)>() {
            (self.remaining, self.shots, self.seed) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Fire {
    source: StateId,
    team: crate::battle::Team,
    position: Point,
    destination: Point,
    speed: f64,
    radius: f64,
    damage: f64,
}
impl State for Fire {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        Some((self.position, self.team, "dragon_orb"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let d = self.destination - self.position;
        let n = d.length();
        if n <= self.speed * view.dt + 1e-9 {
            Outcome {
                operations: crate::targeting::enemies_in_circle(
                    view,
                    self.destination,
                    self.team,
                    self.radius,
                    Some(self.position),
                    |_, _| true,
                )
                .into_iter()
                .map(|target| TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: self.damage,
                        source: Some(self.source),
                    },
                })
                .collect(),
                visuals: vec![crate::battle::VisualEffect {
                    id: 0,
                    kind: "dragon_fire_impact",
                    origin: self.destination,
                    direction: Point { x: 0., y: 0. },
                    width: self.radius,
                    tick: 0,
                    amount: 0.,
                }],
                finish: true,
                ..Outcome::default()
            }
        } else {
            Outcome {
                own_update: Some(Box::new(self.position + d * (self.speed * view.dt / n))),
                ..Outcome::default()
            }
        }
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<Point>() {
            self.position = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
