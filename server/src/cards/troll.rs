//! Ground summon using the common Unit, attack lifecycle and deferred operations.
use super::CastContext;
use crate::attack::{advance_timing_configured, effective_attack_rate, AttackPhase, AttackTiming};
use crate::attributes::{BaseAttributes, Modifiers};
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation, Unit,
    UnitDynamic, UnitKind, UNIT_GRADE,
};
use crate::geometry::Point;
use crate::projectile::{HitPolicy, Interception, Movement, Projectile};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "move_speed",
        "attack_range",
        "attack_period",
        "attack_windup",
        "attack_fixed",
        "spawn_windup",
        "visible_delay",
        "third_multiplier",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v >= 0.))
        && p["radius"] > 0.
        && p["attack_period"] > 0.
        && p["third_multiplier"] > 0.
        && p["visible_delay"] <= p["spawn_windup"]
        && p.get("summon_team_limit")
            .is_none_or(|v| v.is_finite() && *v >= 1. && v.fract() == 0. && *v <= u32::MAX as f64)
        && match (
            p.get("attack_followup_count"),
            p.get("attack_followup_interval"),
        ) {
            (None, None) => true,
            (Some(count), Some(interval)) => {
                count.is_finite()
                    && *count >= 1.
                    && *count <= 16.
                    && count.fract() == 0.
                    && interval.is_finite()
                    && *interval > 0.
            }
            _ => false,
        }
        && AttackTiming::cycle(p["attack_windup"], p["attack_period"], p["attack_fixed"]).valid()
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["max_hp", "damage"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub fn centaur_valid(p: &BTreeMap<String, f64>) -> bool {
    valid(p)
        && ["projectile_speed", "projectile_width"]
            .iter()
            .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub fn dragon_valid(p: &BTreeMap<String, f64>) -> bool {
    valid(p)
        && ["projectile_speed", "area_radius"]
            .iter()
            .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub fn fire_crab_valid(p: &BTreeMap<String, f64>) -> bool {
    valid(p)
        && p.get("flame_range")
            .is_some_and(|v| v.is_finite() && *v > 0.)
        && p.get("flame_half_angle")
            .is_some_and(|v| v.is_finite() && *v > 0. && *v <= std::f64::consts::FRAC_PI_2)
        && p.get("shell_multiplier")
            .is_some_and(|v| v.is_finite() && (0. ..=1.).contains(v))
}
pub fn firework_box_valid(p: &BTreeMap<String, f64>) -> bool {
    valid(p)
        && [
            "projectile_speed",
            "final_radius",
            "final_fixed",
            "final_variable",
        ]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub fn monster_book_valid(p: &BTreeMap<String, f64>) -> bool {
    valid(p)
        && [
            "charge_speed",
            "charge_width",
            "push_distance",
            "push_duration",
        ]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
#[derive(Clone, Default)]
struct Progress {
    attack: AttackPhase,
    target: Option<StateId>,
    spawn_remaining: f64,
    committed: u8,
    charge_endpoint: Option<Point>,
    charge_overlaps: BTreeSet<StateId>,
    shell_active: bool,
    finale: Option<(f64, f64)>,
    statue_taunt_started: bool,
    statue_protection_remaining: f64,
    bishop_flame_remaining: f64,
    bishop_flame_bonus: f64,
}
pub struct Troll {
    ctx: CastContext,
    unit: Unit,
    progress: Progress,
    visual_name: &'static str,
}

/// Classification shared by targeting, collision and the public snapshot.
/// Card-specific attack and lifecycle behaviour remains in the State.
fn actor_profile(effect: &str) -> (UnitKind, Height, &'static str) {
    use Height::{Air, Ground};
    use UnitKind::{Animal, Companion};
    match effect {
        "centaur_archer" => (Animal, Ground, "马人"),
        "fire_breathing_dragon" => (Animal, Air, "白龙"),
        "biting_flies" => (Animal, Air, "苍蝇"),
        "ball_striker" => (Companion, Ground, "棒球妹"),
        "twin_fighters" => (Companion, Ground, "双子"),
        "animal_eater" => (Companion, Ground, "艾薇"),
        "three_fighters_leader" => (Companion, Ground, "三兄弟 · 大哥"),
        "three_fighters_aide" => (Companion, Ground, "三兄弟 · 小弟"),
        "damage_increaser" => (Companion, Ground, "增伤者"),
        "damage_increaser_statue" => (Animal, Ground, "增伤石墩"),
        "dark_caster" => (Animal, Ground, "黑衣人"),
        "self_protecting_crab" => (Animal, Ground, "螃蟹"),
        "firework_shooter" => (Animal, Ground, "烟花盒"),
        "six_spiders" => (Animal, Ground, "蜘蛛"),
        "one_book" => (Animal, Ground, "单书"),
        "three_books" => (Animal, Ground, "三书"),
        "self_protecting_statue" => (Animal, Ground, "墩子"),
        "cost_reducing_dog" => (Animal, Ground, "狗"),
        "exploding_rhino" => (Animal, Ground, "犀牛"),
        "hatched_dragon" => (Animal, Ground, "孵化幼龙"),
        _ => (Animal, Ground, "巨怪"),
    }
}
impl Troll {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        if ctx.effect_id == "centaur_archer" && !centaur_valid(&ctx.values) {
            return None;
        }
        if matches!(
            ctx.effect_id.as_str(),
            "fire_breathing_dragon" | "ball_striker"
        ) && !dragon_valid(&ctx.values)
        {
            return None;
        }
        if ctx.effect_id == "self_protecting_crab" && !fire_crab_valid(&ctx.values) {
            return None;
        }
        if ctx.effect_id == "firework_shooter" && !firework_box_valid(&ctx.values) {
            return None;
        }
        let charging = matches!(ctx.effect_id.as_str(), "one_book" | "three_books");
        if charging && (!monster_book_valid(&ctx.values) || ctx.origin.is_none()) {
            return None;
        }
        let p = &ctx.values;
        let mut modifiers = Modifiers::default();
        if ctx.effect_id == "self_protecting_crab" {
            modifiers.register(
                StateId(0),
                50,
                crate::attributes::Modifier::DamageTaken(ctx.values["shell_multiplier"]),
                false,
            );
        }
        if ctx.effect_id == "self_protecting_statue" {
            modifiers.register(
                StateId(0),
                51,
                crate::attributes::Modifier::DamageTaken(p["protection_multiplier"]),
                false,
            );
        }
        let (kind, height, visual_name) = actor_profile(&ctx.effect_id);
        let unit = Unit {
            base: BaseAttributes {
                max_health: p["max_hp"],
                move_speed: p["move_speed"],
                attack_speed: 1.,
                attack_damage: p["damage"],
                attack_range: p["attack_range"],
            },
            dynamic: UnitDynamic {
                position: if charging { ctx.origin? } else { ctx.target },
                facing: ctx.facing,
                health: p["max_hp"],
            },
            modifiers,
            team: ctx.team,
            kind,
            height,
            hit_radius: p["radius"],
        };
        let progress = Progress {
            spawn_remaining: p["spawn_windup"],
            charge_endpoint: charging.then_some(ctx.target),
            shell_active: ctx.effect_id == "self_protecting_crab",
            statue_protection_remaining: if ctx.effect_id == "self_protecting_statue" {
                p["taunt_duration"]
            } else {
                0.
            },
            ..Progress::default()
        };
        Some(Self {
            ctx,
            unit,
            progress,
            visual_name,
        })
    }
}
impl State for Troll {
    fn incoming_damage_multiplier(&self, is_basic_attack: bool) -> f64 {
        if self.ctx.effect_id == "biting_flies" && !is_basic_attack {
            self.ctx.values["non_attack_multiplier"]
        } else {
            1.
        }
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
        !matches!(
            self.ctx.effect_id.as_str(),
            "six_spiders"
                | "biting_flies"
                | "one_book"
                | "three_books"
                | "ball_striker"
                | "animal_eater"
                | "three_fighters_leader"
                | "three_fighters_aide"
                | "damage_increaser"
                | "damage_increaser_statue"
                | "dark_caster"
                | "self_protecting_statue"
        )
    }
    fn unit_visual_name(&self) -> Option<&'static str> {
        (self.ctx.values["spawn_windup"] - self.progress.spawn_remaining + 1e-9
            >= self.ctx.values["visible_delay"])
            .then_some(self.visual_name)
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
    fn autonomous_displacement(&self, id: StateId, view: &BattleView<'_>) -> Point {
        self.step(id, view)
            .own_update
            .as_ref()
            .and_then(|u| u.downcast_ref::<(Progress, Point, f64)>())
            .map_or(Point { x: 0., y: 0. }, |(_, p, _)| {
                *p - self.unit.dynamic.position
            })
    }
    fn collision_committed_update(&self, update: Box<dyn Any + Send>) -> Box<dyn Any + Send> {
        match update.downcast::<(Progress, Point, f64)>() {
            Ok(value) => {
                let (progress, _, facing) = *value;
                Box::new((progress, self.unit.dynamic.position, facing))
            }
            Err(value) => value,
        }
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut next = self.progress.clone();
        next.bishop_flame_remaining = (next.bishop_flame_remaining - view.dt).max(0.);
        if self.ctx.effect_id == "self_protecting_statue" {
            next.statue_protection_remaining = (next.statue_protection_remaining - view.dt).max(0.);
        }
        let spawning = next.spawn_remaining > 1e-9;
        next.spawn_remaining = (next.spawn_remaining - view.dt).max(0.);
        let effective = self.unit.effective();
        let origin = self.unit.dynamic.position;
        if view
            .iter()
            .any(|(_, state)| state.action_lock_owner() == Some(id))
        {
            return Outcome {
                own_update: Some(Box::new((next, origin, self.unit.dynamic.facing))),
                ..Outcome::default()
            };
        }
        if let Some(endpoint) = next.charge_endpoint {
            let mut out = Outcome::default();
            let delta = endpoint - origin;
            let distance = delta.length();
            let direction = delta.normalized();
            let position = if spawning || effective.block_move {
                origin
            } else if let Some(direction) = direction {
                origin + direction * distance.min(self.ctx.values["charge_speed"] * view.dt)
            } else {
                origin
            };
            if let Some(direction) = direction.filter(|_| position != origin) {
                let mut overlapping = BTreeSet::new();
                for (target, state) in view.iter() {
                    let Some(unit) = state.unit() else { continue };
                    if unit.team == self.unit.team
                        || state.is_dead()
                        || unit.dynamic.health <= 0.
                        || unit.height != Height::Ground
                    {
                        continue;
                    }
                    let radius = self.ctx.values["charge_width"] / 2. + unit.hit_radius;
                    if unit.dynamic.position.distance(position) <= radius {
                        overlapping.insert(target);
                    }
                    if !next.charge_overlaps.contains(&target)
                        && crate::geometry::segment_circle_intersect(
                            origin,
                            position,
                            unit.dynamic.position,
                            radius,
                        )
                    {
                        out.spawn.push(Box::new(BookPush {
                            target,
                            from: unit.dynamic.position,
                            direction,
                            distance: self.ctx.values["push_distance"],
                            duration: self.ctx.values["push_duration"],
                            owner: self.ctx.owner,
                            own_half: unit.kind == UnitKind::Player,
                        }));
                    }
                }
                next.charge_overlaps = overlapping;
            }
            // The collision pass can alter the proposed position. Only finish
            // after the committed position is observed at the next tick.
            if distance <= 1e-9 {
                next.charge_endpoint = None;
                next.charge_overlaps.clear();
            }
            let facing = direction.map_or(self.unit.dynamic.facing, |d| d.y.atan2(d.x));
            out.own_update = Some(Box::new((next, position, facing)));
            return out;
        }
        let mut candidates = crate::targeting::ranked_combat_targets(
            view,
            origin,
            self.unit.team,
            f64::MAX,
            |_, height| {
                matches!(
                    self.ctx.effect_id.as_str(),
                    "centaur_archer"
                        | "fire_breathing_dragon"
                        | "ball_striker"
                        | "animal_eater"
                        | "three_fighters_leader"
                        | "damage_increaser"
                        | "dark_caster"
                        | "self_protecting_crab"
                        | "firework_shooter"
                        | "biting_flies"
                        | "twin_fighters"
                ) || height == Height::Ground
            },
            |_| 0,
        );
        if let Some(forced) = crate::targeting::nearest_forced_target(
            &self.unit.modifiers,
            view,
            self.unit.dynamic.position,
        ) {
            candidates.retain(|candidate| candidate.id == forced);
        } else if self.ctx.values.get("prefer_wizard") == Some(&1.)
            && candidates
                .iter()
                .any(|candidate| matches!(candidate.kind, UnitKind::Player | UnitKind::Clone))
        {
            candidates
                .retain(|candidate| matches!(candidate.kind, UnitKind::Player | UnitKind::Clone));
        }
        let range = self.unit.base.attack_range
            + if matches!(
                self.ctx.effect_id.as_str(),
                "self_protecting_crab" | "firework_shooter"
            ) {
                0.
            } else {
                self.unit.hit_radius
            };
        let in_range = |candidate: &&crate::targeting::Candidate| candidate.edge_distance <= range;
        if !next.target.is_some_and(|id| {
            candidates
                .iter()
                .any(|c| c.id == id && c.edge_distance <= range)
        }) {
            next.target = candidates.iter().find(in_range).map(|c| c.id);
        }
        let p = &self.ctx.values;
        if let Some((mut fixed, mut variable)) = next.finale {
            if !effective.block_attack {
                let spent = fixed.min(view.dt);
                fixed -= spent;
                let rate = effective_attack_rate(
                    self.unit.base.attack_speed,
                    effective.attack_speed_multiplier,
                );
                variable = (variable - (view.dt - spent) * rate).max(0.);
            }
            next.finale = Some((fixed, variable));
            let mut out = Outcome::default();
            if fixed <= 1e-9 && variable <= 1e-9 {
                if let Some(target) = candidates.first().map(|c| c.id) {
                    out.spawn.push(Box::new(FinaleOrb {
                        position: origin,
                        target,
                        speed: p["projectile_speed"],
                        radius: p["final_radius"],
                        team: self.unit.team,
                        source: id,
                        damage: self.unit.base.attack_damage * 3.,
                        remaining: 10.,
                    }));
                    out.finish = true;
                    return out;
                }
            }
            out.own_update = Some(Box::new((next, origin, self.unit.dynamic.facing)));
            return out;
        }
        if self.ctx.effect_id == "self_protecting_crab" {
            next.shell_active = spawning || effective.block_attack || next.target.is_none();
        }
        let (phase, fired) = advance_timing_configured(
            next.attack,
            next.target,
            spawning || effective.block_attack,
            effective_attack_rate(
                self.unit.base.attack_speed,
                effective.attack_speed_multiplier,
            ),
            view.dt,
            AttackTiming::cycle(p["attack_windup"], p["attack_period"], p["attack_fixed"]),
        );
        next.attack = phase;
        let mut out = Outcome::default();
        if self.ctx.effect_id == "self_protecting_statue" && !next.statue_taunt_started {
            next.statue_taunt_started = true;
            out.spawn
                .push(Box::new(super::self_protecting_statue::Taunt {
                    source: id,
                    radius: p["taunt_radius"],
                    remaining: p["taunt_duration"],
                    started: false,
                }));
        }
        let mut facing = self.unit.dynamic.facing;
        if let Some(target) = fired {
            if let Some(t) = view.get(target).and_then(|s| s.position()) {
                let spawned_before_attack = out.spawn.len();
                let existing_bishop = self.unit.modifiers.five_cost_animal_strengthener_bishop_bonus().unwrap_or(0.);
                let continued_flame = self.ctx.effect_id == "self_protecting_crab"
                    && next.bishop_flame_remaining > 1e-9;
                let bishop_bonus = if continued_flame {
                    (next.bishop_flame_bonus
                        * view
                            .config()
                            .five_cost_animal_strengthener
                            .bishop_followup_fraction)
                        .round()
                } else {
                    existing_bishop
                };
                let d = t - origin;
                if d.length() > 0. {
                    facing = d.y.atan2(d.x);
                }
                if self.ctx.effect_id == "firework_shooter" {
                    out.spawn.push(Box::new(Projectile {
                        position: origin,
                        visual: "box_firework",
                        team: self.unit.team,
                        source: Some(id),
                        speed: p["projectile_speed"],
                        movement: Movement::Tracking(target),
                        hit: HitPolicy::TargetOnly,
                        damage: self.unit.base.attack_damage,
                        attack_bonus: bishop_bonus,
                        basic_attack: true,
                        primary_attack: false,
                        interception: Interception::None,
                        intercept_radius: 0.,
                        unit_radius: 0.,
                        remaining: 10.,
                        grade: Grade(2),
                        arrival_effect: None,
                        already_hit: BTreeSet::new(),
                    }));
                    next.committed += 1;
                    if next.committed == 5 {
                        next.finale = Some((p["final_fixed"], p["final_variable"]));
                    }
                } else if self.ctx.effect_id == "hatched_dragon" {
                    let mut projectile = Projectile::tracking_with_damage(
                        view.config(),
                        origin,
                        t,
                        target,
                        self.unit.team,
                        Some(id),
                        10.,
                        Grade(2),
                        self.unit.base.attack_damage,
                        0.,
                    );
                    projectile.position = origin;
                    projectile.speed = p["projectile_speed"];
                    projectile.attack_bonus = bishop_bonus;
                    out.spawn.push(Box::new(projectile));
                } else if matches!(
                    self.ctx.effect_id.as_str(),
                    "splitting_cat"
                        | "twin_fighters"
                        | "animal_eater"
                        | "three_fighters_leader"
                        | "three_fighters_aide"
                        | "damage_increaser"
                ) {
                    out.spawn.push(Box::new(Projectile {
                        position: origin,
                        visual: if matches!(
                            self.ctx.effect_id.as_str(),
                            "twin_fighters" | "animal_eater"
                        ) {
                            "projectile"
                        } else {
                            "feline_attack"
                        },
                        team: self.unit.team,
                        source: Some(id),
                        speed: p["projectile_speed"],
                        movement: Movement::Tracking(target),
                        hit: HitPolicy::TargetOnly,
                        damage: self.unit.base.attack_damage,
                        attack_bonus: bishop_bonus,
                        basic_attack: true,
                        primary_attack: false,
                        interception: if matches!(
                            self.ctx.effect_id.as_str(),
                            "twin_fighters" | "animal_eater" | "three_fighters_leader" | "damage_increaser"
                        ) {
                            Interception::NormalAttack
                        } else {
                            Interception::None
                        },
                        intercept_radius: if matches!(
                            self.ctx.effect_id.as_str(),
                            "twin_fighters" | "animal_eater" | "three_fighters_leader" | "damage_increaser"
                        ) {
                            p["intercept_radius"]
                        } else {
                            0.
                        },
                        unit_radius: 0.,
                        remaining: 10.,
                        grade: Grade(2),
                        arrival_effect: None,
                        already_hit: BTreeSet::new(),
                    }));
                } else if self.ctx.effect_id == "self_protecting_crab" {
                    if let Some(direction) = d.normalized() {
                        out.spawn.push(Box::new(FlameImpact {
                            origin,
                            direction,
                            range: p["flame_range"],
                            half_angle: p["flame_half_angle"],
                            team: self.unit.team,
                            source: id,
                            damage: self.unit.base.attack_damage,
                            attack_bonus: bishop_bonus,
                        }));
                    }
                } else if matches!(
                    self.ctx.effect_id.as_str(),
                    "fire_breathing_dragon" | "ball_striker"
                ) {
                    out.spawn.push(Box::new(DragonOrb {
                        position: origin,
                        destination: t,
                        speed: p["projectile_speed"],
                        radius: p["area_radius"],
                        team: self.unit.team,
                        source: id,
                        damage: self.unit.base.attack_damage,
                        attack_bonus: bishop_bonus,
                    }));
                } else if self.ctx.effect_id == "centaur_archer" {
                    if let Some(direction) = d.normalized() {
                        let bounds = view.battlefield_bounds();
                        let extent = bounds.max.x - bounds.min.x + bounds.max.y - bounds.min.y + 1.;
                        let end = crate::geometry::clip_displacement(
                            origin,
                            origin + direction * extent,
                            bounds,
                        );
                        let remaining = origin.distance(end) / p["projectile_speed"];
                        if remaining > 0. {
                            out.spawn.push(Box::new(Projectile {
                                position: origin,
                                visual: "centaur_arrow",
                                team: self.unit.team,
                                source: Some(id),
                                speed: p["projectile_speed"],
                                movement: Movement::Direction(direction),
                                hit: HitPolicy::EnemyUnits { piercing: true },
                                damage: self.unit.base.attack_damage,
                                attack_bonus: bishop_bonus,
                                basic_attack: true,
                                primary_attack: false,
                                interception: Interception::None,
                                intercept_radius: 0.,
                                unit_radius: p["projectile_width"] / 2.,
                                remaining,
                                grade: Grade(2),
                                arrival_effect: None,
                                already_hit: BTreeSet::new(),
                            }));
                        }
                    }
                } else {
                    next.committed = (next.committed + 1) % 3;
                    let amount = if next.committed == 0 {
                        (self.unit.base.attack_damage * p["third_multiplier"]).round()
                    } else {
                        self.unit.base.attack_damage
                    };
                    out.spawn.push(Box::new(MeleeImpact {
                        target,
                        source: id,
                        damage: amount,
                        attack_bonus: bishop_bonus,
                    }));
                    if let (Some(&count), Some(&interval)) = (
                        p.get("attack_followup_count"),
                        p.get("attack_followup_interval"),
                    ) {
                        out.spawn.push(Box::new(MeleeFollowups {
                            source: id,
                            target,
                            damage: amount,
                            attack_bonus: bishop_bonus,
                            remaining: count as u32,
                            interval,
                            wait: interval,
                            started: false,
                        }));
                    }
                }
                if !continued_flame && bishop_bonus > 0. && out.spawn.len() > spawned_before_attack
                {
                    if self.ctx.effect_id == "self_protecting_crab" {
                        next.bishop_flame_remaining = view
                            .config()
                            .five_cost_animal_strengthener
                            .bishop_flame_window;
                        next.bishop_flame_bonus = bishop_bonus;
                    }
                    out.spawn.push(Box::new(
                        super::five_cost_animal_strengthener::BishopCommit(id),
                    ));
                }
            }
        }
        let mut position = origin;
        if next.target.is_none() && !spawning && !effective.block_move {
            if let Some(candidate) = candidates.first() {
                if let Some((target_position, target_radius)) =
                    view.get(candidate.id).and_then(|s| {
                        s.combat_target()
                            .map(|u| (u.dynamic.position, u.hit_radius))
                            .or_else(|| s.auxiliary_target().map(|u| (u.position, u.radius)))
                    })
                {
                    let delta = target_position - origin;
                    let distance = delta.length();
                    let step = (distance
                        - target_radius
                        - self.unit.hit_radius
                        - self.unit.base.attack_range)
                        .max(0.)
                        .min(
                            crate::attributes::effective_move_speed(
                                self.unit.base.move_speed,
                                effective.move_speed_multiplier,
                            ) * view.dt,
                        );
                    if distance > 0. {
                        position = view
                            .battlefield_bounds()
                            .clamp(origin + delta * (step / distance));
                        facing = delta.y.atan2(delta.x);
                    }
                }
            }
        }
        out.own_update = Some(Box::new((next, position, facing)));
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(value) = update.downcast::<(Progress, Point, f64)>() {
            let (progress, position, facing) = *value;
            self.progress = progress;
            if self.ctx.effect_id == "self_protecting_statue"
                && self.progress.statue_protection_remaining <= 1e-9
            {
                self.unit.modifiers.remove(StateId(0), 51);
            }
            if self.ctx.effect_id == "self_protecting_crab" {
                if self.progress.shell_active {
                    self.unit.modifiers.register(
                        StateId(0),
                        50,
                        crate::attributes::Modifier::DamageTaken(
                            self.ctx.values["shell_multiplier"],
                        ),
                        false,
                    );
                } else {
                    self.unit.modifiers.remove(StateId(0), 50);
                }
            }
            self.unit.dynamic.position = position;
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

/// The charge displaces without applying the ordinary interrupt operation.
struct BookPush {
    target: StateId,
    from: Point,
    direction: Point,
    distance: f64,
    duration: f64,
    owner: usize,
    own_half: bool,
}

/// Fixed-destination attack travels independently of its summoner and explodes
/// at the locked world position, not at the target's later position.
struct DragonOrb {
    position: Point,
    destination: Point,
    speed: f64,
    radius: f64,
    team: crate::battle::Team,
    source: StateId,
    damage: f64,
    attack_bonus: f64,
}

struct FlameImpact {
    origin: Point,
    direction: Point,
    range: f64,
    half_angle: f64,
    team: crate::battle::Team,
    source: StateId,
    damage: f64,
    attack_bonus: f64,
}
struct FinaleOrb {
    position: Point,
    target: StateId,
    speed: f64,
    radius: f64,
    team: crate::battle::Team,
    source: StateId,
    damage: f64,
    remaining: f64,
}
impl State for FinaleOrb {
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        Some((self.position, self.team, "box_finale"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some((target_position, target_radius)) = view.get(self.target).and_then(|s| {
            s.combat_target()
                .filter(|u| u.dynamic.health > 0.)
                .map(|u| (u.dynamic.position, u.hit_radius))
                .or_else(|| s.auxiliary_target().map(|u| (u.position, u.radius)))
        }) else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let delta = target_position - self.position;
        let distance = delta.length();
        if distance <= self.speed * view.dt + target_radius {
            let operations = crate::targeting::enemies_in_circle(
                view,
                target_position,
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
            .collect();
            Outcome {
                operations,
                finish: true,
                ..Outcome::default()
            }
        } else if self.remaining <= view.dt {
            Outcome {
                finish: true,
                ..Outcome::default()
            }
        } else {
            Outcome {
                own_update: Some(Box::new((
                    self.position + delta * (self.speed * view.dt / distance),
                    self.remaining - view.dt,
                ))),
                ..Outcome::default()
            }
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
impl State for FlameImpact {
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn is_basic_attack_effect(&self) -> bool {
        true
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let (sin, cos) = self.half_angle.sin_cos();
        let left = Point {
            x: self.direction.x * cos - self.direction.y * sin,
            y: self.direction.x * sin + self.direction.y * cos,
        };
        let right = Point {
            x: self.direction.x * cos + self.direction.y * sin,
            y: -self.direction.x * sin + self.direction.y * cos,
        };
        let operations = view
            .iter()
            .filter_map(|(id, state)| {
                let (team, position, radius, alive) = if let Some(unit) = state.combat_target() {
                    (
                        unit.team,
                        unit.dynamic.position,
                        unit.hit_radius,
                        unit.dynamic.health > 0.,
                    )
                } else {
                    let body = state.auxiliary_target()?;
                    (body.team, body.position, body.radius, true)
                };
                if team == self.team
                    || state.is_dead()
                    || !alive
                    || view.protected_from(id, self.team, self.origin)
                {
                    return None;
                }
                let delta = position - self.origin;
                let distance = delta.length();
                let in_arc = distance <= self.range + radius
                    && (distance <= 1e-9 || delta.dot(self.direction) / distance >= cos);
                let touches_edge = crate::geometry::segment_circle_intersect(
                    self.origin,
                    self.origin + left * self.range,
                    position,
                    radius,
                ) || crate::geometry::segment_circle_intersect(
                    self.origin,
                    self.origin + right * self.range,
                    position,
                    radius,
                );
                (in_arc || touches_edge).then_some(TargetOperation {
                    target: id,
                    operation: Modification::Damage {
                        amount: self.damage + self.attack_bonus,
                        source: Some(self.source),
                    },
                })
            })
            .collect();
        Outcome {
            operations,
            visuals: vec![crate::battle::VisualEffect {
                id: 0,
                kind: "fire_crab_flame",
                origin: self.origin,
                direction: self.direction,
                width: self.range,
                amount: self.half_angle,
                tick: 0,
            }],
            finish: true,
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
impl State for DragonOrb {
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn is_basic_attack_effect(&self) -> bool {
        true
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        Some((self.position, self.team, "dragon_orb"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let delta = self.destination - self.position;
        let distance = delta.length();
        if distance <= self.speed * view.dt + 1e-9 {
            let operations = crate::targeting::enemies_in_circle(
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
                    amount: self.damage + self.attack_bonus,
                    source: Some(self.source),
                },
            })
            .collect();
            Outcome {
                operations,
                finish: true,
                ..Outcome::default()
            }
        } else {
            Outcome {
                own_update: Some(Box::new(
                    self.position + delta * (self.speed * view.dt / distance),
                )),
                ..Outcome::default()
            }
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(position) = update.downcast::<Point>() {
            self.position = *position;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
impl State for BookPush {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        if let Some(movement) = crate::movement::ForcedMove::new(
            self.target,
            self.from,
            self.from + self.direction * self.distance,
            self.duration,
        ) {
            let movement = movement.relative().with_source(self.owner, "monster_book");
            let movement = if self.own_half {
                movement.within_own_half()
            } else {
                movement
            };
            out.spawn.push(Box::new(movement));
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

/// Attacks commit in the normal effect grade; Unit-grade operations cannot
/// directly mutate another Unit in the same or a higher grade.
/// A committed melee sequence keeps its original target. Timers use the
/// attacker's current rate; death or an attack-blocking control cancels the
/// remaining strikes. The exact boosted split is an engineering working value.
struct MeleeFollowups {
    source: StateId,
    target: StateId,
    damage: f64,
    attack_bonus: f64,
    remaining: u32,
    interval: f64,
    wait: f64,
    started: bool,
}
impl State for MeleeFollowups {
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn is_basic_attack_effect(&self) -> bool {
        true
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(source) = view
            .get(self.source)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let valid_target = view.get(self.target).is_some_and(|s| {
            !s.is_dead() && s.combat_target().is_none_or(|u| u.dynamic.health > 0.)
        });
        if source.effective().block_attack || !valid_target {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        if !self.started {
            return Outcome {
                own_update: Some(Box::new((self.remaining, self.wait, true))),
                ..Outcome::default()
            };
        }
        let rate = effective_attack_rate(
            source.base.attack_speed,
            source.effective().attack_speed_multiplier,
        );
        let mut wait = self.wait - view.dt * rate;
        let mut remaining = self.remaining;
        let mut out = Outcome::default();
        while wait <= 1e-9 && remaining > 0 {
            out.operations.push(TargetOperation {
                target: self.target,
                operation: Modification::Damage {
                    amount: self.damage + self.attack_bonus,
                    source: Some(self.source),
                },
            });
            remaining -= 1;
            wait += self.interval;
        }
        out.finish = remaining == 0;
        if !out.finish {
            out.own_update = Some(Box::new((remaining, wait, true)));
        }
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(v) = update.downcast::<(u32, f64, bool)>() {
            (self.remaining, self.wait, self.started) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct MeleeImpact {
    target: StateId,
    source: StateId,
    damage: f64,
    attack_bonus: f64,
}
impl State for MeleeImpact {
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn is_basic_attack_effect(&self) -> bool {
        true
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::Damage {
                    amount: self.damage + self.attack_bonus,
                    source: Some(self.source),
                },
            }],
            finish: true,
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
