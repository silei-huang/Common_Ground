//! Card effect dispatch. Effects create States; Battle alone schedules and commits them.
pub(crate) mod afterimage;
mod animal_eater;
mod attack_adding_cone;
mod big_shield;
mod biting_cat;
mod blowing_wind;
mod bouncing_marble;
pub(crate) mod card_order_strengthener;
mod cast_reverser;
mod chain;
mod charging_pig;
mod circling_birds;
pub(crate) mod control_immune_carrot;
mod controlling_box;
pub(crate) mod crystal_ball;
pub(crate) mod dark_caster_commander;
mod disarming;
mod flying_broomstick;
mod forced_puller;
pub mod formulas;
mod group_teleport;
mod healing_drip;
mod killing_melon;
mod linked_damage;
mod local_control;
mod merging_fire;
pub(crate) mod protective_bird;
mod randomized_book;
mod spark_shooting_dragon;
mod spell_copier;
mod splitting_cat;
mod teleporting_companion;
mod twin_fighters;
pub(crate) use spell_copier::can_copy as spell_copier_can_copy;
mod accelerating_bottle;
pub(crate) mod big_animal_strengthener;
mod damage_increaser;
pub(crate) mod freezing_zone;
mod hatching_dragon_egg;
mod invincible_mover;
mod mind_read;
mod monster_book;
mod multi_ice;
mod random_lightning;
mod resource_painter;
mod three_fighters;
#[cfg(test)]
pub(crate) use multi_ice::test_marker as test_multi_ice_marker;
mod ball_striker;
mod biting_flies;
pub(crate) mod bond_strengthener;
pub(crate) mod bouncing_control;
mod charged_truck;
mod cost_reducing_snail;
mod exploding_rhino;
mod exploding_sand;
pub(crate) mod five_cost_animal_strengthener;
mod growing_snowball;
pub(crate) mod healer;
mod moving_cloud;
pub(crate) mod normal_attack_striker;
mod player_clone;
mod self_protecting_statue;
mod six_spiders;
mod slingshot;
pub(crate) mod slowing_poison;
mod small_shield;
mod speed_increasing_spell;
mod spider_maker;
mod status;
mod strengthen_liquid;
mod thrown_area;
mod troll;
mod virtual_effect;
mod water_gun;
use crate::battle::{State, StateId, Team};
use crate::geometry::Point;

#[derive(Clone, Debug, PartialEq)]
pub enum Invocation {
    PlayerCard,
    PlayerCompanion,
    Effect,
}
/// How an effect's damage interacts with unit shields and barrier targets.
/// Their respective overflow/absorption rules remain in the settlement layer.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) enum ShieldDamagePolicy {
    #[default]
    Normal,
    Amplified(f64),
}
/// Execution-only metadata, separate from card parameter lookup. Numeric snapshots
/// retain their original representation and validation/rounding at consumption.
#[derive(Clone, Debug, Default)]
pub struct CastRuntime {
    pub(crate) cheap_spell_caster_echo: bool,
    pub(crate) red_damage: bool,
    pub(crate) red_effect_child: bool,
    pub(crate) big_animal_strengthener_original: bool,
    pub(crate) teleporter: bool,
    pub(crate) multi_ice_accept_tick: Option<u64>,
    pub(crate) player_mana_before: Option<f64>,
    pub(crate) player_moves_before: Option<u32>,
    pub(crate) five_cost_animal_strengthener_pieces: [Option<crate::player::FiveCostAnimalStrengthenerPiece>; 3],
    /// Per-invocation overrides; absent values retain legacy parameter defaults.
    pub(crate) source_control_bound: Option<bool>,
    pub(crate) source_position_bound: Option<bool>,
    pub(crate) shield_damage: ShieldDamagePolicy,
    pub(crate) damage_scale: Option<f64>,
    /// Override for a damage operation redirected onto an independent barrier.
    pub(crate) redirected_barrier_damage: Option<f64>,
}
impl CastRuntime {
    fn absorb(&mut self, values: &mut std::collections::BTreeMap<String, f64>) {
        if let Some(v) = values.remove("__cheap_spell_caster_echo") {
            self.cheap_spell_caster_echo = v == 1.;
        }
        if let Some(v) = values.remove("__red_damage") {
            self.red_damage = v == 1.;
        }
        if let Some(v) = values.remove("__red_effect_child") {
            self.red_effect_child = v == 1.;
        }
        if let Some(v) = values.remove("__big_animal_strengthener_original") {
            self.big_animal_strengthener_original = v == 1.;
        }
        if let Some(v) = values.remove("__teleporter_echo") {
            self.teleporter = v == 1.;
        }
        if let Some(v) = values.remove("__multi_ice_accept_tick") {
            self.multi_ice_accept_tick = Some(v as u64);
        }
        if let Some(v) = values.remove("__player_mana_before") {
            self.player_mana_before = Some(v);
        }
        if let Some(v) = values.remove("__player_moves_before") {
            self.player_moves_before =
                (v.is_finite() && v >= 0. && v.fract() == 0. && v <= u32::MAX as f64)
                    .then_some(v as u32);
        }
        for (i, piece) in self.five_cost_animal_strengthener_pieces.iter_mut().enumerate() {
            if let Some(v) = values.remove(&format!("__five_cost_animal_strengthener_piece{i}")) {
                *piece = crate::player::FiveCostAnimalStrengthenerPiece::from_wire_id(v);
            }
        }
    }
}
#[derive(Clone, Debug)]
pub struct CastContext {
    /// Effective card definition; may differ from the card actually played.
    pub kind: String,
    /// Definition of the player's physical card instance, such as flashback.
    pub played_kind: String,
    pub instance_id: Option<u64>,
    pub target_unit: Option<StateId>,
    pub effect_id: String,
    pub values: std::collections::BTreeMap<String, f64>,
    pub runtime: CastRuntime,
    pub level: u32,
    pub source: StateId,
    pub owner: usize,
    pub team: Team,
    pub target: Point,
    pub origin: Option<Point>,
    pub facing: f64,
    pub invocation: Invocation,
    pub cost: f64,
}
impl CastContext {
    pub(crate) fn separate_runtime(mut self) -> Self {
        self.runtime.absorb(&mut self.values);
        self
    }
    pub(crate) fn extend_values(&mut self, values: std::collections::BTreeMap<String, f64>) {
        self.values.extend(values);
        self.runtime.absorb(&mut self.values);
    }
    pub(crate) fn replace_values(&mut self, values: std::collections::BTreeMap<String, f64>) {
        self.runtime = CastRuntime::default();
        self.values = values;
        self.runtime.absorb(&mut self.values);
    }

