//! Player-owned resources, card instances, loadout resolution and private views.
use crate::battle::BattleConfig;
use rand::SeedableRng;
use rand::{seq::SliceRandom, Rng};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct CardInstance {
    pub id: u64,
    pub kind: String,
    pub level: u32,
    pub cost: f64,
    pub flags: BTreeMap<String, bool>,
    pub parameters: BTreeMap<String, f64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FiveCostAnimalStrengthenerPiece {
    Knight,
    Bishop,
    Castle,
}
impl FiveCostAnimalStrengthenerPiece {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Knight => "knight",
            Self::Bishop => "bishop",
            Self::Castle => "castle",
        }
    }
    pub(crate) fn from_wire_id(value: f64) -> Option<Self> {
        if value == 1. {
            Some(Self::Knight)
        } else if value == 2. {
            Some(Self::Bishop)
        } else if value == 3. {
            Some(Self::Castle)
        } else {
            None
        }
    }
}
/// One summon takes the full batch; multi-unit casts give the first unit one
/// of each kind and distribute duplicates in appearance order.
pub fn five_cost_animal_strengthener_distribute(batch: &[FiveCostAnimalStrengthenerPiece], unit_count: usize) -> Vec<Vec<FiveCostAnimalStrengthenerPiece>> {
    if unit_count == 0 {
        return Vec::new();
    }
    let mut result = vec![Vec::new(); unit_count];
    if unit_count == 1 {
        result[0].extend_from_slice(batch);
        return result;
    }
    let mut duplicates = Vec::new();
    for &piece in batch {
        if result[0].contains(&piece) {
            duplicates.push(piece);
        } else {
            result[0].push(piece);
        }
    }
    for (index, piece) in duplicates.into_iter().enumerate() {
        result[1 + index % (unit_count - 1)].push(piece);
    }
    result
}

