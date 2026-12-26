//! Authoritative battle core. Grade/Outcome ordering is a current implementation
//! contract; individual unverified mechanism values remain working assumptions.
use crate::attributes::{BaseAttributes, EffectiveAttributes, Modifier, Modifiers};
use crate::geometry::{Point, Rect};
use crate::player::{self, Casting, MoveWindow, PlayerData, PrivateSnapshot};
use serde::{Deserialize, Serialize};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

#[path = "battle/inputs.rs"]
mod inputs;
#[path = "battle/rescue.rs"]
mod rescue;
#[path = "battle/scheduler.rs"]
mod scheduler;
#[path = "battle/settlement.rs"]
mod settlement;
#[path = "battle/snapshot_build.rs"]
mod snapshot_build;

pub const UNIT_GRADE: Grade = Grade(0);
/// Server-validated setup; distinct from the legacy test fixture in BattleConfig.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LoadoutCard {
    pub kind: String,
    pub level: u32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerLoadout {
    pub cards: Vec<LoadoutCard>,
    pub companions: Vec<LoadoutCard>,
    pub echo: Option<String>,
}
#[cfg(test)]
#[path = "battle/tests/loadout_tests.rs"]
mod loadout_tests;
impl PlayerLoadout {
    pub fn validate(&self, cfg: &BattleConfig) -> Result<(), &'static str> {
        if self.cards.len() != 8 {
            return Err("deck_requires_eight_cards");
        }
        if self.companions.len() > 3 {
            return Err("too_many_companions");
        }
        if self.echo.as_deref().is_some_and(|v| {
            !matches!(
                v,
                "expensive_spell_caster"
                    | "cheap_spell_caster"
                    | "six_companion_carrier"
                    | "resource_converter"
                    | "teleporter"
                    | "normal_attack_striker"
                    | "healer"
                    | "five_cost_animal_strengthener"
                    | "big_animal_strengthener"
                    | "three_colored"
                    | "bond_strengthener"
                    | "dark_caster_commander"
                    | "card_order_strengthener"
            )
        }) {
            return Err("unsupported_echo");
        }
        if self.echo.as_deref() == Some("five_cost_animal_strengthener")
            && cfg.five_cost_animal_strengthener.levels.is_empty()
        {
            return Err("five_cost_animal_strengthener_configuration_incomplete");
        }
        if self.echo.as_deref() == Some("dark_caster_commander")
            && cfg.dark_caster_commander.levels.is_empty()
        {
            return Err("dark_caster_commander_configuration_incomplete");
        }
        let mut seen = BTreeSet::new();
        for (card, companion) in self
            .cards
            .iter()
            .map(|c| (c, false))
            .chain(self.companions.iter().map(|c| (c, true)))
        {
            if !seen.insert(&card.kind) {
                return Err("duplicate_card");
            }
            let def = player::definition(&card.kind, cfg).ok_or("unknown_card")?;
            if if companion {
                def.category != "companion"
            } else {
                !matches!(def.category.as_str(), "spell" | "summon")
            } {
                return Err("invalid_category");
            }
            if !def.supports_level(card.level) {
                return Err("unsupported_level");
            }
        }
        Ok(())
    }
}