    pub(crate) fn cheap_spell_caster_boosted(&self) -> bool {
        self.invocation == Invocation::PlayerCard && self.runtime.cheap_spell_caster_echo
    }
    pub(crate) fn red_upgraded(&self) -> bool {
        self.runtime.red_damage
    }
    pub(crate) fn red_damage_eligible(&self) -> bool {
        (self.invocation == Invocation::PlayerCard
            || (self.invocation == Invocation::Effect && self.runtime.red_effect_child))
            && self.red_upgraded()
    }
    pub(crate) fn inherit_red_damage(&mut self) {
        if self.red_upgraded() {
            self.runtime.red_effect_child = true;
        }
    }
    pub(crate) fn shield_damage_factor(&self) -> f64 {
        match self.runtime.shield_damage {
            ShieldDamagePolicy::Normal => 1.,
            ShieldDamagePolicy::Amplified(factor) => factor,
        }
    }
    pub(crate) fn damage_scale(&self) -> Option<f64> {
        self.runtime
            .damage_scale
            .or_else(|| self.values.get("effect_damage_scale").copied())
    }
}
/// Scale a fully calculated positive damage amount when a copied effect
/// explicitly carries a per-invocation multiplier. Other damage pipelines
/// retain their existing behavior; effects opt in only after their internal
/// calculation and rounding order have been verified.
pub(crate) fn invocation_damage(context: &CastContext, amount: f64) -> f64 {
    context
        .damage_scale()
        .map_or(amount, |scale| (amount * scale).round())
}
/// Whether an effect's ongoing actions are bound to control and new casts on
/// its originating entity. Independent effect sources can opt out while
/// retaining the same ownership and target rules.
pub(crate) fn source_control_bound(context: &CastContext) -> bool {
    context.runtime.source_control_bound.unwrap_or_else(|| {
        context
            .values
            .get("effect_source_control_bound")
            .copied()
            .unwrap_or(1.)
            != 0.
    })
}
/// Resolve whether an effect follows its live source or retains the origin
/// captured when an independent effect was created.
pub(crate) fn source_position(context: &CastContext, current: Point) -> Point {
    if !context.runtime.source_position_bound.unwrap_or_else(|| {
        context
            .values
            .get("effect_source_position_bound")
            .copied()
            .unwrap_or(1.)
            != 0.
    }) {
        context.origin.unwrap_or(current)
    } else {
        current
    }
}
/// Committed events are immutable to all listeners in a grade.
#[derive(Clone, Debug)]
pub enum CardEvent {
    PlayerCardAccepted(CastContext, f64),
    PlayerCompanionAccepted(CastContext),
    EffectExecuted(CastContext),
    /// A projectile reached its first contact; the originating channel settles
    /// per-target hit counts at the ordinary damage Grade boundary.
    WaterImpact {
        cast: StateId,
        shot: u32,
        fraction: f64,
        targets: Vec<StateId>,
    },
    BattleOperation {
        context: CastContext,
        target: StateId,
        operation: &'static str,
    },
    DamageResolved {
        emitter: StateId,
        source: Option<StateId>,
        target: StateId,
        before: f64,
        after: f64,
        credit_eligible: bool,
    },
    /// A unit's own shield absorbed damage after interception and defenses.
    ShieldAbsorbed {
        emitter: StateId,
        target: StateId,
    },
    /// Actual HP loss with ownership and target classification captured at commit.
    OwnedDamage {
        owner: usize,
        target: StateId,
        target_team: Team,
        target_kind: crate::battle::UnitKind,
        health_loss: f64,
        source_effect: Option<String>,
    },
    AuxiliaryTargetDefeated {
        emitter: StateId,
        source: Option<StateId>,
        target: StateId,
        position: Point,
    },
    /// Published by the ordinary lowest-grade death lifecycle after same-tick
    /// damage, healing and position operations have committed.
    UnitDefeated {
        target: StateId,
        position: Point,
    },
    /// A specifically owned forced movement reached its scheduled endpoint.
    ForcedMovementCompleted {
        parent: StateId,
        target: StateId,
    },
    OwnedSummonDied {
        parent: StateId,
        unit: StateId,
    },
    PlayerMoveAccepted {
        owner: usize,
        delta: Point,
    },
    PlayerMoveIntent {
        owner: usize,
        delta: Point,
        source: crate::battle::MoveSource,
        teleport: bool,
    },
    PlayerTeleportCommitted {
        owner: usize,
        delta: Point,
    },
    SlingTargetAcquired {
        parent: StateId,
        target: StateId,
        bishop_bonus: Option<f64>,
    },
}
/// Unit-producing effects register the footprint used by the placement preview.
pub(crate) fn companion_spawn_radius(
    definition: &crate::player::CardDefinition,
    parameters: crate::collision::Parameters,
) -> Option<f64> {
    REGISTRY
        .iter()
        .find(|entry| entry.id == definition.effect_id)
        .and_then(|entry| {
            entry
                .spawn_radius
                .and_then(|radius| radius(parameters, definition))
        })
}
fn spell_copier_radius(
    p: crate::collision::Parameters,
    _: &crate::player::CardDefinition,
) -> Option<f64> {
    Some(p.spell_copier_radius)
}
fn resource_painter_radius(
    p: crate::collision::Parameters,
    _: &crate::player::CardDefinition,
) -> Option<f64> {
    Some(p.resource_painter_radius)
}
fn small_companion_radius(
    _: crate::collision::Parameters,
    definition: &crate::player::CardDefinition,
) -> Option<f64> {
    definition.parameters.get("radius").copied()
}