#[derive(Clone, Debug, Default)]
pub struct FiveCostAnimalStrengthenerProgress {
    pub lit: Vec<FiveCostAnimalStrengthenerPiece>,
    pub preview: Option<FiveCostAnimalStrengthenerPiece>,
    pub stored_mana: f64,
}
impl FiveCostAnimalStrengthenerProgress {
    fn select_preview(&mut self, rng: &mut rand::rngs::StdRng) {
        let options: Vec<_> = [FiveCostAnimalStrengthenerPiece::Knight, FiveCostAnimalStrengthenerPiece::Bishop, FiveCostAnimalStrengthenerPiece::Castle]
            .into_iter()
            .filter(|piece| {
                self.lit.len() == 3 || self.lit.iter().filter(|other| *other == piece).count() < 2
            })
            .collect();
        self.preview = Some(options[rng.random_range(0..options.len())]);
    }
    fn refill(&mut self, rng: &mut rand::rngs::StdRng, config: &crate::battle::FiveCostAnimalStrengthenerEchoConfig) {
        if self.preview.is_none() {
            self.select_preview(rng);
        }
        let tolerance =
            32. * f64::EPSILON * self.stored_mana.abs().max(config.mana_per_piece).max(1.);
        while self.lit.len() < 3 && self.stored_mana + tolerance >= config.mana_per_piece {
            self.stored_mana = (self.stored_mana - config.mana_per_piece).max(0.);
            self.lit.push(self.preview.expect("piece preview exists"));
            self.select_preview(rng);
        }
        self.stored_mana = self.stored_mana.min(config.max_stored_mana);
    }
    pub fn consume_batch(
        &mut self,
        rng: &mut rand::rngs::StdRng,
        config: &crate::battle::FiveCostAnimalStrengthenerEchoConfig,
    ) -> Vec<FiveCostAnimalStrengthenerPiece> {
        let result = std::mem::take(&mut self.lit);
        self.refill(rng, config);
        result
    }
}
impl CardInstance {
    pub fn echo_bonus(&self) -> Option<u32> {
        let v = self.parameters.get("echo_bonus").copied().unwrap_or(0.0);
        if !v.is_finite() || v < 0.0 || v.fract() != 0.0 || v > u32::MAX as f64 {
            None
        } else {
            Some(v as u32)
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CardDefinition {
    pub kind: String,
    pub effect_id: String,
    /// Optional definition-specific automatic targeting policy; absent uses legacy mapping.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_target: Option<String>,
    /// Summons sharing this group use the same per-team capacity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summon_count_group: Option<String>,
    #[serde(default = "default_minimum_level")]
    pub minimum_level: u32,
    #[serde(default)]
    pub levels: BTreeMap<u32, BTreeMap<String, f64>>,
    #[serde(default)]
    pub parameters: BTreeMap<String, f64>,
    pub display_name: String,
    #[serde(default)]
    pub quality: Option<String>,
    /// Companion potential is independent of rarity; missing is unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub potential: Option<String>,
    pub category: String,
    pub base_cost: f64,
    pub target_mode: String,
    #[serde(default)]
    pub target_range: Option<f64>,
    #[serde(default)]
    pub friendly_target_range: Option<f64>,
    #[serde(default)]
    pub current_half_only: bool,
    #[serde(default)]
    pub forbid_mounted: bool,
    #[serde(default)]
    pub knockback_interruptible: bool,
    #[serde(default)]
    pub max_cast_distance: Option<f64>,
    pub preview_type: String,
    #[serde(default)]
    pub preview_radius: Option<f64>,
    #[serde(default)]
    pub preview_width: Option<f64>,
    pub windup: f64,
    #[serde(default)]
    pub run_during_windup: Option<bool>,
    #[serde(default)]
    pub queue_during_windup: Option<bool>,
    pub stop_move: bool,
    pub continue_move: bool,
    pub allow_new_move: bool,
    pub allow_special: bool,
}
fn default_minimum_level() -> u32 {
    1
}
impl CardDefinition {
    /// Compatibility for configurations written before these strategy fields existed.
    pub fn runs_during_windup(&self) -> bool {
        self.run_during_windup
            .unwrap_or(self.effect_id == "disarming")
    }
    pub fn queues_during_windup(&self) -> bool {
        self.queue_during_windup
            .unwrap_or(self.effect_id == "disarming")
    }
    pub fn level_values(&self, level: u32) -> Option<&BTreeMap<String, f64>> {
        self.levels.get(&level)
    }
    /// Battle-only level resolution. Configured levels stay authoritative; missing
    /// levels inside the table remain invalid. Loadout validation uses supports_level.
    pub fn effect_level_values(&self, level: u32) -> Option<BTreeMap<String, f64>> {
        if level < self.minimum_level
            || self
                .parameters
                .get("base_level")
                .is_some_and(|base| (level as f64) < *base)
        {
            return None;
        }
        if self.levels.is_empty() {
            return Some(BTreeMap::new());
        }
        if let Some(values) = self.levels.get(&level) {
            return Some(values.clone());
        }
        let (&last, values) = self.levels.last_key_value()?;
        if level <= last {
            return None;
        }
        // Swell's level-dependent duration is evaluated from the actual level;
        // its table has no numeric values that should be extrapolated.
        if self.kind == "strengthen_liquid" {
            return Some(values.clone());
        }
        let continuous: &[&str] = match self.kind.as_str() {
            "resource_painter"
            | "spell_copier"
            | "accelerating_bottle"
            | "teleporting_companion" => &["max_hp"],
            "troll"
            | "centaur_archer"
            | "six_spiders"
            | "one_book"
            | "three_books"
            | "fire_breathing_dragon"
            | "ball_striker"
            | "self_protecting_crab"
            | "firework_shooter"
            | "biting_flies"
            | "slingshot"
            | "cost_reducing_snail"
            | "cost_reducing_dog"
            | "twin_fighters"
            | "self_protecting_statue"
            | "animal_eater"
            | "three_fighters"
            | "controlling_box" => &["max_hp", "damage"],
            "splitting_cat" => &["max_hp", "middle_hp", "small_hp", "damage"],
            "damage_increaser" => &[
                "max_hp",
                "damage",
                "damage_cap",
                "statue_hp",
                "statue_damage",
            ],
            "freezing_zone" => &["initial_damage", "burst_damage"],
            "charged_truck" => &["initial_damage", "dot_damage"],
            "blowing_wind" | "multi_ice" | "linked_damage" | "water_gun" | "charging_pig" => {
                &["damage"]
            }
            "attack_adding_cone" => &["damage", "attack_bonus"],
            "exploding_rhino" => &["max_hp", "damage", "magic_damage"],
            "hatching_dragon_egg" => &["max_hp", "dragon_hp", "damage", "magic_damage"],
            "merging_fire" => &[
                "burn1", "burn2", "burn3", "burn4", "blast2", "blast3", "blast4",
            ],
            "spark_shooting_dragon" => &["max_hp", "spark_damage", "assault_damage"],
            "invincible_mover" => &["attack_bonus", "damage"],
            "killing_melon" | "bouncing_marble" => &["damage0", "damage1", "damage2", "damage3"],
            "slowing_poison" => &["damage", "spider_hp", "spider_damage"],
            "spider_maker" => &[
                "max_hp",
                "hatch_cost",
                "spider_hp",
                "spider_damage",
                "poison_damage",
            ],
            "random_lightning" => &[
                "damage0", "damage1", "damage2", "damage3", "damage4", "damage5",
            ],
            "flying_broomstick" | "exploding_sand" | "bouncing_dart" | "bouncing_aoe"
            | "forced_puller" | "local_control" | "moving_cloud" | "growing_snowball" => {
                &["damage"]
            }
            "speed_increasing_spell" | "healing_drip" | "group_teleport" => &["heal"],
            "area_heal" | "explosive_firework" | "hiding_fog" => &["first", "later"],
            "small_shield" => &["shield"],
            "big_shield" => &["health"],
            _ => return None,
        };
        let factor = 1.07_f64.powf(f64::from(level - last));
        if !factor.is_finite() {
            return None;
        }
        let mut result = values.clone();
        for (key, value) in &mut result {
            if continuous.contains(&key.as_str()) {
                let scaled = (*value * factor).round();
                // Above 2^53 integers are no longer exactly representable in f64.
                if !scaled.is_finite() || scaled < 0. || scaled > 9_007_199_254_740_992. {
                    return None;
                }
                *value = scaled;
            } else if !(self.kind == "speed_increasing_spell" && key == "uses") {
                // Unknown fields must never silently acquire an invented rule.
                return None;
            }
        }
        Some(result)
    }
    pub fn supports_effect_level(&self, level: u32) -> bool {
        self.effect_level_values(level).is_some()
    }
    pub fn supports_level(&self, level: u32) -> bool {
        level >= self.minimum_level
            && self
                .parameters
                .get("base_level")
                .is_none_or(|base| (level as f64) >= *base)
            && (self.levels.is_empty() || self.levels.contains_key(&level))
    }
    pub fn valid(&self, id: &str) -> bool {
        self.kind == id
            && !id.is_empty()
            && self
                .summon_count_group
                .as_deref()
                .is_none_or(|group| !group.trim().is_empty())
            && self.minimum_level > 0
            && self
                .parameters
                .get("auto_target_ground_only")
                .is_none_or(|v| *v == 0. || *v == 1.)
            && self
                .parameters
                .get("auto_target_requires_enemy")
                .is_none_or(|v| *v == 0. || *v == 1.)
            && crate::cards::supports(&self.effect_id)
            && crate::cards::valid_parameters(&self.effect_id, &self.parameters)
            && matches!(self.category.as_str(), "spell" | "summon" | "companion")
            && self.target_mode == "point"
            && self.target_range.is_none_or(|v| v.is_finite() && v >= 0.0)
            && self
                .friendly_target_range
                .is_none_or(|v| v.is_finite() && v >= 0.0)
            && self
                .max_cast_distance
                .is_none_or(|v| v.is_finite() && v >= 0.0)
            && matches!(
                self.preview_type.as_str(),
                "point" | "circle" | "path" | "direction" | "polygon" | "none" | "strip"
            )
            && self
                .preview_radius
                .is_none_or(|v| v.is_finite() && v >= 0.0)
            && self.preview_width.is_none_or(|v| v.is_finite() && v >= 0.0)
            && self.base_cost.is_finite()
            && self.base_cost >= 0.0
            && self.windup.is_finite()
            && self.windup >= 0.0
            && (if self.levels.is_empty() {
                crate::cards::valid_effect_values(&self.effect_id, &self.parameters)
            } else {
                true
            })
            && self.levels.iter().all(|(level, values)| {
                let mut merged = self.parameters.clone();
                merged.extend(values.clone());
                *level > 0
                    && values.values().all(|v| v.is_finite())
                    && crate::cards::valid_effect_values(&self.effect_id, &merged)
            })
            && self.parameters.values().all(|v| v.is_finite())
    }
}
#[derive(Clone, Debug)]
pub struct Casting {
    pub card: CardInstance,
    pub definition: CardDefinition,
    pub remaining: f64,
    pub target: crate::geometry::Point,
    pub context: crate::cards::CastContext,
}
#[derive(Clone, Debug, Serialize)]
pub struct Companion {
    pub id: u64,
    pub kind: String,
    #[serde(skip)]
    pub level_override: Option<u32>,
}
impl Companion {
    pub fn level(&self, cfg: &BattleConfig) -> u32 {
        self.level_override.unwrap_or_else(|| {
            cfg.test_card_levels
                .get(&self.kind)
                .copied()
                .unwrap_or(cfg.test_card_level)
        })
    }
}
#[derive(Clone, Debug)]
pub struct MoveWindow {
    pub elapsed: f64,
    pub charged: bool,
}
/// Last accepted ordinary spell, before any future echo-level adjustment.
#[derive(Clone, Debug, PartialEq)]
pub struct SpellRecord {
    pub kind: String,
    pub level: u32,
    pub base_cost: f64,
    pub echo_bonus: u32,
}
#[derive(Clone, Debug)]
pub struct ResolvedCard {
    pub definition: CardDefinition,
    pub level: u32,
    pub cost: f64,
}
#[derive(Clone, Debug)]
pub enum QueuedCast {
    Move(crate::geometry::Point, Option<crate::battle::MoveSource>),
    Card(u64, crate::geometry::Point),
    SelfCard(u64, crate::geometry::Point),
    Companion(u64, crate::geometry::Point),
    AutoCard(u64),
    AutoCompanion(u64),
}
/// Cost modifiers inspect both the played and the effective card identities.
pub trait CostModifier: Send + Sync + std::fmt::Debug {
    fn apply(&self, context: &crate::cards::formulas::CopyCostContext<'_>, cost: f64) -> f64;
    /// Ordinary instances are unaffected unless a modifier explicitly opts in.
    fn apply_original(
        &self,
        _context: &crate::cards::formulas::CopyCostContext<'_>,
        cost: f64,
    ) -> f64 {
        cost
    }
    /// Same-group presence effects apply once even when multiple sources exist.
    fn original_group(&self) -> Option<&'static str> {
        None
    }
}
#[derive(Clone, Debug)]
pub struct PlayerData {
    pub five_cost_animal_strengthener: FiveCostAnimalStrengthenerProgress,
    pub big_animal_strengthener_card: Option<u64>,
    pub red_synergy: bool,
    pub red_pending: bool,
    pub soft_action_remaining: f64,
    pub next_generated_id: u64,
    pub steal_notices: VecDeque<(u64, String)>,
    pub next_steal_notice: u64,
    pub card_notices: VecDeque<(u64, String, u64)>,
    pub next_card_notice: u64,
    pub mana: f64,
    pub move_cards: u32,
    pub natural_progress: f64,
    pub natural_count: usize,
    pub deck: Vec<CardInstance>,
    pub companions: Vec<Companion>,
    /// Original pool is retained independently from the consumed queue.
    pub original_companions: Vec<Companion>,
    pub six_companion_carrier_extra_count: u32,
    pub resource_converter_move_count: u8,
    pub resource_converter_pending_snitch: bool,
    pub resource_converter_mana_spent: f64,
    pub killing_melon_layers: u8,
    pub companion_elapsed: f64,
    pub companion_duration: f64,
    pub companion_full: f64,
    pub special_slots: Vec<CardInstance>,
    pub echo: Option<String>,
    pub echo_cast_count: u8,
    pub echo_rng: rand::rngs::StdRng,
    pub echo_data: BTreeMap<String, f64>,
    pub cost_modifiers: BTreeMap<(crate::battle::StateId, u32), std::sync::Arc<dyn CostModifier>>,
    pub last_spell: Option<SpellRecord>,
    pub queued_casts: VecDeque<QueuedCast>,
    pub cast_queue_rejections: u64,
    pub cast_rejection_counts: [u64; 7],
    pub casting: Option<Casting>,
    pub movement: Option<MoveWindow>,
    /// Owner State and range of the currently available temporary teleport.
    pub temporary_apparition: Option<(crate::battle::StateId, f64)>,
    pub teleporter_next_apparition: bool,
    pub teleporter_bonus_remaining: f64,
    pub apparition_providers: std::collections::BTreeSet<crate::battle::StateId>,
    pub provider_apparition_pending: bool,
}
#[derive(Clone, Serialize)]
pub struct PrivateSnapshot {
    pub move_source_supported: bool,
    pub echo: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark_caster_commander_corruption: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark_caster_commander_max: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_order_strengthener_sequence: Option<Vec<u32>>,
    pub echo_cast_count: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub healer_attacks: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub five_cost_animal_strengthener_pieces: Option<Vec<&'static str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub five_cost_animal_strengthener_preview: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub five_cost_animal_strengthener_stored_mana: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub killing_melon_layers: Option<u8>,
    pub mana: f64,
    pub steal_notices: Vec<(u64, String)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub card_notices: Vec<(u64, String, u64)>,
    pub mana_max: f64,
    pub move_cards: u32,
    pub hand: Vec<CardDisplay>,
    pub preview: Option<CardDisplay>,
    pub companion: Option<CardDisplay>,
    /// Radius needed for a companion placement preview; None means no Unit placement.
    pub companion_spawn_radius: Option<f64>,
    pub companion_count: usize,
    pub companion_ready: bool,
    pub companion_remaining: f64,
    pub companion_full: f64,
    pub move_regen_progress: f64,
    pub move_regen_interval: f64,
    pub move_active: bool,
    pub temporary_apparition: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temporary_apparition_range: Option<f64>,
    pub move_window_active: bool,
    pub move_window_duration: f64,
    pub move_window_remaining: f64,
    pub casting: bool,
    pub cast_queue_rejections: u64,
}
#[derive(Clone, Serialize)]
pub struct PlacementPreview {
    pub effect_id: String,
    pub category: String,
    pub max_cast_distance: Option<f64>,
    pub target_range: Option<f64>,
    pub current_half_only: bool,
    pub parameters: BTreeMap<String, f64>,
}
#[derive(Clone, Serialize)]
pub struct CardDisplay {
    pub expensive_spell_caster_bonus: bool,
    pub red_upgraded: bool,
    pub id: u64,
    #[serde(skip)]
    pub(crate) base_cost: f64,
    pub kind: String,
    pub level: u32,
    pub cost: f64,
    pub display_name: String,
    pub quality: Option<String>,
    pub category: String,
    pub target_mode: String,
    pub max_cast_distance: Option<f64>,
    pub cast_half_only: bool,
    pub friendly_target_range: Option<f64>,
    pub preview_type: String,
    pub preview_radius: Option<f64>,
    pub preview_width: Option<f64>,
    pub available: bool,
    pub source_marker: Option<&'static str>,
    pub spell_copier_copyable: bool,
    pub effect_kind: Option<String>,
    pub effect_level: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<PlacementPreview>,
}
impl PlayerData {
    /// Select one original instance before any in-battle costs or temporary cards exist.
    pub(crate) fn select_big_animal_strengthener_card(&mut self, cfg: &BattleConfig) {
        let mut candidates: Vec<(u64, f64)> = self
            .deck
            .iter()
            .filter_map(|card| {
                let def = definition(&card.kind, cfg)?;
                (def.category == "summon").then_some((card.id, def.base_cost))
            })
            .collect();
        if candidates.is_empty() {
            self.big_animal_strengthener_card = None;
            return;
        }
        let max = candidates
            .iter()
            .map(|(_, cost)| *cost)
            .fold(f64::NEG_INFINITY, f64::max);
        candidates.retain(|(_, cost)| *cost == max);
        candidates.sort_by_key(|(id, _)| *id);
        self.big_animal_strengthener_card = Some(candidates[self.echo_rng.random_range(0..candidates.len())].0);
    }
    pub fn new(cfg: &BattleConfig, player: usize) -> Self {
        let mut deck = cfg
            .test_deck
            .iter()
            .enumerate()
            .map(|(i, kind)| CardInstance {
                id: (player as u64) * 100 + i as u64,
                kind: kind.clone(),
                level: cfg
                    .test_card_levels
                    .get(kind)
                    .copied()
                    .unwrap_or(cfg.test_card_level),
                cost: definition(kind, cfg).map_or(0.0, |d| d.base_cost),
                flags: BTreeMap::new(),
                parameters: BTreeMap::new(),
            })
            .collect::<Vec<_>>();
        if let Some(seed) = cfg.battle_seed {
            let mut rng = rand::rngs::StdRng::seed_from_u64(seed ^ (player as u64));
            deck.shuffle(&mut rng);
        } else {
            deck.shuffle(&mut rand::rng());
        }
        let companions: Vec<_> = cfg
            .test_companions
            .iter()
            .enumerate()
            .map(|(i, kind)| Companion {
                id: (player as u64) * 100 + 90 + i as u64,
                kind: kind.clone(),
                level_override: None,
            })
            .collect();
        Self {
            soft_action_remaining: 0.,
            next_generated_id: (player as u64) << 32,
            steal_notices: VecDeque::new(),
            next_steal_notice: 0,
            card_notices: VecDeque::new(),
            next_card_notice: 0,
            mana: cfg.mana_initial,
            move_cards: cfg.move_cards_initial,
            natural_progress: 0.,
            five_cost_animal_strengthener: FiveCostAnimalStrengthenerProgress::default(),
            big_animal_strengthener_card: None,
            red_synergy: false,
            red_pending: false,
            natural_count: 0,
            deck,
            original_companions: companions.clone(),
            companions,
            six_companion_carrier_extra_count: 0,
            resource_converter_move_count: 0,
            resource_converter_pending_snitch: false,
            resource_converter_mana_spent: 0.,
            killing_melon_layers: 0,
            temporary_apparition: None,
            teleporter_next_apparition: false,
            teleporter_bonus_remaining: 0.,
            apparition_providers: std::collections::BTreeSet::new(),
            provider_apparition_pending: false,
            companion_elapsed: 0.,
            companion_duration: cfg.companion_initial_cooldown,
            companion_full: cfg.companion_initial_cooldown,
            special_slots: vec![],
            echo: None,
            echo_cast_count: 0,
            echo_rng: rand::rngs::StdRng::seed_from_u64(
                cfg.battle_seed.unwrap_or_else(rand::random) ^ ((player as u64) << 32),
            ),
            echo_data: BTreeMap::new(),
            cost_modifiers: BTreeMap::new(),
            last_spell: None,
            queued_casts: VecDeque::new(),
            cast_queue_rejections: 0,
            cast_rejection_counts: [0; 7],
            casting: None,
            movement: None,
        }
    }
    pub fn snapshot(&self, cfg: &BattleConfig) -> PrivateSnapshot {
        PrivateSnapshot {
            move_source_supported: true,
            echo: self.echo.clone(),
            dark_caster_commander_corruption: None,
            dark_caster_commander_max: None,
            card_order_strengthener_sequence: None,
            echo_cast_count: self.echo_cast_count,
            healer_attacks: None,
            five_cost_animal_strengthener_pieces: (self.echo.as_deref() == Some("five_cost_animal_strengthener"))
                .then(|| self.five_cost_animal_strengthener.lit.iter().map(|p| p.as_str()).collect()),
            five_cost_animal_strengthener_preview: (self.echo.as_deref() == Some("five_cost_animal_strengthener"))
                .then(|| self.five_cost_animal_strengthener.preview.map(|p| p.as_str()))
                .flatten(),
            five_cost_animal_strengthener_stored_mana: (self.echo.as_deref() == Some("five_cost_animal_strengthener"))
                .then_some(self.five_cost_animal_strengthener.stored_mana),
            killing_melon_layers: (self.deck.iter().any(|c| c.kind == "killing_melon")
                || self
                    .last_spell
                    .as_ref()
                    .is_some_and(|s| s.kind == "killing_melon"))
            .then_some(self.killing_melon_layers),
            mana: self.mana,
            steal_notices: self.steal_notices.iter().cloned().collect(),
            card_notices: self.card_notices.iter().cloned().collect(),
            mana_max: cfg.mana_max,
            move_cards: self.move_cards,
            hand: self
                .deck
                .iter()
                .take(4)
                .filter_map(|card| self.card_display(card, cfg))
                .collect(),
            preview: self
                .deck
                .get(4)
                .and_then(|card| self.card_display(card, cfg)),
            companion: self.companions.first().and_then(|companion| {
                let instance = CardInstance {
                    id: companion.id,
                    kind: companion.kind.clone(),
                    level: companion.level(cfg),
                    cost: 0.0,
                    flags: BTreeMap::new(),
                    parameters: BTreeMap::new(),
                };
                self.card_display(&instance, cfg).map(|mut card| {
                    card.available =
                        card.available && self.companion_elapsed >= self.companion_duration;
                    card
                })
            }),
            companion_spawn_radius: self.companions.first().and_then(|companion| {
                definition(&companion.kind, cfg)
                    .and_then(|def| crate::cards::companion_spawn_radius(&def, cfg.collision))
            }),
            companion_count: self.companions.len(),
            companion_ready: !self.companions.is_empty()
                && self.companion_elapsed >= self.companion_duration,
            companion_remaining: (self.companion_duration - self.companion_elapsed).max(0.),
            companion_full: self.companion_full,
            move_regen_progress: self.natural_progress,
            move_regen_interval: cfg.move_regen_intervals
                [self.natural_count.min(cfg.move_regen_intervals.len() - 1)],
            move_active: self.movement.is_some(),
            temporary_apparition: self.apparition_range(cfg).is_some(),
            temporary_apparition_range: self.apparition_range(cfg),
            move_window_active: self.movement.as_ref().is_some_and(|w| !w.charged),
            move_window_duration: cfg.move_window,
            move_window_remaining: self
                .movement
                .as_ref()
                .filter(|w| !w.charged)
                .map_or(0., |w| (cfg.move_window - w.elapsed).max(0.)),
            casting: self.casting.is_some(),
            cast_queue_rejections: self.cast_queue_rejections,
        }
    }
    pub fn resolve_card(&self, card: &CardInstance, cfg: &BattleConfig) -> Option<ResolvedCard> {
        let mut resolved = self.resolve_card_with_modifier(card, cfg, |context, mut value| {
            for modifier in self.cost_modifiers.values() {
                value = modifier.apply(context, value);
            }
            value
        })?;
        if card.kind != "spell_copy" {
            let context = crate::cards::formulas::CopyCostContext {
                played_kind: &card.kind,
                effect_kind: &resolved.definition.kind,
                original_base_cost: resolved.definition.base_cost,
            };
            let mut groups = std::collections::BTreeSet::new();
            for modifier in self.cost_modifiers.values() {
                if modifier
                    .original_group()
                    .is_some_and(|group| !groups.insert(group))
                {
                    continue;
                }
                resolved.cost = modifier.apply_original(&context, resolved.cost);
            }
            if !resolved.cost.is_finite() {
                return None;
            }
            let minimum = if self.red_synergy
                && resolved.definition.category == "spell"
                && resolved.definition.base_cost >= 4.
                && cfg.three_colored.spell_discount > 0.
                && card.cost > 0.
            {
                1.
            } else {
                0.
            };
            resolved.cost = resolved.cost.max(minimum);
        }
        Some(resolved)
    }
    pub fn resolve_card_with_modifier(
        &self,
        card: &CardInstance,
        cfg: &BattleConfig,
        adjust: impl FnOnce(&crate::cards::formulas::CopyCostContext<'_>, f64) -> f64,
    ) -> Option<ResolvedCard> {
        let own = definition(&card.kind, cfg)?;
        let red_discount = if self.red_synergy && own.category == "spell" && own.base_cost >= 4. {
            cfg.three_colored.spell_discount
        } else {
            0.
        };
        let discount = card.parameters.get("hand_discount").copied().unwrap_or(0.);
        let book_discount = card.parameters.get("book_discount").copied().unwrap_or(0.);
        let move_discount = card
            .parameters
            .get("move_card_discount")
            .copied()
            .unwrap_or(0.);
        let spell_discount = card
            .parameters
            .get("spell_card_discount")
            .copied()
            .unwrap_or(0.);
        let echo_discount = card.parameters.get("echo_discount").copied().unwrap_or(0.);
        if !discount.is_finite()
            || discount < 0.
            || !book_discount.is_finite()
            || book_discount < 0.
            || !move_discount.is_finite()
            || move_discount < 0.
            || !spell_discount.is_finite()
            || spell_discount < 0.
            || !echo_discount.is_finite()
        {
            return None;
        }
        if card.kind != "spell_copy" {
            return Some(ResolvedCard {
                definition: own,
                level: card.level.checked_add(card.echo_bonus()?)?,
                cost: (if discount > 0. && card.cost > 0. {
                    (card.cost - discount).max(1.)
                } else {
                    card.cost
                } - echo_discount
                    - book_discount
                    - move_discount
                    - spell_discount
                    - red_discount)
                    .max(if red_discount > 0. && card.cost > 0. {
                        1.
                    } else {
                        0.
                    }),
            });
        }
        let previous = self.last_spell.as_ref()?;
        let effect = definition(&previous.kind, cfg)?;
        let bonus = card.echo_bonus()?;
        let level = crate::cards::formulas::copied_level(
            previous.level,
            card.level,
            bonus,
            previous.echo_bonus,
        )?;
        let surcharge = *own.parameters.get("surcharge")?;
        let context = crate::cards::formulas::CopyCostContext {
            played_kind: &card.kind,
            effect_kind: &previous.kind,
            original_base_cost: previous.base_cost,
        };
        let cost = crate::cards::formulas::copied_cost(&context, surcharge, adjust)?;
        let cost = if discount > 0. {
            (cost - discount).max(1.)
        } else {
            cost
        };
        Some(ResolvedCard {
            definition: effect,
            level,
            cost: (cost - echo_discount - red_discount).max(if red_discount > 0. && cost > 0. {
                1.
            } else {
                0.
            }),
        })
    }
    /// Called only after a normal spell has been accepted and its deck rotation committed.
    pub fn accepted_spell_for_echo(&mut self, cfg: &BattleConfig) {
        if self.echo.as_deref() != Some("expensive_spell_caster") {
            return;
        }
        self.echo_cast_count += 1;
        if self.echo_cast_count < 3 {
            return;
        }
        self.echo_cast_count = 0;
        let mut candidates = Vec::new();
        let mut maximum = f64::NEG_INFINITY;
        for (index, card) in self.deck.iter().take(4).enumerate() {
            let Some(resolved) = self.resolve_card(card, cfg) else {
                continue;
            };
            if resolved.definition.category != "spell" {
                continue;
            }
            match resolved.cost.total_cmp(&maximum) {
                std::cmp::Ordering::Greater => {
                    maximum = resolved.cost;
                    candidates.clear();
                    candidates.push(index);
                }
                std::cmp::Ordering::Equal => candidates.push(index),
                _ => {}
            }
        }
        if candidates.is_empty() {
            return;
        }
        let index = candidates[self.echo_rng.random_range(0..candidates.len())];
        let level_bonus = 1 + u32::from(self.echo_rng.random_bool(0.5));
        let card = &mut self.deck[index];
        let new_cost = (maximum / 2.).ceil().max(maximum - 4.);
        // A signed offset preserves the specified ceil formula even for a
        // fractional current cost below one, where rounding raises the result.
        *card.parameters.entry("echo_discount".into()).or_insert(0.) += maximum - new_cost;
        *card.parameters.entry("echo_bonus".into()).or_insert(0.) += f64::from(level_bonus);
        if card.parameters["echo_discount"] > 0. {
            card.flags.insert("expensive_spell_caster".into(), true);
        } else {
            card.flags.remove("expensive_spell_caster");
        }
    }
    fn card_display(&self, card: &CardInstance, cfg: &BattleConfig) -> Option<CardDisplay> {
        let own = definition(&card.kind, cfg)?;
        let resolved = self.resolve_card(card, cfg);
        let flash = card.kind == "spell_copy";
        let effect = resolved.as_ref().map(|r| &r.definition).unwrap_or(&own);
        let cost = resolved.as_ref().map_or(card.cost, |r| r.cost);
        let level = resolved.as_ref().map_or(card.level, |r| r.level);
        let placement = if resolved.is_some()
            && (matches!(effect.category.as_str(), "summon" | "companion")
                || effect.effect_id == "player_clone"
                || (effect.preview_type == "direction"
                    && (effect.parameters.contains_key("spread")
                        || effect.parameters.contains_key("half_angle"))))
        {
            let mut values = effect.parameters.clone();
            if let Some(level_values) = effect.effect_level_values(level) {
                values.extend(level_values);
            }
            if let Some(overrides) = cfg.card_level_overrides(&effect.kind, level) {
                values.extend(overrides);
            }
            const GEOMETRY: &[&str] = &[
                "radius",
                "leader_radius",
                "aide_radius",
                "formation_forward",
                "formation_side",
                "formation_back",
                "formation_offset",
                "formation_radius",
                "spawn_offset",
                "spawn_min",
                "spawn_ratio",
                "selection_radius",
                "clamp_target_range",
                "spread",
                "half_angle",
                "range",
            ];
            values.retain(|key, _| GEOMETRY.contains(&key.as_str()));
            Some(PlacementPreview {
                effect_id: effect.effect_id.clone(),
                category: effect.category.clone(),
                max_cast_distance: effect.max_cast_distance,
                target_range: effect.target_range,
                current_half_only: effect.current_half_only,
                parameters: values,
            })
        } else {
            None
        };
        let available = resolved.as_ref().is_some_and(|r| {
            r.definition.supports_effect_level(r.level)
                && crate::cards::supports(&r.definition.effect_id)
        }) && self.casting.is_none()
            && self.can_spend_mana(cost, cfg);
        Some(CardDisplay {
            placement,
            expensive_spell_caster_bonus: card.flags.get("expensive_spell_caster") == Some(&true),
            red_upgraded: card.flags.get("red_upgraded") == Some(&true),
            id: card.id,
            base_cost: card.cost,
            kind: card.kind.clone(),
            level: card.level,
            cost,
            display_name: if flash {
                format!(
                    "复制·{}",
                    resolved
                        .as_ref()
                        .map_or("无", |r| r.definition.display_name.as_str())
                )
            } else {
                own.display_name.clone()
            },
            quality: own.quality.clone(),
            category: own.category.clone(),
            target_mode: effect.target_mode.clone(),
            max_cast_distance: if own.category == "companion" {
                own.max_cast_distance
            } else if effect.effect_id == "big_shield"
                || effect.parameters.get("clamp_target_range") == Some(&1.)
            {
                effect.target_range
            } else {
                None
            },
            cast_half_only: effect.current_half_only,
            friendly_target_range: effect.friendly_target_range,
            preview_type: effect.preview_type.clone(),
            preview_radius: effect.preview_radius,
            preview_width: effect.preview_width,
            available,
            spell_copier_copyable: crate::cards::spell_copier_can_copy(&effect.effect_id),
            source_marker: if card.flags.get("from_book") == Some(&true) {
                Some("randomized_book")
            } else if card.flags.get("from_mind_read") == Some(&true) {
                Some("card_stealer")
            } else {
                None
            },
            effect_kind: if flash {
                resolved.as_ref().map(|r| r.definition.kind.clone())
            } else {
                None
            },
            effect_level: if flash && resolved.is_some() {
                Some(level)
            } else {
                None
            },
        })
    }
    pub fn add_mana(&mut self, amount: f64, c: &BattleConfig) {
        if amount.is_finite() && amount >= 0. {
            self.mana = (self.mana + amount).clamp(c.mana_min, c.mana_max);
        }
    }
    pub fn can_spend_mana(&self, amount: f64, c: &BattleConfig) -> bool {
        let available = self.mana - c.mana_min;
        let tolerance = 32.0 * f64::EPSILON * self.mana.abs().max(amount.abs()).max(1.0);
        amount.is_finite() && amount >= 0.0 && available + tolerance >= amount
    }
    pub fn five_cost_animal_strengthener_charge_spell(&mut self, amount: f64, config: &crate::battle::FiveCostAnimalStrengthenerEchoConfig) {
        if amount.is_finite() && amount >= 0. {
            self.five_cost_animal_strengthener.stored_mana += amount;
            self.five_cost_animal_strengthener.refill(&mut self.echo_rng, config);
        }
    }
    pub fn spend_mana(&mut self, amount: f64, c: &BattleConfig) -> bool {
        if !self.can_spend_mana(amount, c) {
            return false;
        }
        let before = self.mana;
        self.mana = (self.mana - amount).max(c.mana_min);
        if self.echo.as_deref() == Some("resource_converter") {
            self.resource_converter_mana_spent += before - self.mana;
            let threshold = c.resource_converter.mana_per_move;
            let tolerance = 32. * f64::EPSILON * self.resource_converter_mana_spent.abs().max(threshold);
            let cards = ((self.resource_converter_mana_spent + tolerance) / threshold).floor() as u32;
            if cards > 0 {
                self.resource_converter_mana_spent =
                    (self.resource_converter_mana_spent - f64::from(cards) * threshold).max(0.);
                self.add_moves(cards, c);
            }
        }
        true
    }
    pub fn add_moves(&mut self, n: u32, c: &BattleConfig) {
        self.move_cards = self
            .move_cards
            .saturating_add(n)
            .clamp(c.move_cards_min, c.move_cards_max);
    }
    pub fn spend_move(&mut self, c: &BattleConfig) -> bool {
        self.spend_move_with_apparition(c, false)
    }
    /// Call only after the accepted spell has rotated the hand, so a card
    /// entering from the fifth slot participates in the same spell event.
    pub fn accepted_spell_hand_discounts(&mut self, c: &BattleConfig) {
        for card in self.deck.iter_mut().take(4) {
            let Some(amount) = definition(&card.kind, c)
                .and_then(|d| d.parameters.get("spell_card_discount").copied())
                .filter(|v| v.is_finite() && *v > 0.)
            else {
                continue;
            };
            let value = card
                .parameters
                .entry("spell_card_discount".into())
                .or_insert(0.);
            *value = (*value + amount).min(card.cost.max(0.));
        }
    }
    pub fn apparition_range(&self, c: &BattleConfig) -> Option<f64> {
        self.temporary_apparition
            .map(|(_, range)| range)
            .or_else(|| {
                ((self.echo.as_deref() == Some("teleporter") && self.teleporter_next_apparition)
                    || (!self.apparition_providers.is_empty() && self.provider_apparition_pending))
                    .then_some(c.teleporter.move_range)
            })
    }
    /// Called only once a movement card is actually spent; apparition takes
    /// precedence over an already pending ResourceConverter conversion.
    pub fn spend_move_with_apparition(&mut self, c: &BattleConfig, apparition: bool) -> bool {
        if self.move_cards <= c.move_cards_min {
            false
        } else {
            self.move_cards -= 1;
            // A movement-card discount belongs to the currently visible card
            // instance, and is earned only when a movement card is consumed.
            for card in self.deck.iter_mut().take(4) {
                let Some(amount) = definition(&card.kind, c)
                    .and_then(|d| d.parameters.get("move_card_discount").copied())
                    .filter(|v| v.is_finite() && *v > 0.)
                else {
                    continue;
                };
                let value = card
                    .parameters
                    .entry("move_card_discount".into())
                    .or_insert(0.);
                *value = (*value + amount).min(card.cost.max(0.));
            }
            if self.echo.as_deref() == Some("teleporter") {
                self.teleporter_next_apparition = !apparition;
            }
            if !self.apparition_providers.is_empty() {
                self.provider_apparition_pending = true;
            }
            if self.echo.as_deref() == Some("resource_converter") {
                if self.resource_converter_pending_snitch && !apparition {
                    self.resource_converter_pending_snitch = false;
                    self.add_mana(c.resource_converter.snitch_mana, c);
                }
                self.resource_converter_move_count += 1;
                if self.resource_converter_move_count == c.resource_converter.moves_per_snitch {
                    self.resource_converter_move_count = 0;
                    self.resource_converter_pending_snitch = true;
                }
            }
            true
        }
    }
    pub fn settle_move(&mut self, c: &BattleConfig) {
        if self.movement.as_ref().is_some_and(|m| !m.charged) && self.spend_move(c) {
            if let Some(m) = &mut self.movement {
                m.charged = true;
            }
        }
    }
    pub fn stop_move(&mut self, c: &BattleConfig) {
        self.settle_move(c);
        self.movement = None;
    }
    pub fn update_resources(&mut self, dt: f64, elapsed: f64, multiplier: f64, c: &BattleConfig) {
        self.teleporter_bonus_remaining = (self.teleporter_bonus_remaining - dt).max(0.);
        if self.teleporter_bonus_remaining <= 1e-9 {
            self.teleporter_bonus_remaining = 0.;
        }
        let normal = (c.late_1v1_seconds - elapsed).clamp(0., dt);
        let late = dt - normal;
        self.add_mana(
            (normal + late * c.late_mana_multiplier) * multiplier / c.mana_regen_interval,
            c,
        );
        if self.move_cards <= c.move_cards_min {
            self.natural_progress += dt;
            let interval =
                c.move_regen_intervals[self.natural_count.min(c.move_regen_intervals.len() - 1)];
            if self.natural_progress + 1e-9 >= interval {
                self.add_moves(1, c);
                self.natural_progress = 0.;
                self.natural_count += 1;
            }
        }
        self.companion_elapsed = (self.companion_elapsed + dt).min(self.companion_duration);
    }
    pub fn rotate(&mut self, index: usize) -> bool {
        if index >= 4 || index >= self.deck.len() {
            return false;
        }
        if self.deck.len() > 4 {
            let next = self.deck.remove(4);
            let mut used = std::mem::replace(&mut self.deck[index], next);
            used.parameters.remove("move_card_discount");
            used.parameters.remove("spell_card_discount");
            self.deck.push(used);
        } else {
            // A short deck leaves the used instance in place, but it has still
            // been played and its in-hand movement discount must reset.
            self.deck[index].parameters.remove("move_card_discount");
            self.deck[index].parameters.remove("spell_card_discount");
        }
        true
    }
    pub fn use_companion(&mut self, id: u64, c: &BattleConfig) -> bool {
        if self.companions.first().is_some_and(|v| v.id == id)
            && self.companion_elapsed >= self.companion_duration
        {
            self.companions.remove(0);
            self.companion_elapsed = 0.;
            self.companion_duration = if self.echo.as_deref() == Some("six_companion_carrier") {
                (c.companion_next_cooldown - c.six_companion_carrier.cooldown_reduction).max(0.)
            } else if self.red_synergy {
                (c.companion_next_cooldown - c.three_colored.companion_cooldown_reduction).max(0.)
            } else {
                c.companion_next_cooldown
            };
            self.companion_full = self.companion_duration;
            if self.echo.as_deref() == Some("six_companion_carrier")
                && self.companions.is_empty()
                && self.six_companion_carrier_extra_count < c.six_companion_carrier.max_extra_companions
                && !self.original_companions.is_empty()
            {
                if let Some(next) = self.next_generated_id.checked_add(1) {
                    let index = self
                        .echo_rng
                        .random_range(0..self.original_companions.len());
                    let mut companion = self.original_companions[index].clone();
                    companion.id = next;
                    self.next_generated_id = next;
                    self.companions.push(companion);
                    self.six_companion_carrier_extra_count += 1;
                }
            }
            true
        } else {
            false
        }
    }
    pub fn set_companion_cooldown(&mut self, duration: f64, progress: f64) {
        if duration.is_finite() && progress.is_finite() && duration >= 0. && progress >= 0. {
            self.companion_duration = duration;
            self.companion_full = duration;
            self.companion_elapsed = progress.min(duration);
        }
    }
}
pub fn definition(kind: &str, cfg: &BattleConfig) -> Option<CardDefinition> {
    if let Some(d) = cfg.card_definitions.get(kind) {
        return Some(d.clone());
    }
    match kind {
        #[cfg(test)]
        "test_fixture_companion" => Some(CardDefinition {
            kind: kind.into(),
            effect_id: "virtual".into(),
            auto_target: None,
            summon_count_group: None,
            minimum_level: 1,
            levels: BTreeMap::new(),
            parameters: BTreeMap::new(),
            display_name: kind.into(),
            quality: None,
            potential: None,
            category: "companion".into(),
            base_cost: 0.0,
            target_mode: "point".into(),
            target_range: None,
            friendly_target_range: None,
            current_half_only: false,
            forbid_mounted: false,
            knockback_interruptible: false,
            max_cast_distance: None,
            preview_type: "point".into(),
            preview_radius: None,
            preview_width: None,
            windup: 0.0,
            run_during_windup: Some(false),
            queue_during_windup: Some(false),
            stop_move: false,
            continue_move: true,
            allow_new_move: true,
            allow_special: false,
        }),
        "test_instant" => Some(CardDefinition {
            kind: kind.into(),
            effect_id: "virtual".into(),
            auto_target: None,
            summon_count_group: None,
            minimum_level: 1,
            levels: BTreeMap::new(),
            parameters: BTreeMap::new(),
            display_name: kind.into(),
            quality: None,
            potential: None,
            category: "spell".into(),
            base_cost: cfg.test_instant_cost,
            target_mode: "point".into(),
            target_range: None,
            friendly_target_range: None,
            current_half_only: false,
            forbid_mounted: false,
            knockback_interruptible: false,
            max_cast_distance: None,
            preview_type: "point".into(),
            preview_radius: None,
            preview_width: None,
            windup: 0.0,
            run_during_windup: Some(false),
            queue_during_windup: Some(false),
            stop_move: false,
            continue_move: true,
            allow_new_move: true,
            allow_special: false,
        }),
        "test_stop" => Some(CardDefinition {
            kind: kind.into(),
            effect_id: "virtual".into(),
            auto_target: None,
            summon_count_group: None,
            minimum_level: 1,
            levels: BTreeMap::new(),
            parameters: BTreeMap::new(),
            display_name: kind.into(),
            quality: None,
            potential: None,
            category: "spell".into(),
            base_cost: cfg.test_stop_cost,
            target_mode: "point".into(),
            target_range: None,
            friendly_target_range: None,
            current_half_only: false,
            forbid_mounted: false,
            knockback_interruptible: true,
            max_cast_distance: None,
            preview_type: "path".into(),
            preview_radius: None,
            preview_width: None,
            windup: cfg.test_stop_windup,
            run_during_windup: Some(false),
            queue_during_windup: Some(false),
            stop_move: true,
            continue_move: false,
            allow_new_move: false,
            allow_special: false,
        }),
        "test_keep" => Some(CardDefinition {
            kind: kind.into(),
            effect_id: "virtual".into(),
            auto_target: None,
            summon_count_group: None,
            minimum_level: 1,
            levels: BTreeMap::new(),
            parameters: BTreeMap::new(),
            display_name: kind.into(),
            quality: None,
            potential: None,
            category: "spell".into(),
            base_cost: cfg.test_keep_cost,
            target_mode: "point".into(),
            target_range: None,
            friendly_target_range: None,
            current_half_only: false,
            forbid_mounted: false,
            knockback_interruptible: false,
            max_cast_distance: None,
            preview_type: "circle".into(),
            preview_radius: None,
            preview_width: None,
            windup: cfg.test_keep_windup,
            run_during_windup: Some(false),
            queue_during_windup: Some(false),
            stop_move: false,
            continue_move: true,
            allow_new_move: false,
            allow_special: false,
        }),
        _ => None,
    }
}

#[cfg(test)]
#[path = "player/tests/tests.rs"]
mod tests;
#[test]
fn seeded_deck_initialization_is_repeatable() {
    let mut config = BattleConfig::default();
    config.battle_seed = Some(42);
    let a = PlayerData::new(&config, 1);
    let b = PlayerData::new(&config, 1);
    assert_eq!(a.deck, b.deck);
}
