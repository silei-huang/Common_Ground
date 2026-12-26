//! DamageIncreaser queues accepted player cards and owns independent casting actions.
use super::{CardEvent, CastContext, Invocation};
use crate::battle::{BattleView, Grade, Outcome, State, StateId, UnitKind};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    super::troll::valid(p)
        && [
            "projectile_speed",
            "intercept_radius",
            "entry_delay",
            "action_duration",
            "cast_interval",
            "polymorph_speed",
            "duration",
            "wizard_factor",
            "slow",
            "bonus_multiplier",
            "statue_radius",
            "statue_speed",
            "statue_range",
            "statue_period",
            "statue_fixed",
            "statue_windup",
            "statue_spawn_windup",
        ]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["wizard_factor"] <= 1.
        && p["slow"] <= 1.
        && p["cast_interval"] >= p["action_duration"]
        && crate::attack::AttackTiming::cycle(
            p["statue_windup"],
            p["statue_period"],
            p["statue_fixed"],
        )
        .valid()
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    super::troll::values(p)
        && ["damage_cap", "statue_hp", "statue_damage"]
            .iter()
            .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
#[derive(Clone, Default)]
struct Progress {
    spawned: bool,
    actor: Option<StateId>,
    age: f64,
    entry_done: bool,
    pending: u32,
    action: Option<f64>,
    cooldown: f64,
    successful: u8,
    seed: u64,
}
pub struct DamageIncreaser {
    ctx: CastContext,
    progress: Progress,
}
impl DamageIncreaser {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && values(&ctx.values)).then_some(Self {
            ctx,
            progress: Progress::default(),
        })
    }
}
fn enemies(view: &BattleView<'_>, ctx: &CastContext, origin: Point) -> Vec<StateId> {
    view.iter()
        .filter_map(|(id, s)| {
            let unit = s.unit()?;
            (unit.team != ctx.team
                && unit.kind != UnitKind::Companion
                && !s.is_dead()
                && unit.dynamic.health > 0.
                && !unit.effective().invisible
                && !view.protected_from(id, ctx.team, origin))
            .then_some(id)
        })
        .collect()
}
fn polymorph_context(ctx: &CastContext, source: StateId, origin: Point) -> CastContext {
    let mut c = ctx.clone();
    c.source = source;
    c.origin = Some(origin);
    c.invocation = Invocation::Effect;
    c.values.insert("bonus_multiplier".into(), 1.5);
    c
}
impl State for DamageIncreaser {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn action_lock_owner(&self) -> Option<StateId> {
        if self.progress.action.is_some() {
            self.progress.actor
        } else {
            None
        }
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut next = self.progress.clone();
        let mut out = Outcome::default();
        if !next.spawned {
            if let Some(actor) = super::troll::Troll::new(self.ctx.clone()) {
                out.spawn.push(Box::new(actor));
            }
            next.spawned = true;
            next.seed = view.config().battle_seed.unwrap_or(0)
                ^ (self.ctx.owner as u64).wrapping_mul(0x9e3779b97f4a7c15)
                ^ self.ctx.instance_id.unwrap_or(0);
        }
        if next.actor.is_none() {
            next.actor = view.iter().find_map(|(id, s)| {
                (s.unit().is_some()
                    && s.effect_context().is_some_and(|c| {
                        c.kind == self.ctx.kind
                            && c.instance_id == self.ctx.instance_id
                            && c.owner == self.ctx.owner
                    }))
                .then_some(id)
            });
        }
        let previous = view
            .inputs_after_companion_acceptance(self.ctx.owner, self.ctx.instance_id)
            .filter(|_| !self.progress.spawned);
        for event in previous.chain(view.events()) {
            if let CardEvent::PlayerCardAccepted(c, _) = event {
                if c.owner == self.ctx.owner && c.invocation == Invocation::PlayerCard {
                    next.pending = next.pending.saturating_add(1);
                }
            }
        }
        let Some(actor) = next.actor else {
            out.own_update = Some(Box::new(next));
            return out;
        };
        let Some(unit) = view
            .get(actor)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            out.finish = true;
            return out;
        };
        next.age += view.dt;
        next.cooldown = (next.cooldown - view.dt).max(0.);
        let origin = unit.dynamic.position;
        if !next.entry_done && next.age + 1e-9 >= self.ctx.values["entry_delay"] {
            for target in enemies(view, &self.ctx, origin) {
                out.spawn
                    .push(Box::new(super::bouncing_control::Control::new(
                        polymorph_context(&self.ctx, actor, origin),
                        target,
                    )));
            }
            next.entry_done = true;
        }
        if let Some(left) = next.action {
            if unit.effective().block_cast || unit.effective().block_attack {
                next.action = None;
            } else if left > view.dt + 1e-9 {
                next.action = Some(left - view.dt);
            } else {
                next.action = None;
                let candidates = enemies(view, &self.ctx, origin);
                if !candidates.is_empty() {
                    if next.successful >= 8 {
                        for target in candidates {
                            out.spawn
                                .push(Box::new(super::bouncing_control::Control::new(
                                    polymorph_context(&self.ctx, actor, origin),
                                    target,
                                )));
                        }
                        let mut statue = self.ctx.clone();
                        statue.effect_id = "damage_increaser_statue".into();
                        statue.target = origin;
                        for (to, from) in [
                            ("max_hp", "statue_hp"),
                            ("damage", "statue_damage"),
                            ("radius", "statue_radius"),
                            ("move_speed", "statue_speed"),
                            ("attack_range", "statue_range"),
                            ("attack_period", "statue_period"),
                            ("attack_fixed", "statue_fixed"),
                            ("attack_windup", "statue_windup"),
                            ("spawn_windup", "statue_spawn_windup"),
                        ] {
                            statue.values.insert(to.into(), self.ctx.values[from]);
                        }
                        statue.values.insert("visible_delay".into(), 0.);
                        if let Some(s) = super::troll::Troll::new(statue) {
                            out.spawn.push(Box::new(s));
                        }
                        next.successful = 0;
                    } else {
                        let target =
                            candidates[super::chain::pick(&mut next.seed, candidates.len())];
                        out.spawn.push(Box::new(Bolt {
                            ctx: polymorph_context(&self.ctx, actor, origin),
                            position: origin,
                            target,
                            remaining: 10.,
                        }));
                        next.successful += 1;
                    }
                    next.cooldown = self.ctx.values["cast_interval"];
                }
            }
        } else if next.entry_done
            && next.pending > 0
            && next.cooldown <= self.ctx.values["action_duration"] + 1e-9
            && !unit.effective().block_cast
            && !unit.effective().block_attack
        {
            next.pending -= 1;
            next.action = Some(self.ctx.values["action_duration"]);
        }
        out.own_update = Some(Box::new(next));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(p) = u.downcast::<Progress>() {
            self.progress = *p;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Bolt {
    ctx: CastContext,
    position: Point,
    target: StateId,
    remaining: f64,
}
impl State for Bolt {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        Some((self.position, self.ctx.team, "damage_increaser_bolt"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(target) = view
            .get(self.target)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| {
                u.dynamic.health > 0. && u.team != self.ctx.team && u.kind != UnitKind::Companion
            })
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let delta = target.dynamic.position - self.position;
        let distance = delta.length();
        let travel = self.ctx.values["polymorph_speed"] * view.dt;
        if distance <= travel + target.hit_radius {
            return Outcome {
                finish: true,
                spawn: vec![Box::new(super::bouncing_control::Control::new(
                    self.ctx.clone(),
                    self.target,
                ))],
                ..Outcome::default()
            };
        }
        if self.remaining <= view.dt {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        Outcome {
            own_update: Some(Box::new((
                self.position + delta * (travel / distance),
                self.remaining - view.dt,
            ))),
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Point, f64)>() {
            (self.position, self.remaining) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
