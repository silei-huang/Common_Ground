//! SpellCopier's independent unit and copy state. All changes are deferred Outcomes.
use super::{CardEvent, CastContext, Invocation};
use crate::attack::{advance_timing_configured, effective_attack_rate, AttackPhase, AttackTiming};
use crate::attributes::{BaseAttributes, Modifiers};
use crate::battle::{
    move_towards, BattleView, Grade, Height, Outcome, State, StateId, Team, Unit, UnitDynamic,
    UnitKind, UNIT_GRADE,
};
use crate::geometry::Point;
use crate::projectile::{HitPolicy, Interception, Movement, Projectile};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

pub fn valid_parameters(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "move_speed",
        "attack_range",
        "attack_period",
        "attack_windup",
        "projectile_speed",
        "projectile_lifetime",
        "intercept_radius",
        "copy_cooldown",
        "copy_windup",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p.get("spawn_windup")
            .is_none_or(|v| v.is_finite() && *v >= 0.)
        && AttackTiming::cycle(
            p["attack_windup"],
            p["attack_period"],
            p.get("attack_fixed").copied().unwrap_or(0.),
        )
        .valid()
}
#[derive(Clone, Default)]
struct Progress {
    attack: AttackPhase,
    target: Option<StateId>,
    cooldown: f64,
    copy: Option<(CastContext, f64, f64)>,
    spawn_remaining: f64,
    started: bool,
    crystal_lock_remaining: f64,
    consume_crystals: bool,
}
pub(crate) fn can_copy(effect_id: &str) -> bool {
    matches!(
        effect_id,
        "circling_birds"
            | "speed_increasing_spell"
            | "random_lightning"
            | "randomized_book"
            | "empty_mind"
            | "small_shield"
            | "big_shield"
            | "disarming"
            | "exploding_sand"
            | "biting_cat"
            | "bouncing_dart"
            | "bouncing_aoe"
            | "hiding_fog"
            | "area_heal"
            | "explosive_firework"
            | "healing_drip"
            | "forced_puller"
            | "local_control"
            | "growing_snowball"
            | "strengthen_liquid"
            | "moving_cloud"
            | "freezing_zone"
            | "killing_melon"
            | "slowing_poison"
            | "bouncing_control"
            | "cast_reverser"
            | "linked_damage"
            | "crystal_ball"
            | "player_clone"
            | "protective_bird"
            | "charged_truck"
            | "blowing_wind"
            | "multi_ice"
    )
}
pub struct SpellCopier {
    unit: Unit,
    context: CastContext,
    progress: Progress,
    killing_melon_layers: u8,
}
impl SpellCopier {
    pub fn new(context: CastContext) -> Option<Self> {
        let p = &context.values;
        if !valid_parameters(p) {
            return None;
        }
        let hp = *p.get("max_hp")?;
        if !hp.is_finite() || hp <= 0. {
            return None;
        }
        let damage = super::formulas::recursive_growth(9, 34, context.level, 107, 100)? as f64;
        let spawn_windup = p.get("spawn_windup").copied().unwrap_or(1.0);
        Some(Self {
            unit: Unit {
                base: BaseAttributes {
                    max_health: hp,
                    move_speed: p["move_speed"],
                    attack_speed: 1.,
                    attack_damage: damage,
                    attack_range: p["attack_range"],
                },
                dynamic: UnitDynamic {
                    position: context.target,
                    facing: 0.,
                    health: hp,
                },
                modifiers: Modifiers::default(),
                team: context.team,
                kind: UnitKind::Companion,
                height: Height::Ground,
                hit_radius: p["radius"],
            },
            context,
            killing_melon_layers: 0,
            progress: Progress {
                spawn_remaining: spawn_windup,
                ..Progress::default()
            },
        })
    }
}
impl State for SpellCopier {
    fn killing_melon_layers(&self) -> Option<u8> {
        Some(self.killing_melon_layers)
    }
    fn award_killing_melon_layer(&mut self) {
        self.killing_melon_layers = self.killing_melon_layers.saturating_add(1).min(4);
    }
    fn basic_attack_timing(&self) -> Option<AttackTiming> {
        let p = &self.context.values;
        Some(AttackTiming::cycle(
            p["attack_windup"],
            p["attack_period"],
            p.get("attack_fixed").copied().unwrap_or(0.),
        ))
    }
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn collision_profile(
        &self,
        params: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        Some(crate::collision::Profile {
            radius: params.spell_copier_radius,
            placement_radius: None,
            separates: true,
            accepts_displacement: true,
            special_stationary: false,
        })
    }
    fn unit(&self) -> Option<&Unit> {
        Some(&self.unit)
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        Some(&mut self.unit)
    }
    fn autonomous_displacement(&self, id: StateId, view: &BattleView<'_>) -> Point {
        let outcome = self.step(id, view);
        outcome
            .own_update
            .as_ref()
            .and_then(|update| update.downcast_ref::<(Progress, Point, f64)>())
            .map(|(_, position, _)| *position - self.unit.dynamic.position)
            .unwrap_or(Point { x: 0.0, y: 0.0 })
    }
    fn collision_committed_update(&self, update: Box<dyn Any + Send>) -> Box<dyn Any + Send> {
        match update.downcast::<(Progress, Point, f64)>() {
            Ok(update) => {
                let (progress, _, facing) = *update;
                Box::new((progress, self.unit.dynamic.position, facing))
            }
            Err(update) => update,
        }
    }
    fn unit_visual_name(&self) -> Option<&'static str> {
        Some("spell_copier")
    }
    fn unit_visual_status(&self) -> Option<(f64, bool)> {
        Some((self.progress.cooldown, self.progress.copy.is_some()))
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.context)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let p = &self.context.values;
        let mut next = self.progress.clone();
        next.consume_crystals = false;
        let crystal_locked = next.crystal_lock_remaining > 1e-9;
        next.crystal_lock_remaining = (next.crystal_lock_remaining - view.dt).max(0.);
        next.started = true;
        next.cooldown = (next.cooldown - view.dt).max(0.);
        let spawning = next.spawn_remaining > 1e-9;
        next.spawn_remaining = (next.spawn_remaining - view.dt).max(0.);
        let delayed_lock = view
            .iter()
            .any(|(_, state)| state.action_lock_owner() == Some(id));
        let eff = self.unit.effective();
        if eff.block_attack || eff.block_cast {
            next.copy = None;
        }
        if !delayed_lock
            && !crystal_locked
            && next.copy.is_none()
            && next.cooldown <= 1e-9
            && !eff.block_attack
            && !eff.block_cast
        {
            let previous = view
                .inputs_after_companion_acceptance(self.context.owner, self.context.instance_id)
                .filter(|_| !self.progress.started);
            for event in previous.chain(view.events()) {
                if let CardEvent::PlayerCardAccepted(ctx, spell_windup) = event {
                    if ctx.owner == self.context.owner
                        && ctx.invocation == Invocation::PlayerCard
                        && can_copy(&ctx.effect_id)
                    {
                        next.copy = Some((ctx.clone(), p["copy_windup"], *spell_windup));
                        next.cooldown = p["copy_cooldown"];
                        break;
                    }
                }
            }
        }
        let mut spawn: Vec<Box<dyn State>> = vec![];
        let mut position = self.unit.dynamic.position;
        let mut facing = self.unit.dynamic.facing;
        let mut enemies = crate::targeting::ranked_enemies(
            view,
            position,
            self.unit.team,
            f64::MAX,
            |_, _| true,
            |_| 0,
        );
        if let Some(forced) =
            crate::targeting::nearest_forced_target(&self.unit.modifiers, view, position)
        {
            enemies.retain(|enemy| enemy.id == forced);
        }
        enemies.sort_by(|a, b| {
            let distance = |id| {
                view.get(id)
                    .and_then(|s| s.position())
                    .map(|p| p.distance(position))
                    .unwrap_or(f64::INFINITY)
            };
            distance(a.id)
                .total_cmp(&distance(b.id))
                .then(a.id.cmp(&b.id))
        });
        let valid = |id: StateId| {
            enemies.iter().any(|e| {
                e.id == id && e.edge_distance <= self.unit.base.attack_range + self.unit.hit_radius
            })
        };
        if self.unit.modifiers.forced_attack_target().is_none()
            && !self.unit.modifiers.crystal_groups.is_empty()
        {
            next.target = super::crystal_ball::preferred_target(view, &self.unit);
        } else if self.unit.modifiers.forced_attack_target().is_some()
            || !next.target.is_some_and(valid)
        {
            next.target = enemies
                .iter()
                .find(|e| e.edge_distance <= self.unit.base.attack_range + self.unit.hit_radius)
                .map(|e| e.id);
        }
        let was_copying = next.copy.is_some();
        if let Some((mut ctx, remaining, spell_windup)) = next.copy.take() {
            let remaining = remaining - view.dt;
            if remaining <= 1e-9 {
                let target = view
                    .config()
                    .card_definitions
                    .get(&ctx.kind)
                    .filter(|definition| definition.effect_id == ctx.effect_id)
                    .and_then(|definition| {
                        let strategy = crate::auto_target::definition_strategy(definition)?;
                        crate::auto_target::resolve(view, id, self.unit.team, strategy, definition)
                    });
                if let Some(selection) = target {
                    let target = match selection {
                        crate::auto_target::Selection::Position(p) => p,
                        crate::auto_target::Selection::Unit(id, p) => {
                            if ctx.effect_id == "healing_drip" {
                                ctx.target_unit = Some(id);
                            }
                            p
                        }
                        crate::auto_target::Selection::PositionIndependent => position,
                    };
                    if ctx.values.get("hostile_channel") == Some(&1.) {
                        let radius = ctx.values.get("selection_radius").copied().unwrap_or(0.);
                        ctx.target_unit = crate::targeting::nearest_unit_in_circle(
                            view,
                            target,
                            radius,
                            |target_id, state, unit| {
                                unit.team != self.unit.team
                                    && !state.is_dead()
                                    && unit.dynamic.health > 0.
                                    && !view.protected_from(target_id, self.unit.team, position)
                            },
                        );
                    }
                    let d = target - position;
                    if d.length() > 0. {
                        facing = d.y.atan2(d.x)
                    }
                    ctx.source = id;
                    ctx.owner = self.context.owner;
                    ctx.team = self.unit.team;
                    ctx.level = self.context.level;
                    let configured_values = view.configured_level_values(&ctx.kind, ctx.level);
                    if let Ok(Some(ref values)) = configured_values {
                        ctx.extend_values(values.clone());
                    }
                    ctx.origin = Some(position);
                    ctx.target = target;
                    ctx.facing = facing;
                    if ctx.played_kind != "spell_copy" {
                        ctx.instance_id = None;
                        ctx.cost = 0.;
                    }
                    ctx.invocation = Invocation::Effect;
                    if configured_values.is_err()
                        || (ctx.values.get("hostile_channel") == Some(&1.)
                            && ctx.target_unit.is_none())
                    {
                        // No validated parameters exist for this copied level.
                    } else if spell_windup > 0. {
                        spawn.push(Box::new(DelayedCast {
                            context: ctx,
                            remaining: spell_windup,
                        }));
                    } else if let Some(s) = super::execute(ctx) {
                        spawn.push(s)
                    }
                }
            } else {
                next.copy = Some((ctx, remaining, spell_windup));
            }
        }
        let blocked = eff.block_attack || was_copying || spawning || delayed_lock || crystal_locked;
        let (phase, fired) = advance_timing_configured(
            next.attack,
            next.target,
            blocked,
            effective_attack_rate(self.unit.base.attack_speed, eff.attack_speed_multiplier),
            view.dt,
            AttackTiming::cycle(
                p["attack_windup"],
                p["attack_period"],
                p.get("attack_fixed").copied().unwrap_or(0.),
            ),
        );
        next.attack = phase;
        if let Some(target) = fired {
            if let Some(t) = view.get(target).and_then(|s| s.position()) {
                let d = t - position;
                if d.length() > 0. {
                    facing = d.y.atan2(d.x)
                }
                if !self.unit.modifiers.crystal_groups.is_empty() {
                    next.crystal_lock_remaining = self
                        .unit
                        .modifiers
                        .crystal_groups
                        .iter()
                        .map(|g| g.throw_lock)
                        .fold(0., f64::max);
                    next.consume_crystals = true;
                    spawn.extend(super::crystal_ball::shots(
                        &self.unit.modifiers.crystal_groups,
                        id,
                        &self.unit,
                        position,
                        target,
                        p["projectile_lifetime"],
                        self.unit.base.attack_damage,
                    ));
                } else {
                    spawn.push(Box::new(Projectile {
                        position,
                        visual: "projectile",
                        team: self.unit.team,
                        source: Some(id),
                        speed: p["projectile_speed"],
                        movement: Movement::Tracking(target),
                        hit: HitPolicy::TargetOnly,
                        damage: self.unit.base.attack_damage,
                        attack_bonus: 0.,
                        basic_attack: true,
                        primary_attack: false,
                        interception: Interception::NormalAttack,
                        intercept_radius: p["intercept_radius"],
                        unit_radius: 0.,
                        remaining: p["projectile_lifetime"],
                        grade: Grade(2),
                        arrival_effect: None,
                        already_hit: BTreeSet::new(),
                    }));
                }
            }
        }
        if next.target.is_none()
            && !was_copying
            && !spawning
            && !delayed_lock
            && !crystal_locked
            && !eff.block_move
        {
            let bounds = view.battlefield_bounds();
            let mid = (bounds.min.x + bounds.max.x) / 2.;
            let own = match self.unit.team {
                Team::A => position.x - self.unit.hit_radius < mid,
                Team::B => position.x + self.unit.hit_radius > mid,
            };
            let goal = if own && self.unit.modifiers.forced_attack_target().is_none() {
                Some(Point {
                    x: if self.unit.team == Team::A {
                        mid + self.unit.hit_radius + 0.01
                    } else {
                        mid - self.unit.hit_radius - 0.01
                    },
                    y: position.y,
                })
            } else {
                enemies
                    .first()
                    .and_then(|e| view.get(e.id))
                    .and_then(|s| s.position())
            };
            if let Some(goal) = goal {
                let (pos, angle) = move_towards(
                    position,
                    bounds.clamp(goal),
                    crate::attributes::effective_move_speed(
                        self.unit.base.move_speed,
                        eff.move_speed_multiplier,
                    ),
                    view.dt,
                );
                position = pos;
                if let Some(a) = angle {
                    facing = a;
                }
            }
        }
        Outcome {
            own_update: Some(Box::new((next, position, facing))),
            spawn,
            ..Default::default()
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Progress, Point, f64)>() {
            let (p, pos, facing) = *v;
            if p.consume_crystals {
                self.unit.modifiers.crystal_groups.clear();
            }
            self.progress = p;
            self.unit.dynamic.position = pos;
            self.unit.dynamic.facing = facing;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct DelayedCast {
    context: CastContext,
    remaining: f64,
}
impl State for DelayedCast {
    fn action_lock_owner(&self) -> Option<StateId> {
        Some(self.context.source)
    }
    fn cast_visual(&self, view: &BattleView<'_>) -> Option<crate::battle::CastVisual> {
        if self.remaining <= 0. {
            return None;
        }
        let unit = view.get(self.context.source)?.unit()?;
        if unit.dynamic.health <= 0. || unit.effective().block_attack || unit.effective().block_cast
        {
            return None;
        }
        Some(crate::battle::CastVisual {
            team: unit.team,
            invisible: unit.effective().invisible,
            origin: unit.dynamic.position,
            direction: Point {
                x: unit.dynamic.facing.cos(),
                y: unit.dynamic.facing.sin(),
            },
            width: self.context.values.get("half_width")? * 2.,
        })
    }
    fn grade(&self) -> Grade {
        Grade(1)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let alive = view
            .get(self.context.source)
            .and_then(|s| s.unit())
            .is_some_and(|u| {
                u.dynamic.health > 0. && !u.effective().block_attack && !u.effective().block_cast
            });
        if !alive {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        }
        let left = self.remaining - view.dt;
        if self.remaining <= 0. {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        }
        if left <= 1e-9 {
            let mut context = self.context.clone();
            if let Some(unit) = view.get(context.source).and_then(|state| state.unit()) {
                context.origin = Some(unit.dynamic.position);
                context.facing = unit.dynamic.facing;
            }
            Outcome {
                spawn: super::execute(context).into_iter().collect(),
                own_update: Some(Box::new(0.0_f64)),
                ..Default::default()
            }
        } else {
            Outcome {
                own_update: Some(Box::new(left)),
                ..Default::default()
            }
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<f64>() {
            self.remaining = *v
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