type Values = std::collections::BTreeMap<String, f64>;
type Validator = fn(&Values) -> bool;
type Constructor = fn(CastContext) -> Option<Box<dyn State>>;
struct Registration {
    id: &'static str,
    shadow_attributes: Option<&'static [&'static str]>,
    spawn_radius:
        Option<fn(crate::collision::Parameters, &crate::player::CardDefinition) -> Option<f64>>,
    common: Validator,
    complete: Validator,
    construct: Constructor,
}
fn any(_: &Values) -> bool {
    true
}
fn positive_hp(v: &Values) -> bool {
    v.get("max_hp").is_some_and(|x| x.is_finite() && *x > 0.)
}
fn positive_damage(v: &Values) -> bool {
    v.get("damage").is_some_and(|x| x.is_finite() && *x > 0.)
}
fn lightning_values(v: &Values) -> bool {
    (0..=5).all(|i| {
        v.get(&format!("damage{i}"))
            .is_some_and(|x| x.is_finite() && *x >= 0.)
    })
}
fn virtual_ctor(c: CastContext) -> Option<Box<dyn State>> {
    Some(virtual_effect::execute(c))
}
fn forced_puller_ctor(c: CastContext) -> Option<Box<dyn State>> {
    forced_puller::ForcedPuller::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn killing_melon_ctor(c: CastContext) -> Option<Box<dyn State>> {
    killing_melon::KillingMelon::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn troll_ctor(c: CastContext) -> Option<Box<dyn State>> {
    troll::Troll::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn spider_swarm_ctor(c: CastContext) -> Option<Box<dyn State>> {
    six_spiders::SpiderSwarm::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn feline_ctor(c: CastContext) -> Option<Box<dyn State>> {
    splitting_cat::Feline::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn frey_ctor(c: CastContext) -> Option<Box<dyn State>> {
    twin_fighters::Pair::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn crystal_ctor(c: CastContext) -> Option<Box<dyn State>> {
    crystal_ball::Crystal::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn player_clone_ctor(c: CastContext) -> Option<Box<dyn State>> {
    player_clone::Turner::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn stone_ctor(c: CastContext) -> Option<Box<dyn State>> {
    self_protecting_statue::Stone::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn pixies_ctor(c: CastContext) -> Option<Box<dyn State>> {
    biting_flies::Pixies::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn freeze_ctor(c: CastContext) -> Option<Box<dyn State>> {
    freezing_zone::Freeze::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn spider_nest_ctor(c: CastContext) -> Option<Box<dyn State>> {
    spider_maker::Nest::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn snail_ctor(c: CastContext) -> Option<Box<dyn State>> {
    cost_reducing_snail::Snail::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn rhino_ctor(c: CastContext) -> Option<Box<dyn State>> {
    exploding_rhino::Rhino::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn hatching_dragon_egg_ctor(c: CastContext) -> Option<Box<dyn State>> {
    hatching_dragon_egg::Egg::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn ancient_fire_ctor(c: CastContext) -> Option<Box<dyn State>> {
    merging_fire::Fire::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn boar_ctor(c: CastContext) -> Option<Box<dyn State>> {
    charging_pig::Charge::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn chinese_dragon_ctor(c: CastContext) -> Option<Box<dyn State>> {
    spark_shooting_dragon::Dragon::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn invincible_mover_ctor(c: CastContext) -> Option<Box<dyn State>> {
    invincible_mover::InvincibleMover::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn slingshot_ctor(c: CastContext) -> Option<Box<dyn State>> {
    slingshot::Slingshot::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn monster_book_ctor(c: CastContext) -> Option<Box<dyn State>> {
    monster_book::MonsterBook::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn robin_ctor(c: CastContext) -> Option<Box<dyn State>> {
    ball_striker::Robin::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn animal_eater_ctor(c: CastContext) -> Option<Box<dyn State>> {
    animal_eater::AnimalEater::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn three_fighters_ctor(c: CastContext) -> Option<Box<dyn State>> {
    three_fighters::Trio::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn damage_increaser_ctor(c: CastContext) -> Option<Box<dyn State>> {
    damage_increaser::DamageIncreaser::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn memory_bottle_ctor(c: CastContext) -> Option<Box<dyn State>> {
    accelerating_bottle::MemoryBottle::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn inflate_ctor(c: CastContext) -> Option<Box<dyn State>> {
    local_control::Inflate::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn swell_ctor(c: CastContext) -> Option<Box<dyn State>> {
    strengthen_liquid::Swell::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn weather_ctor(c: CastContext) -> Option<Box<dyn State>> {
    moving_cloud::Weather::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn multi_ice_ctor(c: CastContext) -> Option<Box<dyn State>> {
    multi_ice::MultiIce::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn gift_box_ctor(c: CastContext) -> Option<Box<dyn State>> {
    controlling_box::Throw::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn blowing_wind_ctor(c: CastContext) -> Option<Box<dyn State>> {
    blowing_wind::BlowingWind::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn storm_car_ctor(c: CastContext) -> Option<Box<dyn State>> {
    charged_truck::StormCar::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn snowball_ctor(c: CastContext) -> Option<Box<dyn State>> {
    growing_snowball::Snowball::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn gobstones_ctor(c: CastContext) -> Option<Box<dyn State>> {
    bouncing_marble::Gobstones::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn apparition_ctor(c: CastContext) -> Option<Box<dyn State>> {
    group_teleport::Apparition::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn poison_ctor(c: CastContext) -> Option<Box<dyn State>> {
    slowing_poison::Poison::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn teleporting_companion_ctor(c: CastContext) -> Option<Box<dyn State>> {
    teleporting_companion::TeleportingCompanion::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn formula_is_representable(c: &CastContext) -> Option<u64> {
    let p = &c.values;
    formulas::recursive_growth(
        p["base_level"] as u32,
        p["base_damage"] as u64,
        c.level,
        p["growth_numerator"] as u64,
        p["growth_denominator"] as u64,
    )
}
fn disarm_ctor(c: CastContext) -> Option<Box<dyn State>> {
    formula_is_representable(&c)?;
    Some(Box::new(disarming::Disarm::new(c)))
}
fn birds_ctor(c: CastContext) -> Option<Box<dyn State>> {
    formula_is_representable(&c)?;
    Some(Box::new(circling_birds::Birds(c)))
}
fn cat_ctor(c: CastContext) -> Option<Box<dyn State>> {
    biting_cat::Cat::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn broom_ctor(c: CastContext) -> Option<Box<dyn State>> {
    flying_broomstick::Broom::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn lightning_ctor(c: CastContext) -> Option<Box<dyn State>> {
    random_lightning::Lightning::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn confusion_ctor(c: CastContext) -> Option<Box<dyn State>> {
    cast_reverser::Confusion::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn linked_damage_ctor(c: CastContext) -> Option<Box<dyn State>> {
    linked_damage::LinkedDamage::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn resource_painter_ctor(c: CastContext) -> Option<Box<dyn State>> {
    resource_painter::ResourcePainter::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn spell_copier_ctor(c: CastContext) -> Option<Box<dyn State>> {
    spell_copier::SpellCopier::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn sand_ctor(c: CastContext) -> Option<Box<dyn State>> {
    exploding_sand::Sand::new(c).map(|x| Box::new(x) as Box<dyn State>)
}
fn renew_values(v: &Values) -> bool {
    v.get("heal").is_some_and(|x| x.is_finite() && *x >= 0.)
        && v.get("uses")
            .is_some_and(|x| x.is_finite() && *x >= 1. && x.fract() == 0.)
}
fn renew_ctor(c: CastContext) -> Option<Box<dyn State>> {
    Some(Box::new(speed_increasing_spell::Renew(c)))
}
fn thrown_ctor(c: CastContext) -> Option<Box<dyn State>> {
    thrown_area::ThrownArea::new(c).map(|s| Box::new(s) as Box<dyn State>)
}
fn heal_channel_ctor(c: CastContext) -> Option<Box<dyn State>> {
    healing_drip::HealChannel::new(c).map(|s| Box::new(s) as Box<dyn State>)
}
fn heat_ctor(c: CastContext) -> Option<Box<dyn State>> {
    attack_adding_cone::Heat::new(c).map(|s| Box::new(s) as Box<dyn State>)
}
fn water_ctor(c: CastContext) -> Option<Box<dyn State>> {
    water_gun::Water::new(c).map(|s| Box::new(s) as Box<dyn State>)
}
fn shield_ctor(c: CastContext) -> Option<Box<dyn State>> {
    small_shield::ShieldEffect::new(c).map(|s| Box::new(s) as Box<dyn State>)
}
fn book_ctor(c: CastContext) -> Option<Box<dyn State>> {
    randomized_book::Book::new(c).map(|s| Box::new(s) as Box<dyn State>)
}
fn mind_ctor(c: CastContext) -> Option<Box<dyn State>> {
    Some(Box::new(mind_read::MindRead(c)))
}
fn empty_ctor(c: CastContext) -> Option<Box<dyn State>> {
    Some(Box::new(mind_read::EmptyMind(c)))
}
fn chain_ctor(c: CastContext) -> Option<Box<dyn State>> {
    chain::Chain::new(c).map(|s| Box::new(s) as Box<dyn State>)
}
fn dome_ctor(c: CastContext) -> Option<Box<dyn State>> {
    big_shield::Dome::new(c).map(|s| Box::new(s) as Box<dyn State>)
}
const REGISTRY: &[Registration] = &[
    Registration {
        id: "protective_bird",
        shadow_attributes: Some(&[
            "damage1", "damage2", "damage3", "damage4", "damage5", "damage6",
        ]),
        spawn_radius: None,
        common: protective_bird::valid,
        complete: protective_bird::values,
        construct: |c| protective_bird::Flock::new(c).map(|s| Box::new(s) as Box<dyn State>),
    },
    Registration {
        id: "control_immune_carrot",
        shadow_attributes: Some(&["damage", "health_bonus"]),
        spawn_radius: None,
        common: control_immune_carrot::valid,
        complete: control_immune_carrot::values,
        construct: |c| {
            control_immune_carrot::ControlImmuneCarrot::new(c).map(|s| Box::new(s) as Box<dyn State>)
        },
    },
    Registration {
        id: "player_clone",
        shadow_attributes: Some(&["max_hp", "self_cost"]),
        spawn_radius: None,
        common: player_clone::valid,
        complete: player_clone::values,
        construct: player_clone_ctor,
    },
    Registration {
        id: "crystal_ball",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: crystal_ball::valid,
        complete: crystal_ball::valid,
        construct: crystal_ctor,
    },
    Registration {
        id: "twin_fighters",
        shadow_attributes: None,
        spawn_radius: None,
        common: twin_fighters::valid,
        complete: troll::values,
        construct: frey_ctor,
    },
    Registration {
        id: "splitting_cat",
        shadow_attributes: Some(&["max_hp", "middle_hp", "small_hp", "damage"]),
        spawn_radius: None,
        common: splitting_cat::valid,
        complete: splitting_cat::values,
        construct: feline_ctor,
    },
    Registration {
        id: "linked_damage",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: linked_damage::valid,
        complete: linked_damage::values,
        construct: linked_damage_ctor,
    },
    Registration {
        id: "cast_reverser",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: cast_reverser::valid,
        complete: cast_reverser::values,
        construct: confusion_ctor,
    },
    Registration {
        id: "slowing_poison",
        shadow_attributes: Some(&["spider_hp", "spider_damage"]),
        spawn_radius: None,
        common: slowing_poison::valid,
        complete: slowing_poison::values,
        construct: poison_ctor,
    },
    Registration {
        id: "teleporting_companion",
        shadow_attributes: None,
        spawn_radius: Some(small_companion_radius),
        common: teleporting_companion::valid,
        complete: teleporting_companion::values,
        construct: teleporting_companion_ctor,
    },
    Registration {
        id: "group_teleport",
        shadow_attributes: Some(&["heal"]),
        spawn_radius: None,
        common: group_teleport::valid,
        complete: group_teleport::values,
        construct: apparition_ctor,
    },
    Registration {
        id: "multi_ice",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: multi_ice::valid,
        complete: multi_ice::values,
        construct: multi_ice_ctor,
    },
    Registration {
        id: "controlling_box",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: controlling_box::valid,
        complete: controlling_box::values,
        construct: gift_box_ctor,
    },
    Registration {
        id: "animal_eater",
        shadow_attributes: None,
        spawn_radius: None,
        common: animal_eater::valid,
        complete: animal_eater::values,
        construct: animal_eater_ctor,
    },
    Registration {
        id: "three_fighters",
        shadow_attributes: None,
        spawn_radius: None,
        common: three_fighters::valid,
        complete: troll::values,
        construct: three_fighters_ctor,
    },
    Registration {
        id: "damage_increaser",
        shadow_attributes: None,
        spawn_radius: None,
        common: damage_increaser::valid,
        complete: damage_increaser::values,
        construct: damage_increaser_ctor,
    },
    Registration {
        id: "blowing_wind",
        shadow_attributes: Some(&["damage"]),
        spawn_radius: None,
        common: blowing_wind::valid,
        complete: blowing_wind::values,
        construct: blowing_wind_ctor,
    },
    Registration {
        id: "charged_truck",
        shadow_attributes: Some(&["initial_damage", "dot_damage"]),
        spawn_radius: None,
        common: charged_truck::valid,
        complete: charged_truck::values,
        construct: storm_car_ctor,
    },
    Registration {
        id: "bouncing_marble",
        shadow_attributes: Some(&["damage0", "damage1", "damage2", "damage3"]),
        spawn_radius: None,
        common: bouncing_marble::valid,
        complete: bouncing_marble::values,
        construct: gobstones_ctor,
    },
    Registration {
        id: "growing_snowball",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: growing_snowball::valid,
        complete: growing_snowball::values,
        construct: snowball_ctor,
    },
    Registration {
        id: "moving_cloud",
        shadow_attributes: Some(&["damage"]),
        spawn_radius: None,
        common: moving_cloud::valid,
        complete: moving_cloud::values,
        construct: weather_ctor,
    },
    Registration {
        id: "strengthen_liquid",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: strengthen_liquid::valid,
        complete: strengthen_liquid::valid,
        construct: swell_ctor,
    },
    Registration {
        id: "local_control",
        shadow_attributes: Some(&["damage"]),
        spawn_radius: None,
        common: local_control::valid,
        complete: local_control::values,
        construct: inflate_ctor,
    },
    Registration {
        id: "accelerating_bottle",
        shadow_attributes: Some(&["max_hp"]),
        spawn_radius: None,
        common: accelerating_bottle::valid,
        complete: accelerating_bottle::values,
        construct: memory_bottle_ctor,
    },
    Registration {
        id: "ball_striker",
        shadow_attributes: None,
        spawn_radius: None,
        common: ball_striker::valid,
        complete: troll::values,
        construct: robin_ctor,
    },
    Registration {
        id: "one_book",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: monster_book::valid,
        complete: troll::values,
        construct: monster_book_ctor,
    },
    Registration {
        id: "three_books",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: monster_book::valid,
        complete: troll::values,
        construct: monster_book_ctor,
    },
    Registration {
        id: "killing_melon",
        shadow_attributes: Some(&["damage0", "damage1", "damage2", "damage3"]),
        spawn_radius: None,
        common: killing_melon::valid,
        complete: killing_melon::values,
        construct: killing_melon_ctor,
    },
    Registration {
        id: "exploding_rhino",
        shadow_attributes: Some(&["max_hp", "damage", "magic_damage"]),
        spawn_radius: Some(small_companion_radius),
        common: exploding_rhino::valid,
        complete: exploding_rhino::values,
        construct: rhino_ctor,
    },
    Registration {
        id: "hatching_dragon_egg",
        shadow_attributes: Some(&["max_hp", "dragon_hp", "damage", "magic_damage"]),
        spawn_radius: Some(small_companion_radius),
        common: hatching_dragon_egg::valid,
        complete: hatching_dragon_egg::values,
        construct: hatching_dragon_egg_ctor,
    },
    Registration {
        id: "merging_fire",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: merging_fire::valid,
        complete: merging_fire::values,
        construct: ancient_fire_ctor,
    },
    Registration {
        id: "charging_pig",
        shadow_attributes: Some(&["damage"]),
        spawn_radius: None,
        common: charging_pig::valid,
        complete: charging_pig::values,
        construct: boar_ctor,
    },
    Registration {
        id: "spark_shooting_dragon",
        shadow_attributes: Some(&["max_hp", "spark_damage", "assault_damage"]),
        spawn_radius: Some(small_companion_radius),
        common: spark_shooting_dragon::valid,
        complete: spark_shooting_dragon::values,
        construct: chinese_dragon_ctor,
    },
    Registration {
        id: "invincible_mover",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: invincible_mover::valid,
        complete: invincible_mover::values,
        construct: invincible_mover_ctor,
    },
    Registration {
        id: "cost_reducing_snail",
        shadow_attributes: Some(&["max_hp", "damage"]),
        spawn_radius: Some(small_companion_radius),
        common: cost_reducing_snail::valid,
        complete: cost_reducing_snail::values,
        construct: snail_ctor,
    },
    Registration {
        id: "slingshot",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: slingshot::valid,
        complete: slingshot::values,
        construct: slingshot_ctor,
    },
    Registration {
        id: "spider_maker",
        shadow_attributes: Some(&[
            "max_hp",
            "hatch_cost",
            "spider_hp",
            "spider_damage",
            "poison_damage",
        ]),
        spawn_radius: None,
        common: spider_maker::valid,
        complete: spider_maker::values,
        construct: spider_nest_ctor,
    },
    Registration {
        id: "freezing_zone",
        shadow_attributes: Some(&["initial_damage", "burst_damage"]),
        spawn_radius: None,
        common: freezing_zone::valid,
        complete: freezing_zone::values,
        construct: freeze_ctor,
    },
    Registration {
        id: "biting_flies",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: biting_flies::valid,
        complete: troll::values,
        construct: pixies_ctor,
    },
    Registration {
        id: "six_spiders",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: six_spiders::valid,
        complete: troll::values,
        construct: spider_swarm_ctor,
    },
    Registration {
        id: "self_protecting_statue",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: self_protecting_statue::valid,
        complete: troll::values,
        construct: stone_ctor,
    },
    Registration {
        id: "cost_reducing_dog",
        shadow_attributes: Some(&["max_hp", "damage"]),
        spawn_radius: Some(small_companion_radius),
        common: troll::valid,
        complete: troll::values,
        construct: troll_ctor,
    },
    Registration {
        id: "troll",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: troll::valid,
        complete: troll::values,
        construct: troll_ctor,
    },
    Registration {
        id: "centaur_archer",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: troll::centaur_valid,
        complete: troll::values,
        construct: troll_ctor,
    },
    Registration {
        id: "fire_breathing_dragon",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: troll::dragon_valid,
        complete: troll::values,
        construct: troll_ctor,
    },
    Registration {
        id: "self_protecting_crab",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: troll::fire_crab_valid,
        complete: troll::values,
        construct: troll_ctor,
    },
    Registration {
        id: "firework_shooter",
        shadow_attributes: Some(&["damage", "max_hp"]),
        spawn_radius: None,
        common: troll::firework_box_valid,
        complete: troll::values,
        construct: troll_ctor,
    },
    Registration {
        id: "forced_puller",
        shadow_attributes: Some(&["damage"]),
        spawn_radius: None,
        common: forced_puller::valid,
        complete: forced_puller::values,
        construct: forced_puller_ctor,
    },
    Registration {
        id: "big_shield",
        shadow_attributes: Some(&["health"]),
        spawn_radius: None,
        common: big_shield::valid,
        complete: big_shield::values,
        construct: dome_ctor,
    },
    Registration {
        id: "bouncing_dart",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: chain::valid,
        complete: chain::values,
        construct: chain_ctor,
    },
    Registration {
        id: "bouncing_control",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: bouncing_control::valid,
        complete: bouncing_control::values,
        construct: chain_ctor,
    },
    Registration {
        id: "bouncing_aoe",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: chain::valid,
        complete: chain::values,
        construct: chain_ctor,
    },
    Registration {
        id: "card_stealer",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: mind_read::valid,
        complete: any,
        construct: mind_ctor,
    },
    Registration {
        id: "empty_mind",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: any,
        complete: any,
        construct: empty_ctor,
    },
    Registration {
        id: "randomized_book",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: randomized_book::valid,
        complete: any,
        construct: book_ctor,
    },
    Registration {
        id: "small_shield",
        shadow_attributes: Some(&["shield"]),
        spawn_radius: None,
        common: small_shield::valid,
        complete: small_shield::values,
        construct: shield_ctor,
    },
    Registration {
        id: "water_gun",
        shadow_attributes: Some(&["damage"]),
        spawn_radius: None,
        common: water_gun::valid,
        complete: water_gun::values,
        construct: water_ctor,
    },
    Registration {
        id: "attack_adding_cone",
        shadow_attributes: Some(&["damage", "attack_bonus"]),
        spawn_radius: None,
        common: attack_adding_cone::valid,
        complete: attack_adding_cone::values,
        construct: heat_ctor,
    },
    Registration {
        id: "healing_drip",
        shadow_attributes: Some(&["heal"]),
        spawn_radius: None,
        common: healing_drip::valid,
        complete: healing_drip::values,
        construct: heal_channel_ctor,
    },
    Registration {
        id: "hiding_fog",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: thrown_area::valid,
        complete: thrown_area::values,
        construct: thrown_ctor,
    },
    Registration {
        id: "explosive_firework",
        shadow_attributes: Some(&["first", "later"]),
        spawn_radius: None,
        common: thrown_area::valid,
        complete: thrown_area::values,
        construct: thrown_ctor,
    },
    Registration {
        id: "area_heal",
        shadow_attributes: Some(&["first", "later"]),
        spawn_radius: None,
        common: thrown_area::valid,
        complete: thrown_area::values,
        construct: thrown_ctor,
    },
    Registration {
        id: "speed_increasing_spell",
        shadow_attributes: Some(&["heal"]),
        spawn_radius: None,
        common: speed_increasing_spell::valid_parameters,
        complete: renew_values,
        construct: renew_ctor,
    },
    Registration {
        id: "exploding_sand",
        shadow_attributes: Some(&["damage"]),
        spawn_radius: None,
        common: exploding_sand::valid_parameters,
        complete: positive_damage,
        construct: sand_ctor,
    },
    Registration {
        id: "virtual",
        shadow_attributes: None,
        spawn_radius: None,
        common: any,
        complete: any,
        construct: virtual_ctor,
    },
    Registration {
        id: "disarming",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: disarming::valid_parameters,
        complete: any,
        construct: disarm_ctor,
    },
    Registration {
        id: "circling_birds",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: circling_birds::valid_parameters,
        complete: any,
        construct: birds_ctor,
    },
    Registration {
        id: "biting_cat",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: biting_cat::valid_parameters,
        complete: any,
        construct: cat_ctor,
    },
    Registration {
        id: "flying_broomstick",
        shadow_attributes: Some(&[]),
        spawn_radius: None,
        common: flying_broomstick::valid_parameters,
        complete: positive_damage,
        construct: broom_ctor,
    },
    Registration {
        id: "random_lightning",
        shadow_attributes: Some(&[
            "damage0", "damage1", "damage2", "damage3", "damage4", "damage5",
        ]),
        spawn_radius: None,
        common: random_lightning::valid_parameters,
        complete: lightning_values,
        construct: lightning_ctor,
    },
    Registration {
        id: "resource_painter",
        shadow_attributes: None,
        spawn_radius: Some(resource_painter_radius),
        common: resource_painter::valid_parameters,
        complete: positive_hp,
        construct: resource_painter_ctor,
    },
    Registration {
        id: "spell_copier",
        shadow_attributes: None,
        spawn_radius: Some(spell_copier_radius),
        common: spell_copier::valid_parameters,
        complete: positive_hp,
        construct: spell_copier_ctor,
    },
];
fn registration(id: &str) -> Option<&'static Registration> {
    REGISTRY.iter().find(|r| r.id == id)
}
pub(crate) fn shadow_attributes(id: &str) -> Option<&'static [&'static str]> {
    registration(id).and_then(|r| r.shadow_attributes)
}
pub fn valid_parameters(id: &str, values: &Values) -> bool {
    registration(id).is_some_and(|r| (r.common)(values))
}
pub fn valid_effect_values(id: &str, values: &Values) -> bool {
    registration(id).is_some_and(|r| (r.common)(values) && (r.complete)(values))
}
pub fn supports(id: &str) -> bool {
    registration(id).is_some()
}
/// Construct before committing the player's transaction; no mutable Battle access.
pub fn execute(context: CastContext) -> Option<Box<dyn State>> {
    #[cfg(test)]
    if context.effect_id == "probe_damage" {
        return Some(Box::new(ProbeDamage(context)));
    }
    let r = registration(&context.effect_id)?;
    if !(r.common)(&context.values) || !(r.complete)(&context.values) {
        return None;
    }
    (r.construct)(context)
}

#[cfg(test)]
struct ProbeDamage(CastContext);
#[cfg(test)]
impl State for ProbeDamage {
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn grade(&self) -> crate::battle::Grade {
        crate::battle::Grade(2)
    }
    fn step(&self, _: StateId, _: &crate::battle::BattleView<'_>) -> crate::battle::Outcome {
        crate::battle::Outcome {
            operations: vec![crate::battle::TargetOperation {
                target: self.0.source,
                operation: crate::battle::Modification::Damage {
                    amount: self.0.values["amount"],
                    source: None,
                },
            }],
            finish: true,
            ..Default::default()
        }
    }
    fn apply_update(&mut self, _: Box<dyn std::any::Any + Send>) {}
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

#[cfg(test)]
#[path = "mod/tests/tests.rs"]
mod tests;