#[path = "battle/config.rs"]
mod config;
#[cfg(test)]
use config::UniqueConfigValue;
// Preserve the existing Battle module type paths after moving the definitions.
#[allow(unused_imports)]
pub use config::{
    BattleConfig, BattleMode, DarkCasterCommanderConfig, DarkCasterCommanderLevel, ResourceConverterEchoConfig, TeleporterEchoConfig,
    DuoConfig, CardOrderStrengthenerEchoConfig, BigAnimalStrengthenerEchoConfig, HealerEchoConfig, RedEchoConfig,
    FiveCostAnimalStrengthenerEchoConfig, FiveCostAnimalStrengthenerLevelValues, BondStrengthenerEchoConfig, NormalAttackStrikerEchoConfig, SixCompanionCarrierEchoConfig,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Team {
    A,
    B,
}
/// Restrict ordinary ground movement at an opposing protective boundary.
/// A body already inside is left free to move; that case is not yet calibrated.
fn constrain_barrier_movement(
    start: Point,
    end: Point,
    radius: f64,
    team: Team,
    height: Height,
    barriers: &[(Point, Team, f64)],
) -> Point {
    if height != Height::Ground {
        return end;
    }
    let mut position = start;
    let mut remaining = end - start;
    // Resolve the first swept contact, then retain only the tangential part of
    // the remaining motion. Recheck other barriers; no pathfinding is implied.
    for _ in 0..4 {
        let mut first: Option<(f64, Point)> = None;
        for &(center, owner, shield_radius) in barriers {
            if owner == team {
                continue;
            }
            let combined = radius + shield_radius;
            let offset = position - center;
            let distance = offset.length();
            if distance < combined - 1e-9 {
                continue;
            }
            if distance <= combined + 1e-9 && offset.dot(remaining) >= 0. {
                continue;
            }
            if let Some(t) = crate::geometry::moving_circles_first_contact(
                position,
                remaining,
                center,
                Point { x: 0., y: 0. },
                combined,
            ) {
                if first.is_none_or(|(old, _)| t < old) {
                    first = Some((t, center));
                }
            }
        }
        let Some((t, center)) = first else {
            return position + remaining;
        };
        position = position + remaining * t;
        let rest = remaining * (1. - t);
        let Some(normal) = (position - center).normalized() else {
            return position;
        };
        remaining = rest - normal * rest.dot(normal).min(0.);
        if remaining.length() <= 1e-12 {
            return position;
        }
    }
    position
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitKind {
    Player,
    Companion,
    Animal,
    Clone,
    Structure,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Height {
    Ground,
    Air,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StateId(pub(crate) u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Grade(pub u8);

pub struct UnitDynamic {
    pub position: Point,
    pub facing: f64,
    pub health: f64,
}
/// A damageable battlefield object with geometry but no ordinary Unit HP.
#[derive(Clone, Copy)]
pub struct AuxiliaryTarget {
    pub position: Point,
    pub team: Team,
    pub height: Height,
    pub kind: UnitKind,
    pub radius: f64,
    pub collision_radius: Option<f64>,
}
fn auxiliary_collision_body(id: StateId, state: &dyn State) -> Option<crate::collision::Body> {
    let target = state.auxiliary_target()?;
    let radius = target.collision_radius?;
    (radius.is_finite() && radius > 0. && !state.is_dead()).then_some(crate::collision::Body {
        id: id.0,
        position: target.position,
        desired: Point { x: 0., y: 0. },
        radius,
        layer: target.height,
        separates: true,
        accepts_displacement: false,
    })
}
pub(crate) fn placement_occupant(
    state: &dyn State,
    params: crate::collision::Parameters,
) -> Option<(Point, f64)> {
    if state.is_dead() {
        return None;
    }
    if let Some(unit) = state.unit() {
        return (unit.dynamic.health > 0.)
            .then(|| {
                state
                    .effective_collision_profile(params)?
                    .placement_radius
                    .map(|r| (unit.dynamic.position, r))
            })
            .flatten();
    }
    let target = state.auxiliary_target()?;
    let radius = target.collision_radius?;
    (radius.is_finite() && radius > 0.).then_some((target.position, radius))
}
pub struct Unit {
    pub base: BaseAttributes,
    pub dynamic: UnitDynamic,
    pub modifiers: Modifiers,
    pub team: Team,
    pub kind: UnitKind,
    pub height: Height,
    pub hit_radius: f64,
}
impl Unit {
    pub fn effective(&self) -> EffectiveAttributes {
        self.modifiers.effective()
    }
    pub fn damage(&mut self, amount: f64) {
        let incoming = amount * self.effective().damage_taken_multiplier;
        self.dynamic.health -= self.modifiers.absorb_damage(incoming);
    }
    /// Multiply only the part absorbed by shields; unshielded HP retains base damage.
    fn damage_against_shields(&mut self, amount: f64, factor: f64, rounded: bool) {
        let incoming = amount * self.effective().damage_taken_multiplier;
        let incoming = if rounded { incoming.round() } else { incoming };
        let scaled = (incoming * factor).min(f64::MAX);
        let remaining = self.modifiers.absorb_damage(scaled) / factor;
        self.dynamic.health -= if rounded {
            remaining.round()
        } else {
            remaining
        };
    }
    fn damage_echo(&mut self, amount: f64) {
        let incoming = (amount * self.effective().damage_taken_multiplier).round();
        let health_damage = self.modifiers.absorb_damage(incoming).round();
        self.dynamic.health -= health_damage;
    }
    fn heal_echo(&mut self, amount: f64) {
        let effective = (amount * self.effective().healing_taken_multiplier).round();
        self.dynamic.health = (self.dynamic.health + effective).min(self.base.max_health);
    }
    pub fn sudden_death_damage(&mut self, amount: f64) {
        let effects = self.modifiers.effective();
        if !effects.sudden_death_immune {
            let remaining = self.dynamic.health - amount;
            self.dynamic.health = if remaining <= 0.0 && effects.prevent_lethal {
                1.0
            } else {
                remaining
            };
        }
    }
    pub fn heal(&mut self, amount: f64) {
        let amount = amount * self.effective().healing_taken_multiplier;
        let amount = if self.modifiers.lightning_healing_active() {
            amount.round()
        } else {
            amount
        };
        self.dynamic.health = (self.dynamic.health + amount).min(self.base.max_health);
    }
}
/// Temporary semantic operations. `source` is attribution, not an ownership dependency.
pub enum Modification {
    GrantRonBishop {
        damage: f64,
        speed: f64,
    },
    ConsumeRonBishop,
    RegisterBirdFlock {
        count: u8,
        reduction: f64,
    },
    RemoveBirdFlock,
    IncreaseMaxHealth {
        amount: f64,
    },
    HealerAttackCommitted,
    AddCrystalGroup(crate::cards::crystal_ball::CrystalGroup),
    NotifySteal {
        name: String,
    },
    NotifyCardEvent {
        text: String,
    },
    ReplaceHand {
        cards: Vec<crate::player::CardInstance>,
    },
    InsertPreview {
        card: crate::player::CardInstance,
    },
    GrantShield {
        amount: f64,
    },
    DecayShield {
        percent: u32,
    },
    Damage {
        amount: f64,
        source: Option<StateId>,
    },
    /// Explicit execution ignores ordinary shields but preserves immunity and death timing.
    InstantDefeat {
        source: Option<StateId>,
    },
    AwardKillingMelonLayer,
    IncreaseLinkedDamageStacks,
    /// A mechanism-defined fixed health cost, independent of incoming damage modifiers.
    HealthCost {
        amount: f64,
    },
    Heal {
        amount: f64,
        source: Option<StateId>,
    },
    /// FiveCostAnimalStrengthener's castle allocation may increase an egg's initial health directly.
    FiveCostAnimalStrengthenerCastleHealth {
        amount: f64,
    },
    Register {
        id: u32,
        value: Modifier,
        control: bool,
    },
    RemoveModifier {
        id: u32,
    },
    /// Remove an owned modifier after all work in this grade has settled.
    RemoveModifierAfterGrade {
        id: u32,
        grade: Grade,
    },
    RegisterCostModifier {
        id: u32,
        modifier: std::sync::Arc<dyn player::CostModifier>,
    },
    RemoveCostModifier {
        id: u32,
    },
    AddMoves {
        amount: u32,
    },
    GrantTemporaryApparition {
        range: f64,
    },
    RemoveTemporaryApparition,
    BeginApparitionBonus,
    RegisterApparitionProvider {
        provider: StateId,
        minimum_moves: u32,
    },
    DiscountHand {
        amount: f64,
    },
    AddMana {
        amount: f64,
    },
    AddManaNominalFeedback {
        amount: f64,
    },
    ForcePosition {
        from: Point,
        to: Point,
        progress: f64,
        bounds: crate::movement::ForceBounds,
        stop_at_boundary: bool,
    },
    InterruptCast,
    InterruptRescue,
    InterruptKnockback,
    TerminateMove,
    CleanseMobility,
    CleanseCold,
    SetHeight(Height),
    SetBattlePosition(Point),
    /// A completed instantaneous displacement faces the actual displacement.
    InstantDisplacement {
        to: Point,
        own_half: bool,
        propagate_owner_move: bool,
    },
    Clear,
}
pub struct TargetOperation {
    pub target: StateId,
    pub operation: Modification,
}
#[derive(Default)]
pub struct Outcome {
    pub own_update: Option<Box<dyn Any + Send>>,
    pub operations: Vec<TargetOperation>,
    pub spawn: Vec<Box<dyn State>>,
    pub finish: bool,
    pub projectile: Option<crate::projectile::Motion>,
    pub events: Vec<crate::cards::CardEvent>,
    pub visuals: Vec<VisualEffect>,
}
pub enum Death {
    Finish,
    Update(Box<dyn Any + Send>),
}

/// Computation receives only shared access. All changes go through a deferred Outcome.
pub trait State: Send {
    fn grade(&self) -> Grade;
    /// Actual source of delayed damage, when the effect can outlive that source.
    fn damage_source(&self) -> Option<StateId> {
        self.effect_context().map(|ctx| ctx.source)
    }
    /// KillingMelon progress belongs to an eligible actual caster, not the team.
    fn killing_melon_layers(&self) -> Option<u8> {
        None
    }
    fn award_killing_melon_layer(&mut self) {}
    /// A multi-unit summon producer, whose immediate Unit children form one batch.
    fn five_cost_animal_strengthener_unit_batch(&self) -> bool {
        false
    }
    fn five_cost_animal_strengthener_castle_adds_health(&self) -> bool {
        false
    }
    /// Base attack timing of this particular unit, for effects that inherit it.
    fn basic_attack_timing(&self) -> Option<crate::attack::AttackTiming> {
        None
    }
    /// Classification belongs to the emitting effect, not the attacker or
    /// projectile interception policy: ordinary attacks may be non-interceptable.
    fn is_basic_attack_effect(&self) -> bool {
        false
    }
    /// Read from the Grade snapshot before operations commit.
    fn incoming_damage_multiplier(&self, _is_basic_attack: bool) -> f64 {
        1.
    }
    /// Units reserved by an accepted batch before individual States activate.
    fn summon_reservation(&self) -> usize {
        0
    }
    fn effect_context(&self) -> Option<&crate::cards::CastContext> {
        None
    }
    fn effect_is_executing(&self, _view: &BattleView<'_>) -> bool {
        true
    }
    /// Optional public visual for a moving non-Unit State.
    fn area_visual(&self, _view: &BattleView<'_>) -> Option<AreaVisual> {
        None
    }
    fn player_identity(&self) -> Option<usize> {
        None
    }
    fn active_cast_remaining(&self, _instance: u64) -> Option<f64> {
        None
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        None
    }
    fn unit_visual_name(&self) -> Option<&'static str> {
        None
    }
    fn collision_override_target(&self, _view: &BattleView<'_>) -> Option<StateId> {
        None
    }
    fn action_lock_owner(&self) -> Option<StateId> {
        None
    }
    /// A live channel may provide cold immunity before same-Grade operations
    /// commit, so freeze States consult the same immutable snapshot.
    fn cold_immunity_owner(&self) -> Option<StateId> {
        None
    }
    /// Whether a dependent forced movement may continue under this State.
    fn permits_owned_forced_move(&self, _view: &BattleView<'_>) -> bool {
        !self.is_dead() && self.unit().is_none_or(|unit| unit.dynamic.health > 0.)
    }
    /// An active special movement may define its knockdown return position.
    fn knockdown_return(&self) -> Option<(StateId, Point)> {
        None
    }
    fn unit_visual_status(&self) -> Option<(f64, bool)> {
        None
    }
    fn cast_visual(&self, _view: &BattleView<'_>) -> Option<CastVisual> {
        None
    }
    /// Runtime collision geometry is independent of targeting/hit radius.
    fn collision_profile(
        &self,
        params: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        let unit = self.unit()?;
        Some(crate::collision::Profile {
            radius: if unit.kind == UnitKind::Player {
                params.wizard_radius
            } else {
                params.unit_radius
            },
            placement_radius: (unit.kind == UnitKind::Player)
                .then_some(params.wizard_placement_radius),
            separates: true,
            accepts_displacement: true,
            special_stationary: false,
        })
    }
    /// Applies temporary physical-size modifiers without changing hurtboxes.
    fn effective_collision_profile(
        &self,
        params: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        let mut profile = self.collision_profile(params)?;
        let scale = self
            .unit()
            .map_or(1., |unit| unit.modifiers.collision_scale());
        profile.radius *= scale;
        profile.placement_radius = profile.placement_radius.map(|radius| radius * scale);
        Some(profile)
    }
    /// Skill displacement is independent of passive collision displacement.
    fn permits_skill_displacement(&self) -> bool {
        self.effective_collision_profile(crate::collision::Parameters::default())
            .is_none_or(|profile| !profile.special_stationary)
    }
    /// Desired autonomous displacement computed from the same immutable view.
    fn autonomous_displacement(&self, _id: StateId, _view: &BattleView<'_>) -> Point {
        Point { x: 0.0, y: 0.0 }
    }
    /// Preserve other state changes while a precomputed collision movement owns position.
    fn collision_committed_update(&self, update: Box<dyn Any + Send>) -> Box<dyn Any + Send> {
        update
    }

    fn unit(&self) -> Option<&Unit> {
        None
    }
    /// Read-only combat target geometry. Unlike `unit`, a target may be an
    /// independently managed structure with its own Grade and lifecycle.
    fn combat_target(&self) -> Option<&Unit> {
        self.unit()
    }
    fn auxiliary_target(&self) -> Option<AuxiliaryTarget> {
        None
    }
    /// Return true exactly once when a valid damage operation defeats this object.
    fn damage_auxiliary(&mut self, _amount: f64, _source: Option<StateId>) -> bool {
        false
    }
    /// True for a shield body whose health is directly damaged as a shield.
    fn is_shield_target(&self) -> bool {
        false
    }
    fn barrier(&self) -> Option<(Point, Team, f64, f64)> {
        None
    }
    fn damage_barrier(&mut self, _amount: f64) -> Option<(Point, f64)> {
        None
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        None
    }
    /// Members of a shared health pool retain separate positions and modifiers.
    fn shared_health_group(&self) -> Option<StateId> {
        None
    }
    fn position(&self) -> Option<Point> {
        self.unit().map(|unit| unit.dynamic.position)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome;
    fn apply_update(&mut self, update: Box<dyn Any + Send>);
    fn death(&self) -> Death {
        Death::Finish
    }
    /// Death is still resolved at UNIT_GRADE; descendants may emit deferred
    /// effects that activate on the following tick.
    fn death_outcome(&self, _id: StateId) -> Outcome {
        match self.death() {
            Death::Finish => Outcome {
                finish: true,
                ..Outcome::default()
            },
            Death::Update(update) => Outcome {
                own_update: Some(update),
                ..Outcome::default()
            },
        }
    }
    fn is_dead(&self) -> bool {
        false
    }
    fn can_be_auto_target(&self) -> bool {
        true
    }
    /// An existing tracking target can become unavailable without being destroyed.
    fn tracking_target_available(&self) -> bool {
        true
    }
    /// Some transient forms consume a projectile without taking its damage.
    fn accepts_projectile_contact(&self) -> bool {
        true
    }
    /// Discard a not-yet-active State when the committed higher-grade view rejects it.
    fn reject_pending(&self, _view: &BattleView<'_>) -> bool {
        false
    }
    fn on_end(&self, _view: &BattleView<'_>) -> Vec<Box<dyn State>> {
        Vec::new()
    }
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

pub struct BattleView<'a> {
    pub(crate) dt: f64,
    config: &'a BattleConfig,
    active: &'a BTreeMap<StateId, Box<dyn State>>,
    events: &'a [EventRecord],
    tick: u64,
    grade: Grade,
    bounds: Rect,
}
impl BattleView<'_> {
    pub fn tick(&self) -> u64 {
        self.tick
    }
    pub fn config(&self) -> &BattleConfig {
        self.config
    }
    pub fn configured_level_values(
        &self,
        kind: &str,
        level: u32,
    ) -> Result<Option<BTreeMap<String, f64>>, ()> {
        let Some(definition) = self.config.card_definitions.get(kind) else {
            return Ok(None);
        };
        if definition.levels.is_empty() && self.config.card_level_overrides(kind, level).is_none() {
            return Ok(None);
        }
        let mut values = definition.effect_level_values(level).ok_or(())?;
        if let Some(overrides) = self.config.card_level_overrides(kind, level) {
            values.extend(overrides.clone());
        }
        if values.is_empty() {
            Ok(None)
        } else {
            Ok(Some(values))
        }
    }
    pub fn battlefield_bounds(&self) -> Rect {
        self.bounds
    }
    /// Events committed before this grade; same-grade events become visible next tick.
    pub fn events(&self) -> impl Iterator<Item = &crate::cards::CardEvent> {
        self.events
            .iter()
            .filter(move |e| {
                (e.tick == self.tick && e.grade.is_none_or(|g| g > self.grade))
                    || (e.tick + 1 == self.tick && e.grade.is_some_and(|g| g <= self.grade))
            })
            .map(|e| &e.event)
    }
    /// Inputs after this companion was accepted in the immediately preceding Tick.
    pub fn inputs_after_companion_acceptance(
        &self,
        owner: usize,
        instance: Option<u64>,
    ) -> impl Iterator<Item = &crate::cards::CardEvent> {
        self.events.iter().filter(move |e| e.tick.checked_add(1)==Some(self.tick) && e.grade.is_none())
            .map(|e|&e.event)
            .skip_while(move |e| !matches!(e, crate::cards::CardEvent::PlayerCompanionAccepted(c) if c.owner==owner && c.instance_id==instance))
            .skip(1)
    }
    pub fn get(&self, id: StateId) -> Option<&dyn State> {
        self.active.get(&id).map(Box::as_ref)
    }
    /// Whether an opposing shield protects this target from an external origin.
    pub fn protected_from(&self, target: StateId, attacking_team: Team, origin: Point) -> bool {
        let Some((target_team, position)) = self.get(target).and_then(|state| {
            state
                .unit()
                .map(|u| (u.team, u.dynamic.position))
                .or_else(|| state.auxiliary_target().map(|u| (u.team, u.position)))
        }) else {
            return false;
        };
        self.iter().any(|(_, state)| {
            state.barrier().is_some_and(|(center, team, radius, _)| {
                team == target_team
                    && team != attacking_team
                    && center.distance(position) <= radius
                    && center.distance(origin) > radius
            })
        })
    }
    /// Query living enemy Unit circles against a forward strip; stable IDs break entry ties.
    pub fn enemy_units_in_strip(
        &self,
        origin: Point,
        direction: Point,
        half_width: f64,
        team: Team,
    ) -> Vec<(StateId, f64)> {
        let mut hits: Vec<_> = self
            .iter()
            .filter_map(|(id, state)| {
                let (target_team, position, radius, alive) =
                    if let Some(unit) = state.combat_target() {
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
                if target_team == team
                    || state.is_dead()
                    || !alive
                    || self.protected_from(id, team, origin)
                {
                    return None;
                }
                crate::geometry::forward_strip_entry(
                    origin, direction, half_width, position, radius,
                )
                .map(|entry| (id, entry))
            })
            .collect();
        hits.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        hits
    }
    pub fn iter(&self) -> impl Iterator<Item = (StateId, &dyn State)> {
        self.active.iter().map(|(&id, s)| (id, s.as_ref()))
    }
}

pub struct PlayerState {
    pub player_id: usize,
    pub unit: Unit,
    pub target: Point,
    pub data: PlayerData,
    pub attack: crate::attack::PlayerAttack,
    pub attack_config: BattleConfig,
    pub(crate) rescue_target: Option<usize>,
    knockdowns: u8,
    rescue_progress: f64,
    protection_remaining: f64,
    dead: bool,
}
impl PlayerState {
    /// Uncommitted voluntary movement from the current Grade snapshot.
    fn desired_movement(&self, dt: f64) -> Option<(Point, Option<f64>)> {
        let effective = self.unit.effective();
        if self.dead
            || effective.block_move
            || self.data.soft_action_remaining > 1e-9
            || self
                .data
                .casting
                .as_ref()
                .is_some_and(|cast| !cast.definition.continue_move)
            || self.data.movement.is_none()
        {
            return None;
        }
        let (position, facing) = move_towards(
            self.unit.dynamic.position,
            self.target,
            crate::attributes::effective_move_speed(
                self.unit.base.move_speed,
                effective.move_speed_multiplier,
            ),
            dt,
        );
        Some((position - self.unit.dynamic.position, facing))
    }
}
impl State for PlayerState {
    fn autonomous_displacement(&self, _: StateId, view: &BattleView<'_>) -> Point {
        self.desired_movement(view.dt)
            .map_or(Point { x: 0., y: 0. }, |(delta, _)| delta)
    }
    fn killing_melon_layers(&self) -> Option<u8> {
        Some(self.data.killing_melon_layers)
    }
    fn award_killing_melon_layer(&mut self) {
        if self
            .data
            .deck
            .iter()
            .any(|card| card.kind == "killing_melon")
        {
            self.data.killing_melon_layers = self.data.killing_melon_layers.saturating_add(1).min(4);
        }
    }
    fn basic_attack_timing(&self) -> Option<crate::attack::AttackTiming> {
        Some(crate::attack::AttackTiming::cycle(
            self.attack_config.player_attack_windup,
            self.attack_config.player_attack_period,
            self.attack_config.player_attack_fixed,
        ))
    }
    fn player_identity(&self) -> Option<usize> {
        Some(self.player_id)
    }
    fn active_cast_remaining(&self, instance: u64) -> Option<f64> {
        self.data
            .casting
            .as_ref()
            .filter(|cast| cast.card.id == instance)
            .map(|cast| cast.remaining)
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
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let (attack, shot) = crate::attack::advance(self, id, view, &self.attack_config);
        let attacking = attack.target.is_some() && !self.unit.effective().block_attack;
        let aim = if self.data.casting.is_none() && attacking {
            attack
                .target
                .and_then(|id| view.get(id))
                .and_then(|state| state.position())
        } else {
            None
        };
        let facing = aim.and_then(|target| {
            let d = target - self.unit.dynamic.position;
            if d.length() > 0.0 {
                Some(d.y.atan2(d.x))
            } else {
                None
            }
        });
        let mut outcome = Outcome::default();
        let consume_crystals = shot.is_some() && !self.unit.modifiers.crystal_groups.is_empty();
        if let Some(shot) = shot {
            if consume_crystals {
                outcome.spawn.extend(crate::cards::crystal_ball::shots(
                    &self.unit.modifiers.crystal_groups,
                    id,
                    &self.unit,
                    self.unit.dynamic.position,
                    attack.target.unwrap(),
                    self.attack_config.player_projectile_lifetime,
                    crate::attack::player_damage(self, &self.attack_config),
                ));
            } else if self.data.echo.as_deref() == Some("healer")
                && attack
                    .target
                    .is_some_and(|target| crate::attack::healer_heal_valid(self, id, target, view))
            {
                let target = attack.target.unwrap();
                let cfg = &self.attack_config.healer;
                let layers = (attack.healer_commits / cfg.attacks_per_layer).min(cfg.max_layers);
                let ally = view.get(target).and_then(|s| s.unit()).unwrap();
                let multiplier = if ally.kind == UnitKind::Player {
                    1.
                } else {
                    cfg.summon_multiplier + cfg.bonus_per_layer * layers as f64
                };
                outcome.spawn.push(Box::new(crate::cards::healer::HealShot {
                    position: self.unit.dynamic.position,
                    target,
                    source: id,
                    team: self.unit.team,
                    amount: (crate::attack::player_damage(self, &self.attack_config)
                        * cfg.heal_multiplier
                        * multiplier)
                        .round(),
                    speed: self.attack_config.test_projectile_speed,
                    remaining: self.attack_config.player_projectile_lifetime,
                }));
            } else if self.data.echo.as_deref() == Some("normal_attack_striker")
                && attack.normal_attack_striker_commits % 2 == 0
            {
                let config = &self.attack_config.normal_attack_striker;
                outcome
                    .spawn
                    .push(Box::new(crate::cards::normal_attack_striker::Shot {
                        position: self.unit.dynamic.position,
                        target: attack.target.unwrap(),
                        source: id,
                        team: self.unit.team,
                        damage: shot.damage,
                        speed: config.first_speed,
                        bounce_speed: config.bounce_speed,
                        bounce_range: config.bounce_range,
                        remaining: self.attack_config.player_projectile_lifetime,
                        bounced: false,
                        seed: view.config().battle_seed.unwrap_or(0) ^ id.0 ^ view.tick(),
                    }));
            } else {
                outcome.spawn.push(Box::new(shot));
            }
        }
        let cast_remaining = self.data.casting.as_ref().map(|cast| {
            let remaining = (cast.remaining - view.dt).max(0.0);
            let remaining = if remaining <= 1e-9 { 0.0 } else { remaining };
            if remaining <= 0.0 {
                let mut context = cast.context.clone();
                context.origin = Some(self.unit.dynamic.position);
                context.facing = self.unit.dynamic.facing;
                if !cast.definition.runs_during_windup() {
                    if let Some(effect) = crate::cards::execute(context) {
                        outcome.spawn.push(effect);
                    }
                }
            }
            remaining
        });
        outcome.own_update = Some(Box::new(PlayerUpdate {
            attack,
            cast_remaining,
            facing,
            consume_crystals,
            soft_action_remaining: if consume_crystals {
                self.unit
                    .modifiers
                    .crystal_groups
                    .iter()
                    .map(|g| g.throw_lock)
                    .fold(0., f64::max)
            } else {
                (self.data.soft_action_remaining - view.dt).max(0.)
            },
        }));
        outcome
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        match update.downcast::<PlayerUpdate>() {
            Ok(value) => {
                self.attack = value.attack;
                self.data.soft_action_remaining = value.soft_action_remaining;
                if value.consume_crystals {
                    self.unit.modifiers.crystal_groups.clear();
                }
                if let Some(facing) = value.facing {
                    self.unit.dynamic.facing = facing;
                }
                if let (Some(remaining), Some(cast)) =
                    (value.cast_remaining, &mut self.data.casting)
                {
                    cast.remaining = remaining;
                    if remaining <= 0.0 {
                        self.data.casting = None;
                    }
                }
            }
            Err(update) => {
                if let Ok(dead) = update.downcast::<bool>() {
                    self.dead = *dead;
                    if *dead {
                        self.data.soft_action_remaining = 0.;
                    }
                }
            }
        }
    }
    fn death(&self) -> Death {
        Death::Update(Box::new(true))
    }
    fn is_dead(&self) -> bool {
        self.dead
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

struct PlayerUpdate {
    attack: crate::attack::PlayerAttack,
    cast_remaining: Option<f64>,
    facing: Option<f64>,
    consume_crystals: bool,
    soft_action_remaining: f64,
}

include!("battle/snapshot.rs");

pub struct Command {
    pub player: usize,
    pub target: Point,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveSource {
    GroundClick,
    CardDrag,
    CardAim,
    HudTap,
}
pub enum Input {
    Move(Command),
    MoveWithSource {
        command: Command,
        source: MoveSource,
    },
    Cast {
        player: usize,
        card_id: u64,
        target: Point,
    },
    CastSelf {
        player: usize,
        card_id: u64,
        target: Point,
    },
    Companion {
        player: usize,
        card_id: u64,
        target: Point,
    },
    AutoCard {
        player: usize,
        card_id: u64,
    },
    AutoCompanion {
        player: usize,
        card_id: u64,
    },
    Rescue {
        player: usize,
        target_player: usize,
    },
}

/// Returns a new position and, only when moving, the movement direction in radians.
pub fn move_towards(position: Point, target: Point, speed: f64, dt: f64) -> (Point, Option<f64>) {
    let delta = target - position;
    let distance = delta.length();
    let step = (speed * dt).max(0.0);
    if distance == 0.0 || step == 0.0 {
        return (position, None);
    }
    let angle = delta.y.atan2(delta.x);
    if distance <= step {
        (target, Some(angle))
    } else {
        (position + delta * (step / distance), Some(angle))
    }
}

struct EventRecord {
    tick: u64,
    grade: Option<Grade>,
    event: crate::cards::CardEvent,
}

// Integer inputs use exact rational arithmetic; fractional input keeps existing f64 semantics.
fn echo_amount(value: f64, numerator: u128) -> f64 {
    if value.is_finite() && value >= 0. && value.fract() == 0. && value <= u64::MAX as f64 {
        (((value as u128) * numerator + 50) / 100) as f64
    } else {
        (value * numerator as f64 / 100.).round()
    }
}
pub struct Battle {
    active: BTreeMap<StateId, Box<dyn State>>,
    mode: BattleMode,
    pending: BTreeMap<StateId, Box<dyn State>>,
    next_id: u64,
    tick: u64,
    config: BattleConfig,
    elapsed: f64,
    dt: f64,
    result: Option<BattleResult>,
    events: Vec<EventRecord>,
    effects_started: BTreeSet<StateId>,
    visual_effects: Vec<(f64, VisualEffect)>,
    visual_retention: f64,
    next_visual_id: u64,
    sudden_death_count: u64,
    sudden_death_pre_health: Option<[(usize, f64); 2]>,
    equal_lethal_home: Option<usize>,
    collision_pending: BTreeMap<StateId, (Point, Point)>,
    collision_bodies: Vec<crate::collision::Body>,
    /// Source ownership snapshots for active or pending effects, including bullets.
    credited_owners: BTreeMap<StateId, usize>,
    /// Fallback for a delayed effect after its actual source has left the battle.
    effect_source_damage: BTreeMap<StateId, (StateId, f64)>,
}
impl Battle {
    pub fn new(config: BattleConfig) -> Self {
        Self::new_inner(config, None, BattleMode::Solo)
    }
    /// Validate both loadouts before constructing any battle state.
    pub fn with_loadouts(
        config: BattleConfig,
        loadouts: [PlayerLoadout; 2],
    ) -> Result<Self, &'static str> {
        for loadout in &loadouts {
            loadout.validate(&config)?;
        }
        Ok(Self::new_inner(
            config,
            Some(Vec::from(loadouts)),
            BattleMode::Solo,
        ))
    }
    /// Construct a four-player battle after validating its loadouts and mode configuration.
    pub fn with_duo_loadouts(
        mut config: BattleConfig,
        loadouts: [PlayerLoadout; 4],
    ) -> Result<Self, &'static str> {
        if !config.duo.valid() {
            return Err("invalid_duo_config");
        }
        for loadout in &loadouts {
            loadout.validate(&config)?;
        }
        for (kind, levels) in &config.duo.card_level_overrides {
            let definition = config
                .card_definitions
                .get(kind)
                .ok_or("invalid_duo_card_override")?;
            for (&level, overrides) in levels {
                let mut values = definition.parameters.clone();
                values.extend(
                    definition
                        .effect_level_values(level)
                        .ok_or("invalid_duo_card_override")?,
                );
                if overrides.is_empty()
                    || overrides.iter().any(|(key, value)| {
                        !values.contains_key(key) || !value.is_finite() || *value < 0.
                    })
                {
                    return Err("invalid_duo_card_override");
                }
                values.extend(overrides.clone());
                if !crate::cards::valid_effect_values(&definition.effect_id, &values) {
                    return Err("invalid_duo_card_override");
                }
            }
        }
        config.active_card_level_overrides = config.duo.card_level_overrides.clone();
        config.duo_active = true;
        config.width = config.duo.width;
        config.height = config.duo.height;
        let scaled_health = config.player_max_health * config.duo.health_multiplier;
        // Compensate for multiplication representation error at half-integers.
        config.player_max_health =
            (scaled_health + f64::EPSILON * scaled_health.abs().max(1.) * 2.).round();
        if !config.player_max_health.is_finite() || config.player_max_health <= 0. {
            return Err("invalid_duo_health");
        }
        config.late_1v1_seconds = config.late_2v2_seconds;
        config.sudden_death_start = config.duo.sudden_death_start;
        config.sudden_death_first = config.duo.sudden_death_start;
        Ok(Self::new_inner(
            config,
            Some(Vec::from(loadouts)),
            BattleMode::Duo,
        ))
    }
    fn new_inner(
        config: BattleConfig,
        loadouts: Option<Vec<PlayerLoadout>>,
        mode: BattleMode,
    ) -> Self {
        let mut battle = Self {
            mode,
            active: BTreeMap::new(),
            pending: BTreeMap::new(),
            next_id: 1,
            tick: 0,
            config,
            elapsed: 0.0,
            dt: 0.0,
            result: None,
            events: Vec::new(),
            effects_started: BTreeSet::new(),
            visual_effects: Vec::new(),
            visual_retention: 20.0,
            next_visual_id: 1,
            sudden_death_count: 0,
            sudden_death_pre_health: None,
            equal_lethal_home: None,
            collision_pending: BTreeMap::new(),
            collision_bodies: Vec::new(),
            credited_owners: BTreeMap::new(),
            effect_source_damage: BTreeMap::new(),
        };
        let positions = if mode == BattleMode::Duo {
            battle.config.duo.spawn.to_vec()
        } else {
            vec![
                Point {
                    x: battle.config.width * 0.25,
                    y: battle.config.height / 2.,
                },
                Point {
                    x: battle.config.width * 0.75,
                    y: battle.config.height / 2.,
                },
            ]
        };
        for (index, position) in positions.into_iter().enumerate() {
            let mut init_config = battle.config.clone();
            if let Some(loadout) = loadouts.as_ref().map(|l| &l[index]) {
                init_config.test_deck = loadout.cards.iter().map(|c| c.kind.clone()).collect();
                init_config.test_companions =
                    loadout.companions.iter().map(|c| c.kind.clone()).collect();
                init_config.test_card_levels = loadout
                    .cards
                    .iter()
                    .chain(&loadout.companions)
                    .map(|c| (c.kind.clone(), c.level))
                    .collect();
            }
            let mut data = PlayerData::new(&init_config, index + 1);
            if let Some(loadout) = loadouts.as_ref().map(|l| &l[index]) {
                data.echo = loadout.echo.clone();
                if data.echo.as_deref() == Some("three_colored") {
                    data.red_synergy = loadout.companions.len() == 3
                        && loadout.companions.iter().all(|c| {
                            player::definition(&c.kind, &battle.config)
                                .is_some_and(|d| d.potential.as_deref() == Some("output"))
                        });
                }
                if data.echo.as_deref() == Some("big_animal_strengthener") {
                    data.select_big_animal_strengthener_card(&battle.config);
                }
                if data.echo.as_deref() == Some("five_cost_animal_strengthener") {
                    data.five_cost_animal_strengthener_charge_spell(0., &battle.config.five_cost_animal_strengthener);
                }
                if data.echo.as_deref() == Some("teleporter") {
                    data.add_moves(
                        if battle.config.is_duo() {
                            battle.config.teleporter.duo_extra_moves
                        } else {
                            battle.config.teleporter.solo_extra_moves
                        },
                        &battle.config,
                    );
                }
                for (companion, selection) in data.companions.iter_mut().zip(&loadout.companions) {
                    companion.level_override = Some(selection.level);
                }
            }
            data.original_companions = data.companions.clone();
            battle.insert_initial(Box::new(PlayerState {
                player_id: index + 1,
                unit: Unit {
                    base: BaseAttributes {
                        max_health: battle.config.player_max_health,
                        move_speed: battle.config.player_speed,
                        attack_speed: battle.config.player_attack_speed,
                        attack_damage: battle.config.player_attack_damage,
                        attack_range: battle.config.player_attack_range,
                    },
                    dynamic: UnitDynamic {
                        position,
                        facing: if index % 2 == 0 {
                            0.0
                        } else {
                            std::f64::consts::PI
                        },
                        health: battle.config.player_max_health,
                    },
                    modifiers: Modifiers::default(),
                    team: if index % 2 == 0 { Team::A } else { Team::B },
                    kind: UnitKind::Player,
                    height: Height::Ground,
                    hit_radius: battle.config.player_hit_radius,
                },
                target: position,
                data,
                attack: crate::attack::PlayerAttack::default(),
                attack_config: battle.config.clone(),
                rescue_target: None,
                knockdowns: 0,
                rescue_progress: 0.,
                protection_remaining: 0.,
                dead: false,
            }));
        }
        let bond_strengthener_owners: Vec<_> = battle
            .active
            .iter()
            .filter_map(|(&id, state)| {
                state
                    .as_any()
                    .downcast_ref::<PlayerState>()
                    .filter(|p| p.data.echo.as_deref() == Some("bond_strengthener"))
                    .map(|_| id)
            })
            .collect();
        for id in bond_strengthener_owners {
            battle.insert_initial(Box::new(crate::cards::bond_strengthener::BondStrengthener::new(id)));
        }
        let dark_caster_commander_owners: Vec<_> = battle
            .active
            .iter()
            .filter_map(|(&id, state)| {
                let p = state.as_any().downcast_ref::<PlayerState>()?;
                if p.data.echo.as_deref() != Some("dark_caster_commander") {
                    return None;
                }
                let levels: Vec<u32> = p
                    .data
                    .deck
                    .iter()
                    .map(|c| c.level)
                    .chain(p.data.companions.iter().map(|c| c.level(&battle.config)))
                    .collect();
                let sum: u64 = levels.iter().map(|&v| u64::from(v)).sum();
                let avg = if levels.is_empty() {
                    1
                } else {
                    ((sum + levels.len() as u64 / 2) / levels.len() as u64) as u32
                };
                Some((id, p.player_id, p.unit.team, avg))
            })
            .collect();
        for (id, owner, team, level) in dark_caster_commander_owners {
            let seed = battle.config.battle_seed.unwrap_or_else(rand::random);
            battle.insert_initial(Box::new(crate::cards::dark_caster_commander::DarkCasterCommander::new(
                id, owner, team, level, seed,
            )));
        }
        let card_order_strengthener_owners: Vec<_> = battle
            .active
            .iter()
            .filter_map(|(&id, state)| {
                let p = state.as_any().downcast_ref::<PlayerState>()?;
                (p.data.echo.as_deref() == Some("card_order_strengthener"))
                    .then_some((id, p.player_id))
            })
            .collect();
        for (id, owner) in card_order_strengthener_owners {
            let seed = battle.config.battle_seed.unwrap_or_else(rand::random);
            battle.insert_initial(Box::new(
                crate::cards::card_order_strengthener::CardOrderStrengthener::new(owner, id, seed),
            ));
        }
        battle
    }
    pub fn set_visual_retention(&mut self, seconds: f64) {
        if seconds.is_finite() && seconds > 0.0 {
            self.visual_retention = seconds.max(20.0);
        }
    }
    fn record_number(&mut self, kind: &'static str, origin: Point, amount: f64) {
        if !amount.is_finite() || amount <= 0.0 {
            return;
        }
        let id = self.next_visual_id;
        self.next_visual_id = self
            .next_visual_id
            .checked_add(1)
            .expect("visual id exhausted");
        self.visual_effects.push((
            self.elapsed,
            VisualEffect {
                id,
                kind,
                origin,
                amount,
                direction: Point { x: 0.0, y: 0.0 },
                width: 0.0,
                tick: self.tick,
            },
        ));
        if self.visual_effects.len() > 4096 {
            self.visual_effects
                .drain(..self.visual_effects.len() - 4096);
        }
    }
    fn allocate(&mut self) -> StateId {
        let id = StateId(self.next_id);
        self.next_id = self.next_id.checked_add(1).expect("StateId exhausted");
        id
    }
    fn validate(state: &dyn State) {
        assert!(
            state.unit().is_none() || state.grade() == UNIT_GRADE,
            "unit states must be in the lowest grade"
        );
    }
    /// Non-projectile delayed effects retain a fallback source multiplier.
    /// Projectiles instead freeze their damage at enqueue; initial insertion
    /// deliberately retains its existing semantics.
    fn delayed_damage_source_snapshot(&self, state: &dyn State) -> Option<(StateId, f64)> {
        state.damage_source().and_then(|source| {
            (state.unit().is_none() && !state.as_any().is::<crate::projectile::Projectile>())
                .then(|| {
                    self.active
                        .get(&source)?
                        .unit()
                        .map(|u| (source, u.effective().damage_dealt_multiplier))
                })
                .flatten()
        })
    }
    pub fn insert_initial(&mut self, state: Box<dyn State>) -> StateId {
        Self::validate(state.as_ref());
        let fallback = self.delayed_damage_source_snapshot(state.as_ref());
        let id = self.allocate();
        if let Some(fallback) = fallback {
            self.effect_source_damage.insert(id, fallback);
        }
        self.active.insert(id, state);
        id
    }
    pub fn enqueue(&mut self, mut state: Box<dyn State>) -> StateId {
        Self::validate(state.as_ref());
        let projectile_source = state
            .as_any()
            .downcast_ref::<crate::projectile::Projectile>()
            .and_then(|projectile| projectile.source);
        let credited_owner = state
            .effect_context()
            .map(|context| context.owner)
            .or_else(|| {
                projectile_source.and_then(|source| {
                    self.active
                        .get(&source)
                        .and_then(|state| {
                            state
                                .player_identity()
                                .or_else(|| state.effect_context().map(|context| context.owner))
                        })
                        .or_else(|| self.credited_owners.get(&source).copied())
                })
            });
        // Projectile damage is fixed at launch, so it remains independent of
        // the attacker's later death or loss of an outgoing modifier.
        if let Some(projectile) = state
            .as_any_mut()
            .downcast_mut::<crate::projectile::Projectile>()
        {
            let factor = projectile
                .source
                .and_then(|id| self.active.get(&id))
                .and_then(|source| source.unit())
                .map_or(1., |u| u.effective().damage_dealt_multiplier);
            if factor != 1. {
                projectile.damage = ((projectile.damage + projectile.attack_bonus) * factor)
                    .min(f64::MAX)
                    .round();
                projectile.attack_bonus = 0.;
            }
        }
        let fallback = self.delayed_damage_source_snapshot(state.as_ref());
        let id = self.allocate();
        if let Some(fallback) = fallback {
            self.effect_source_damage.insert(id, fallback);
        }
        if let Some(owner) = credited_owner {
            self.credited_owners.insert(id, owner);
        }
        self.pending.insert(id, state);
        id
    }
    fn summon_reservation_for(
        &self,
        def: &player::CardDefinition,
        team: Team,
        owner: usize,
        state: &dyn State,
    ) -> usize {
        let group = def.summon_count_group.as_deref().unwrap_or(&def.effect_id);
        if state.is_dead()
            || !state.effect_context().is_some_and(|ctx| {
                let state_group = self
                    .config
                    .card_definitions
                    .get(&ctx.kind)
                    .and_then(|d| d.summon_count_group.as_deref())
                    .unwrap_or(&ctx.effect_id);
                state_group == group
                    && ctx.team == team
                    && (def.parameters.get("summon_limit_owner") != Some(&1.) || ctx.owner == owner)
            })
        {
            return 0;
        }
        if state.unit().is_some_and(|unit| unit.dynamic.health > 0.) {
            1
        } else {
            state.summon_reservation()
        }
    }
    /// Attach the snapshotted FiveCostAnimalStrengthener batch only to Units created by this accepted
    /// summon, in the producer's stable spawn order. Derived children do not
    /// consume or inherit the original batch.
    fn enqueue_five_cost_animal_strengthener_summons(
        &mut self,
        states: Vec<Box<dyn State>>,
        context: Option<crate::cards::CastContext>,
    ) {
        let pieces: Vec<_> = context
            .as_ref()
            .map(|ctx| (0..3).filter_map(|i| ctx.runtime.five_cost_animal_strengthener_pieces[i]).collect())
            .unwrap_or_default();
        let unit_indices: Vec<_> = states
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.unit().map(|_| i))
            .collect();
        let distributed = player::five_cost_animal_strengthener_distribute(&pieces, unit_indices.len());
        let mut assignments = BTreeMap::new();
        for (index, group) in unit_indices.into_iter().zip(distributed) {
            assignments.insert(index, group);
        }
        for (index, state) in states.into_iter().enumerate() {
            let position = state.unit().map(|unit| unit.dynamic.position);
            let id = self.enqueue(state);
            let Some(ctx) = context.as_ref() else {
                continue;
            };
            let Some(group) = assignments.remove(&index) else {
                continue;
            };
            if ctx.runtime.big_animal_strengthener_original {
                self.enqueue(Box::new(
                    crate::cards::big_animal_strengthener::BigAnimalStrengthenerBuff::new(id),
                ));
            }
            if group.is_empty() {
                continue;
            }
            let values = self
                .config
                .five_cost_animal_strengthener
                .values_at(ctx.level)
                .expect("accepted FiveCostAnimalStrengthener summon has validated level values");
            let mut knights = 0;
            for piece in group {
                match piece {
                    player::FiveCostAnimalStrengthenerPiece::Castle => {
                        self.enqueue(Box::new(
                            crate::cards::five_cost_animal_strengthener::Castle {
                                target: id,
                                amount: values.castle,
                                remaining: self.config.five_cost_animal_strengthener.castle_seconds,
                                started: false,
                            },
                        ));
                    }
                    player::FiveCostAnimalStrengthenerPiece::Bishop => {
                        self.enqueue(Box::new(
                            crate::cards::five_cost_animal_strengthener::BishopGrant {
                                target: id,
                                damage: values.bishop,
                                speed: self
                                    .config
                                    .five_cost_animal_strengthener
                                    .bishop_speed_multiplier,
                            },
                        ));
                    }
                    player::FiveCostAnimalStrengthenerPiece::Knight => knights += 1,
                }
            }
            if knights > 0 {
                let seed =
                    self.config.battle_seed.unwrap_or(0) ^ id.0 ^ ctx.instance_id.unwrap_or(0);
                self.enqueue(Box::new(
                    crate::cards::five_cost_animal_strengthener::Knights::new(
                        id,
                        ctx.owner,
                        ctx.team,
                        values.knight,
                        knights,
                        seed,
                        position.expect("summon has position"),
                    ),
                ));
            }
        }
    }
    /// Local aggregate diagnostics only; never sent in public/private snapshots.
    pub fn take_cast_rejections(&mut self) -> Vec<(usize, [u64; 7])> {
        self.active
            .values_mut()
            .filter_map(|s| s.as_any_mut().downcast_mut::<PlayerState>())
            .filter_map(|p| {
                let counts = std::mem::take(&mut p.data.cast_rejection_counts);
                counts
                    .iter()
                    .any(|&v| v > 0)
                    .then_some((p.player_id, counts))
            })
            .collect()
    }
}

#[cfg(test)]
fn test_config() -> BattleConfig {
    let mut config = BattleConfig {
        player_max_health: 100.0,
        player_attack_damage: 10.0,
        test_deck: [
            "test_stop",
            "test_keep",
            "test_instant",
            "test_stop",
            "test_keep",
            "test_instant",
            "test_stop",
            "test_keep",
        ]
        .into_iter()
        .map(String::from)
        .collect(),
        test_card_levels: BTreeMap::new(),
        test_companions: vec!["test_fixture_companion".into(); 3],
        ..BattleConfig::default()
    };
    for kind in ["spell_copier", "resource_painter"] {
        config
            .card_definitions
            .get_mut(kind)
            .unwrap()
            .max_cast_distance = None;
    }
    config
        .card_definitions
        .get_mut("spell_copier")
        .unwrap()
        .parameters
        .insert("spawn_windup".into(), 0.0);
    config
}

#[cfg(test)]
#[path = "battle/tests/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "battle/tests/projectile_tests.rs"]
mod projectile_tests;

#[cfg(test)]
#[path = "battle/tests/attack_tests.rs"]
mod attack_tests;

#[cfg(test)]
#[path = "battle/tests/late_battle_tests.rs"]
mod late_battle_tests;

#[cfg(test)]
#[path = "battle/tests/card_event_tests.rs"]
mod card_event_tests;

#[cfg(test)]
#[path = "battle/tests/big_animal_strengthener_tests.rs"]
mod big_animal_strengthener_tests;

#[cfg(test)]
#[path = "battle/tests/three_colored_tests.rs"]
mod three_colored_tests;

#[cfg(test)]
#[path = "battle/tests/charged_truck_tests.rs"]
mod charged_truck_tests;

#[cfg(test)]
#[path = "battle/tests/blowing_wind_tests.rs"]
mod blowing_wind_tests;

#[cfg(test)]
#[path = "battle/tests/multi_ice_tests.rs"]
mod multi_ice_tests;

#[cfg(test)]
#[path = "battle/tests/bouncing_marble_tests.rs"]
mod bouncing_marble_tests;

#[cfg(test)]
#[path = "battle/tests/cost_reducing_snail_tests.rs"]
mod cost_reducing_snail_tests;

#[cfg(test)]
#[path = "battle/tests/cost_reducing_dog_tests.rs"]
mod cost_reducing_dog_tests;

#[cfg(test)]
#[path = "battle/tests/attack_adding_cone_tests.rs"]
mod attack_adding_cone_tests;

#[cfg(test)]
#[path = "battle/tests/water_gun_tests.rs"]
mod water_gun_tests;

#[cfg(test)]
#[path = "battle/tests/exploding_rhino_tests.rs"]
mod exploding_rhino_tests;

#[cfg(test)]
#[path = "battle/tests/controlling_box_tests.rs"]
mod controlling_box_tests;

#[cfg(test)]
#[path = "battle/tests/animal_eater_tests.rs"]
mod animal_eater_tests;

#[cfg(test)]
#[path = "battle/tests/three_fighters_tests.rs"]
mod three_fighters_tests;

#[cfg(test)]
#[path = "battle/tests/damage_increaser_tests.rs"]
mod damage_increaser_tests;

#[cfg(test)]
#[path = "battle/tests/bond_strengthener_tests.rs"]
mod bond_strengthener_tests;

#[cfg(test)]
#[path = "battle/tests/dark_caster_commander_tests.rs"]
mod dark_caster_commander_tests;

#[cfg(test)]
#[path = "battle/tests/card_order_strengthener_tests.rs"]
mod card_order_strengthener_tests;

#[cfg(test)]
#[path = "battle/tests/hatching_dragon_egg_tests.rs"]
mod hatching_dragon_egg_tests;

#[cfg(test)]
#[path = "battle/tests/merging_fire_tests.rs"]
mod merging_fire_tests;

#[cfg(test)]
#[path = "battle/tests/charging_pig_tests.rs"]
mod charging_pig_tests;

#[cfg(test)]
#[path = "battle/tests/spark_shooting_dragon_tests.rs"]
mod spark_shooting_dragon_tests;

#[cfg(test)]
#[path = "battle/tests/invincible_mover_tests.rs"]
mod invincible_mover_tests;
