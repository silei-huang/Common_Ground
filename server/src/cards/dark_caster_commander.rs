//! Owner-scoped corruption, batch scheduling, and independent Dark Caster AI.
use super::{CardEvent, CastContext, Invocation};
use crate::battle::{BattleView, Grade, Outcome, State, StateId, Team, UnitKind};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

#[derive(Clone, Default)]
struct Progress {
    value: f64,
    batches: u32,
    decay_left: f64,
    batch_age: f64,
    due: u8,
    emitted: u8,
    seed: u64,
}
pub struct DarkCasterCommander {
    owner_state: StateId,
    owner: usize,
    team: Team,
    level: u32,
    progress: Progress,
}
impl DarkCasterCommander {
    pub fn new(owner_state: StateId, owner: usize, team: Team, level: u32, seed: u64) -> Self {
        Self {
            owner_state,
            owner,
            team,
            level,
            progress: Progress {
                seed: seed ^ (owner as u64).wrapping_mul(0x9e3779b97f4a7c15),
                ..Progress::default()
            },
        }
    }
    pub(crate) fn owner(&self) -> usize {
        self.owner
    }
    pub(crate) fn value(&self) -> f64 {
        self.progress.value
    }
}
fn random(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_add(0x9e3779b97f4a7c15);
    let mut x = *seed;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^= x >> 31;
    (x >> 11) as f64 / ((1_u64 << 53) as f64)
}
impl State for DarkCasterCommander {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let cfg = &view.config().dark_caster_commander;
        let mut next = self.progress.clone();
        let mut out = Outcome::default();
        if next.decay_left > 0. {
            next.decay_left = (next.decay_left - view.dt).max(0.);
            next.batch_age += view.dt;
            next.value = cfg.threshold as f64 * next.decay_left / cfg.decay_seconds;
            while next.emitted < next.due
                && next.batch_age + 1e-9
                    >= cfg.first_delay + cfg.spawn_interval * f64::from(next.emitted)
            {
                let position = view
                    .get(self.owner_state)
                    .and_then(|s| s.position())
                    .unwrap_or(Point {
                        x: view.battlefield_bounds().max.x / 2.,
                        y: view.battlefield_bounds().max.y / 2.,
                    });
                let u = random(&mut next.seed);
                let angle = random(&mut next.seed) * std::f64::consts::TAU;
                let r = (cfg.radius_min * cfg.radius_min
                    + u * (cfg.radius_max * cfg.radius_max - cfg.radius_min * cfg.radius_min))
                    .sqrt();
                let target = view.battlefield_bounds().clamp(
                    position
                        + Point {
                            x: angle.cos() * r,
                            y: angle.sin() * r,
                        },
                );
                out.spawn.push(Box::new(EaterSpawner {
                    owner: self.owner,
                    team: self.team,
                    source: self.owner_state,
                    level: self.level,
                    target,
                }));
                next.emitted += 1;
            }
        } else {
            for e in view.events() {
                if let CardEvent::OwnedDamage {
                    owner,
                    target_team,
                    target_kind,
                    ..
                } = e
                {
                    if *owner == self.owner && *target_team != self.team {
                        next.value = (next.value
                            + if matches!(target_kind, UnitKind::Player | UnitKind::Clone) {
                                4.
                            } else {
                                1.
                            })
                        .min(cfg.threshold as f64);
                    }
                }
            }
            let living = view
                .iter()
                .filter(|(_, s)| {
                    s.unit().is_some_and(|u| u.dynamic.health > 0.)
                        && s.effect_context()
                            .is_some_and(|c| c.effect_id == "dark_caster" && c.owner == self.owner)
                })
                .count();
            if next.value >= cfg.threshold as f64
                && living <= cfg.start_limit
                && cfg.values_at(self.level).is_some()
            {
                next.batches = next.batches.saturating_add(1);
                next.due = next.batches.min(3) as u8;
                next.emitted = 0;
                next.batch_age = 0.;
                next.decay_left = cfg.decay_seconds;
            }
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
struct EaterSpawner {
    owner: usize,
    team: Team,
    source: StateId,
    level: u32,
    target: Point,
}
impl State for EaterSpawner {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let cfg = &view.config().dark_caster_commander;
        let Some(level) = cfg.values_at(self.level) else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let values: BTreeMap<String, f64> = [
            ("max_hp", level.hp),
            ("damage", level.damage),
            ("radius", cfg.unit_radius),
            ("move_speed", cfg.unit_move_speed),
            ("attack_range", cfg.unit_attack_range),
            ("attack_period", cfg.unit_attack_period),
            ("attack_fixed", cfg.unit_attack_fixed),
            ("attack_windup", cfg.unit_attack_windup),
            ("spawn_windup", cfg.unit_spawn_windup),
            ("visible_delay", cfg.unit_spawn_windup),
            ("third_multiplier", 1.),
            ("summon_team_limit", 1.),
            ("projectile_speed", 250.),
            ("intercept_radius", 1.),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        let ctx = CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: "dark_caster_summon".into(),
            played_kind: String::new(),
            instance_id: Some(id.0),
            target_unit: None,
            effect_id: "dark_caster".into(),
            values,
            level: self.level,
            source: self.source,
            owner: self.owner,
            team: self.team,
            target: self.target,
            origin: Some(self.target),
            facing: 0.,
            invocation: Invocation::Effect,
            cost: 0.,
        }
        .separate_runtime();
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        if let Some(actor) = super::troll::Troll::new(ctx.clone()) {
            out.spawn.push(Box::new(actor));
            out.spawn.push(Box::new(EaterAI {
                ctx,
                actor: None,
                cooldown: 0.,
                channel: false,
                starting: false,
                entry: cfg.unit_spawn_windup,
            }));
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
#[derive(Clone, Copy)]
struct AIUpdate {
    actor: Option<StateId>,
    cooldown: f64,
    channel: bool,
    starting: bool,
    entry: f64,
}
struct EaterAI {
    ctx: CastContext,
    actor: Option<StateId>,
    cooldown: f64,
    channel: bool,
    starting: bool,
    entry: f64,
}
impl State for EaterAI {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn action_lock_owner(&self) -> Option<StateId> {
        if self.channel || self.starting {
            self.actor
        } else {
            None
        }
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let actor = self.actor.or_else(|| {
            view.iter().find_map(|(id, s)| {
                (s.unit().is_some()
                    && s.effect_context().is_some_and(|c| {
                        c.effect_id == "dark_caster"
                            && c.owner == self.ctx.owner
                            && c.instance_id == self.ctx.instance_id
                    }))
                .then_some(id)
            })
        });
        let Some(id) = actor else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let Some(unit) = view
            .get(id)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let mut next = AIUpdate {
            actor: Some(id),
            cooldown: (self.cooldown - view.dt).max(0.),
            channel: self.channel,
            starting: false,
            entry: (self.entry - view.dt).max(0.),
        };
        let mut out = Outcome::default();
        let active = view.iter().any(|(_, s)| {
            s.effect_context().is_some_and(|c| {
                c.effect_id == "linked_damage"
                    && c.source == id
                    && c.invocation == Invocation::Effect
            })
        });
        if self.starting {
            next.channel = active;
            if !active {
                next.cooldown = view.config().dark_caster_commander.cast_cooldown;
            }
        } else if self.channel && !active {
            next.channel = false;
            next.cooldown = view.config().dark_caster_commander.cast_cooldown;
        }
        if !next.channel
            && !self.starting
            && next.cooldown <= 1e-9
            && next.entry <= 1e-9
            && !unit.effective().block_cast
        {
            let mut candidates: Vec<_> = view
                .iter()
                .filter_map(|(target, s)| {
                    let u = s.unit()?;
                    let edge = unit.dynamic.position.distance(u.dynamic.position)
                        - unit.hit_radius
                        - u.hit_radius;
                    (u.team != unit.team
                        && !s.is_dead()
                        && u.dynamic.health > 0.
                        && !u.effective().invisible
                        && edge <= view.config().dark_caster_commander.cast_range
                        && !view.protected_from(target, unit.team, unit.dynamic.position))
                    .then_some((target, u.dynamic.health, u.dynamic.position))
                })
                .collect();
            candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            if let Some((target, _, position)) = candidates.first().copied() {
                if let Some(def) = view.config().card_definitions.get("linked_damage") {
                    let mut values = def.parameters.clone();
                    let damage = def
                        .effect_level_values(self.ctx.level)
                        .and_then(|v| v.get("damage").copied())
                        .or_else(|| {
                            let (&first, row) = def.levels.first_key_value()?;
                            let base = *row.get("damage")?;
                            (self.ctx.level < first).then(|| {
                                (base
                                    * view
                                        .config()
                                        .dark_caster_commander
                                        .linked_damage_low_level_growth
                                        .powf(self.ctx.level as f64 - first as f64))
                                .round()
                                .max(1.)
                            })
                        });
                    if let Some(damage) = damage {
                        values.insert("damage".into(), damage);
                        values.insert(
                            "range".into(),
                            view.config().dark_caster_commander.break_range,
                        );
                        let mut c = self.ctx.clone();
                        c.kind = "linked_damage".into();
                        c.effect_id = "linked_damage".into();
                        c.replace_values(values);
                        c.source = id;
                        c.target_unit = Some(target);
                        c.target = position;
                        c.origin = Some(unit.dynamic.position);
                        if let Some(channel) = super::linked_damage::LinkedDamage::new(c) {
                            out.spawn.push(Box::new(channel));
                            next.starting = true;
                        }
                    }
                }
            }
        }
        out.own_update = Some(Box::new(next));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<AIUpdate>() {
            self.actor = v.actor;
            self.cooldown = v.cooldown;
            self.channel = v.channel;
            self.starting = v.starting;
            self.entry = v.entry;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
