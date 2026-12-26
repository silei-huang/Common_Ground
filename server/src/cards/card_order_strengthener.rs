//! Owner-scoped CardOrderStrengthener melody, notes, mana zone and independent shadow cast.
use super::{shadow_attributes, CastContext};
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team,
};
use crate::geometry::{moving_circles_first_contact, Point};
use std::any::Any;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Melody {
    Ascending(u32),
    Descending,
    Mana,
}

/// Process actual paid card costs; successful patterns retain the last value,
/// while an unsuccessful triple retains the last two values.
pub(crate) fn advance(sequence: &mut Vec<u32>, cost: u32) -> Option<Melody> {
    sequence.push(cost);
    if sequence.len() < 3 {
        return None;
    }
    let [a, b, c] = [
        sequence[sequence.len() - 3],
        sequence[sequence.len() - 2],
        sequence[sequence.len() - 1],
    ];
    let result = if [a, b, c] == [5, 6, 2] {
        Some(Melody::Mana)
    } else if a < b && b < c {
        Some(Melody::Ascending(c))
    } else if a > b && b > c {
        Some(Melody::Descending)
    } else {
        None
    };
    if result.is_some() {
        *sequence = vec![c];
    } else {
        *sequence = vec![b, c];
    }
    result
}

/// Owner-scoped listener for committed player-card events.
pub(crate) struct CardOrderStrengthener {
    owner: usize,
    source: StateId,
    sequence: Vec<u32>,
    seed: u64,
    unsupported: u32,
}
impl CardOrderStrengthener {
    pub(crate) fn new(owner: usize, source: StateId, seed: u64) -> Self {
        Self {
            owner,
            source,
            sequence: Vec::new(),
            seed,
            unsupported: 0,
        }
    }
    pub(crate) fn sequence(&self) -> &[u32] {
        &self.sequence
    }
    pub(crate) fn owner(&self) -> usize {
        self.owner
    }
    #[cfg(test)]
    pub(crate) fn unsupported(&self) -> u32 {
        self.unsupported
    }
}
impl State for CardOrderStrengthener {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let cfg = &view.config().card_order_strengthener;
        let mut sequence = self.sequence.clone();
        let mut seed = self.seed;
        let mut unsupported = self.unsupported;
        let mut out = Outcome::default();
        for event in view.events() {
            let super::CardEvent::PlayerCardAccepted(ctx, windup) = event else {
                continue;
            };
            if ctx.owner != self.owner
                || ctx.source != self.source
                || ctx.invocation != super::Invocation::PlayerCard
                || !ctx.cost.is_finite()
                || ctx.cost < 0.
                || ctx.cost.fract() != 0.
                || ctx.cost > u32::MAX as f64
            {
                continue;
            }
            let Some(melody) = advance(&mut sequence, ctx.cost as u32) else {
                continue;
            };
            let Some(unit) = view.get(self.source).and_then(|s| s.unit()) else {
                continue;
            };
            let origin = unit.dynamic.position;
            match melody {
                Melody::Ascending(count) => {
                    let mut note_context = ctx.clone();
                    note_context.invocation = super::Invocation::Effect;
                    note_context.instance_id = None;
                    note_context.cost = 0.;
                    out.spawn.push(Box::new(Notes::new(
                        note_context,
                        origin,
                        unit.base.attack_damage,
                        count,
                        cfg.note_first_delay,
                        cfg.note_interval,
                        cfg.note_speed,
                        seed,
                    )));
                    seed = seed.wrapping_add(0x9e3779b97f4a7c15);
                }
                Melody::Mana => out.spawn.push(Box::new(ManaZone::new(
                    self.source,
                    origin,
                    cfg.mana_radius,
                    cfg.mana_interval,
                    cfg.mana_amount,
                ))),
                Melody::Descending => {
                    if let Some(shadow) =
                        Shadow::new(ctx.clone(), cfg.shadow_delay + windup, cfg.shadow_scale)
                    {
                        out.spawn.push(Box::new(shadow));
                    } else {
                        unsupported = unsupported.saturating_add(1);
                    }
                }
            }
        }
        out.own_update = Some(Box::new((sequence, seed, unsupported)));
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(value) = update.downcast::<(Vec<u32>, u64, u32)>() {
            (self.sequence, self.seed, self.unsupported) = *value;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A fixed world-space area. Its two discrete resource operations are committed
/// by the normal Grade machinery, independently of visual-frame reception.
pub(crate) struct ManaZone {
    owner: StateId,
    center: Point,
    radius: f64,
    interval: f64,
    amount: f64,
    elapsed: f64,
    pulses: u8,
}
impl ManaZone {
    pub(crate) fn new(
        owner: StateId,
        center: Point,
        radius: f64,
        interval: f64,
        amount: f64,
    ) -> Self {
        Self {
            owner,
            center,
            radius,
            interval,
            amount,
            elapsed: 0.,
            pulses: 0,
        }
    }
}
impl State for ManaZone {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn area_visual(&self, _: &BattleView<'_>) -> Option<AreaVisual> {
        Some(AreaVisual {
            half_angle: None,
            center: self.center,
            radius: self.radius,
            progress: (self.elapsed / (self.interval * 2.)).clamp(0., 1.),
            visual: "card_order_strengthener_mana",
            health: None,
            max_health: None,
            source: None,
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let elapsed = self.elapsed + view.dt;
        let mut pulses = self.pulses;
        let mut out = Outcome::default();
        while pulses < 2 && elapsed + 1e-9 >= self.interval * f64::from(pulses + 1) {
            pulses += 1;
            if view
                .get(self.owner)
                .filter(|s| !s.is_dead())
                .and_then(|s| s.unit())
                .is_some_and(|u| {
                    u.dynamic.health > 0.
                        && u.dynamic.position.distance(self.center) <= self.radius + 1e-9
                })
            {
                out.operations.push(TargetOperation {
                    target: self.owner,
                    operation: Modification::AddMana {
                        amount: self.amount,
                    },
                });
            }
        }
        out.finish = pulses == 2;
        if !out.finish {
            out.own_update = Some(Box::new((elapsed, pulses)));
        }
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(value) = update.downcast::<(f64, u8)>() {
            (self.elapsed, self.pulses) = *value;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

fn pick(seed: &mut u64, count: usize) -> usize {
    let bound = count as u64;
    let threshold = bound.wrapping_neg() % bound;
    loop {
        *seed = seed.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = *seed;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^= x >> 31;
        if x >= threshold {
            return (x % bound) as usize;
        }
    }
}

fn target(view: &BattleView<'_>, origin: Point, team: Team, seed: &mut u64) -> Option<StateId> {
    let candidates =
        crate::targeting::ranked_combat_targets(view, origin, team, f64::MAX, |_, _| true, |_| 0);
    (!candidates.is_empty()).then(|| candidates[pick(seed, candidates.len())].id)
}

/// The sequence itself survives its owner; each note chooses a target separately.
pub(crate) struct Notes {
    ctx: CastContext,
    origin: Point,
    damage: f64,
    first: f64,
    interval: f64,
    speed: f64,
    elapsed: f64,
    count: u32,
    emitted: u32,
    seed: u64,
}
impl Notes {
    pub(crate) fn new(
        ctx: CastContext,
        origin: Point,
        damage: f64,
        count: u32,
        first: f64,
        interval: f64,
        speed: f64,
        seed: u64,
    ) -> Self {
        Self {
            ctx,
            origin,
            damage,
            first,
            interval,
            speed,
            elapsed: 0.,
            count,
            emitted: 0,
            seed,
        }
    }
}
impl State for Notes {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let elapsed = self.elapsed + view.dt;
        let mut emitted = self.emitted;
        let mut seed = self.seed;
        let origin = view
            .get(self.ctx.source)
            .and_then(|s| s.position())
            .unwrap_or(self.origin);
        let mut out = Outcome::default();
        while emitted < self.count
            && elapsed + 1e-9 >= self.first + self.interval * f64::from(emitted)
        {
            if let Some(target) = target(view, origin, self.ctx.team, &mut seed) {
                out.spawn.push(Box::new(Note {
                    ctx: self.ctx.clone(),
                    position: origin,
                    target: Some(target),
                    damage: self.damage,
                    speed: self.speed,
                    seed,
                }));
            }
            emitted += 1;
        }
        out.finish = emitted == self.count;
        if !out.finish {
            out.own_update = Some(Box::new((elapsed, emitted, seed, origin)));
        }
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(u) = update.downcast::<(f64, u32, u64, Point)>() {
            (self.elapsed, self.emitted, self.seed, self.origin) = *u;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

struct Note {
    ctx: CastContext,
    position: Point,
    target: Option<StateId>,
    damage: f64,
    speed: f64,
    seed: u64,
}
impl State for Note {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((self.position, self.ctx.team, "card_order_strengthener_note"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut seed = self.seed;
        let valid = |id: StateId| {
            let s = view
                .get(id)
                .filter(|s| !s.is_dead() && s.tracking_target_available())?;
            if let Some(u) = s.combat_target() {
                (u.team != self.ctx.team && u.dynamic.health > 0.)
                    .then_some((u.dynamic.position, u.hit_radius))
            } else {
                let body = s.auxiliary_target()?;
                (body.team != self.ctx.team).then_some((body.position, body.radius))
            }
        };
        let chosen = self
            .target
            .filter(|&id| valid(id).is_some())
            .or_else(|| target(view, self.position, self.ctx.team, &mut seed));
        let Some((id, (target, radius))) = chosen.and_then(|id| valid(id).map(|u| (id, u))) else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let delta = target - self.position;
        let travel = delta.normalized().unwrap_or(Point { x: 0., y: 0. })
            * (self.speed * view.dt).min(delta.length());
        if moving_circles_first_contact(
            self.position,
            travel,
            target,
            Point { x: 0., y: 0. },
            radius,
        )
        .is_some()
        {
            return Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: id,
                    operation: Modification::Damage {
                        amount: self.damage,
                        source: Some(self.ctx.source),
                    },
                }],
                ..Outcome::default()
            };
        }
        Outcome {
            own_update: Some(Box::new((self.position + travel, Some(id), seed))),
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(u) = update.downcast::<(Point, Option<StateId>, u64)>() {
            (self.position, self.target, self.seed) = *u;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Shadow copy for effects whose scaled attributes are already explicit in the
/// effective context. Other effects must not be routed here until their damage
/// and generated-unit scaling have a verified shared representation.
pub(crate) struct Shadow {
    ctx: CastContext,
    remaining: f64,
    scale: f64,
}

impl Shadow {
    pub(crate) fn new(ctx: CastContext, delay: f64, scale: f64) -> Option<Self> {
        (shadow_attributes(&ctx.effect_id).is_some_and(|keys| {
            keys.iter().all(|key| {
                ctx.values
                    .get(*key)
                    .is_some_and(|v| v.is_finite() && *v > 0.)
            })
        }) && delay.is_finite()
            && delay >= 0.
            && scale.is_finite()
            && scale > 0.)
            .then_some(Self {
                ctx,
                remaining: delay,
                scale,
            })
    }
}
impl State for Shadow {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        if self.remaining > view.dt + 1e-9 {
            return Outcome {
                own_update: Some(Box::new(self.remaining - view.dt)),
                ..Outcome::default()
            };
        }
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        let Some(unit) = view.get(self.ctx.source).and_then(|state| state.unit()) else {
            return out;
        };
        let Some(def) = view.config().card_definitions.get(&self.ctx.kind) else {
            return out;
        };
        let Some(strategy) = crate::auto_target::definition_strategy(def) else {
            return out;
        };
        let Some(selection) =
            crate::auto_target::resolve(view, self.ctx.source, self.ctx.team, strategy, def)
        else {
            return out;
        };
        let origin = unit.dynamic.position;
        let (target, target_unit) = match selection {
            crate::auto_target::Selection::Position(p) => (p, None),
            crate::auto_target::Selection::Unit(id, p) => (p, Some(id)),
            crate::auto_target::Selection::PositionIndependent => (origin, None),
        };
        let mut ctx = self.ctx.clone();
        for key in shadow_attributes(&ctx.effect_id).unwrap_or(&[]) {
            if let Some(value) = ctx.values.get_mut(*key) {
                *value = (*value * self.scale).round();
            }
        }
        if matches!(
            ctx.effect_id.as_str(),
            "growing_snowball"
                | "linked_damage"
                | "flying_broomstick"
                | "biting_cat"
                | "cast_reverser"
                | "bouncing_control"
                | "multi_ice"
                | "bouncing_dart"
                | "bouncing_aoe"
                | "slowing_poison"
                | "disarming"
                | "circling_birds"
                | "player_clone"
                | "crystal_ball"
                | "merging_fire"
                | "invincible_mover"
        ) {
            ctx.runtime.damage_scale = Some(self.scale);
        }
        ctx.invocation = super::Invocation::Effect;
        ctx.runtime.source_control_bound = Some(false);
        ctx.runtime.source_position_bound = Some(ctx.effect_id == "circling_birds");
        ctx.instance_id = None;
        ctx.cost = 0.;
        ctx.origin = Some(origin);
        ctx.target = target;
        ctx.target_unit = target_unit;
        if ctx.values.get("hostile_channel") == Some(&1.) {
            let radius = ctx.values.get("selection_radius").copied().unwrap_or(0.);
            ctx.target_unit = crate::targeting::nearest_unit_in_circle(
                view,
                target,
                radius,
                |id, state, unit| {
                    unit.team != ctx.team
                        && !state.is_dead()
                        && unit.dynamic.health > 0.
                        && !view.protected_from(id, ctx.team, origin)
                },
            );
        }
        let direction = target - origin;
        if direction.length() > 0. {
            ctx.facing = direction.y.atan2(direction.x);
        }
        if let Some(effect) = super::execute(ctx) {
            out.spawn.push(effect);
        }
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(remaining) = update.downcast::<f64>() {
            self.remaining = *remaining;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
#[path = "card_order_strengthener/tests/tests.rs"]
mod tests;
