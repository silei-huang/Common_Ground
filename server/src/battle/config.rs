use super::*;

/// Parse JSON without losing duplicate fields before grouped-schema validation.
/// Direct serde struct deserialization previously rejected duplicate fields;
/// deserializing via `serde_json::Value` alone would silently keep the last one.
pub(super) struct UniqueConfigValue(serde_json::Value);
impl<'de> serde::Deserialize<'de> for UniqueConfigValue {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = UniqueConfigValue;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("JSON without duplicate object keys")
            }
            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(UniqueConfigValue(v.into()))
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(UniqueConfigValue(v.into()))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(UniqueConfigValue(v.into()))
            }
            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
                serde_json::Number::from_f64(v)
                    .map(|n| UniqueConfigValue(n.into()))
                    .ok_or_else(|| E::custom("non-finite number"))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(UniqueConfigValue(v.into()))
            }
            fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(UniqueConfigValue(v.into()))
            }
            fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueConfigValue(serde_json::Value::Null))
            }
            fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                self.visit_none()
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some(value) = seq.next_element::<UniqueConfigValue>()? {
                    values.push(value.0);
                }
                Ok(UniqueConfigValue(values.into()))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                use serde::de::Error;
                let mut values = serde_json::Map::new();
                while let Some((key, value)) = map.next_entry::<String, UniqueConfigValue>()? {
                    if values.insert(key.clone(), value.0).is_some() {
                        return Err(A::Error::custom(format!(
                            "duplicate configuration field: {key}"
                        )));
                    }
                }
                Ok(UniqueConfigValue(values.into()))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// Mode-specific geometry and timing. These are engineering candidates, not
/// final measurements of the original game.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DuoConfig {
    pub width: f64,
    pub height: f64,
    /// Slots alternate team A/B; positions are in positive world coordinates.
    pub spawn: [Point; 4],
    pub health_multiplier: f64,
    pub sudden_death_start: f64,
    pub rescue_seconds: f64,
    pub revive_protection_seconds: f64,
    /// Optional exact-level, per-attribute replacements for this mode.
    pub card_level_overrides: BTreeMap<String, BTreeMap<u32, BTreeMap<String, f64>>>,
}
impl Default for DuoConfig {
    fn default() -> Self {
        Self {
            width: 250.,
            height: 180.,
            spawn: [
                Point { x: 40., y: 50. },
                Point { x: 210., y: 50. },
                Point { x: 40., y: 120. },
                Point { x: 210., y: 120. },
            ],
            health_multiplier: 0.7,
            sudden_death_start: 240.,
            rescue_seconds: 4.,
            revive_protection_seconds: 4.,
            card_level_overrides: BTreeMap::new(),
        }
    }
}
impl DuoConfig {
    pub(super) fn valid(&self) -> bool {
        [
            self.width,
            self.height,
            self.health_multiplier,
            self.sudden_death_start,
            self.rescue_seconds,
            self.revive_protection_seconds,
        ]
        .iter()
        .all(|v| v.is_finite() && *v > 0.)
            && self.spawn.iter().enumerate().all(|(i, p)| {
                p.x.is_finite()
                    && p.y.is_finite()
                    && p.y >= 0.
                    && p.y <= self.height
                    && if i % 2 == 0 {
                        p.x >= 0. && p.x <= self.width / 2.
                    } else {
                        p.x >= self.width / 2. && p.x <= self.width
                    }
            })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BattleMode {
    Solo,
    Duo,
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SixCompanionCarrierEchoConfig {
    pub companion_health_multiplier: f64,
    pub cooldown_reduction: f64,
    pub max_extra_companions: u32,
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ResourceConverterEchoConfig {
    pub moves_per_snitch: u8,
    pub snitch_mana: f64,
    pub mana_per_move: f64,
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RedEchoConfig {
    pub spell_discount: f64,
    pub companion_cooldown_reduction: f64,
    pub damage_multiplier: f64,
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BondStrengthenerEchoConfig {
    pub connect_edge: f64,
    pub disconnect_center: f64,
    pub level_interval: f64,
    pub decay_interval: f64,
    pub solo_damage_per_level: f64,
    pub duo_damage_per_level: f64,
    pub wizard_attack_speed: f64,
    pub summon_attack_speed: f64,
    pub move_speed: f64,
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CardOrderStrengthenerEchoConfig {
    pub note_first_delay: f64,
    pub note_interval: f64,
    pub note_speed: f64,
    pub shadow_delay: f64,
    pub shadow_scale: f64,
    pub mana_radius: f64,
    pub mana_interval: f64,
    pub mana_amount: f64,
}
impl Default for CardOrderStrengthenerEchoConfig {
    fn default() -> Self {
        Self {
            note_first_delay: 0.1,
            note_interval: 0.4,
            note_speed: 80.,
            shadow_delay: 0.3,
            shadow_scale: 0.76,
            mana_radius: 25.,
            mana_interval: 1.,
            mana_amount: 2.,
        }
    }
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DarkCasterCommanderConfig {
    pub threshold: u32,
    pub decay_seconds: f64,
    pub first_delay: f64,
    pub spawn_interval: f64,
    pub radius_min: f64,
    pub radius_max: f64,
    pub start_limit: usize,
    pub cast_range: f64,
    pub break_range: f64,
    pub cast_cooldown: f64,
    /// Working growth factor for an eater's LinkedDamage below its first table entry.
    pub linked_damage_low_level_growth: f64,
    pub unit_radius: f64,
    pub unit_move_speed: f64,
    pub unit_attack_range: f64,
    pub unit_attack_period: f64,
    pub unit_attack_fixed: f64,
    pub unit_attack_windup: f64,
    pub unit_spawn_windup: f64,
    pub levels: BTreeMap<u32, DarkCasterCommanderLevel>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DarkCasterCommanderLevel {
    pub hp: f64,
    pub damage: f64,
}
impl Default for DarkCasterCommanderConfig {
    fn default() -> Self {
        Self {
            threshold: 124,
            decay_seconds: 10.,
            first_delay: 1.,
            spawn_interval: 2.,
            radius_min: 40.,
            radius_max: 65.,
            start_limit: 4,
            cast_range: 80.,
            break_range: 90.,
            cast_cooldown: 20.,
            linked_damage_low_level_growth: 1.07,
            unit_radius: 5.,
            unit_move_speed: 15.,
            unit_attack_range: 50.,
            unit_attack_period: 2.2,
            unit_attack_fixed: 0.1,
            unit_attack_windup: 0.45,
            unit_spawn_windup: 0.6,
            levels: BTreeMap::new(),
        }
    }
}
impl DarkCasterCommanderConfig {
    pub fn values_at(&self, level: u32) -> Option<DarkCasterCommanderLevel> {
        if let Some(v) = self.levels.get(&level) {
            return Some(v.clone());
        }
        let (&max, v) = self.levels.last_key_value()?;
        if level <= max {
            return None;
        }
        let factor = 1.07_f64.powf(f64::from(level - max));
        let hp = (v.hp * factor).round();
        let damage = (v.damage * factor).round();
        (hp.is_finite()
            && damage.is_finite()
            && hp <= 9_007_199_254_740_992.
            && damage <= 9_007_199_254_740_992.)
            .then_some(DarkCasterCommanderLevel { hp, damage })
    }
}
impl Default for BondStrengthenerEchoConfig {
    fn default() -> Self {
        Self {
            connect_edge: 40.,
            disconnect_center: 80.,
            level_interval: 1.5,
            decay_interval: 1.5,
            solo_damage_per_level: 0.09,
            duo_damage_per_level: 0.06,
            wizard_attack_speed: 1.4,
            summon_attack_speed: 1.8,
            move_speed: 1.2,
        }
    }
}
impl Default for RedEchoConfig {
    fn default() -> Self {
        Self {
            spell_discount: 1.,
            companion_cooldown_reduction: 0.5,
            damage_multiplier: 1.25,
        }
    }
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BigAnimalStrengthenerEchoConfig {
    pub speed_multiplier: f64,
    pub damage_threshold: f64,
    pub heal_fraction: f64,
    pub heal_interval: f64,
    pub heal_ticks: u8,
    pub charges: u8,
}
impl Default for BigAnimalStrengthenerEchoConfig {
    fn default() -> Self {
        Self {
            speed_multiplier: 1.5,
            damage_threshold: 0.5,
            heal_fraction: 0.07,
            heal_interval: 0.5,
            heal_ticks: 4,
            charges: 3,
        }
    }
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FiveCostAnimalStrengthenerEchoConfig {
    pub mana_per_piece: f64,
    pub max_stored_mana: f64,
    pub castle_seconds: f64,
    pub bishop_speed_multiplier: f64,
    pub bishop_flame_window: f64,
    pub bishop_followup_fraction: f64,
    pub knight_start_delay: f64,
    pub knight_speed: f64,
    pub knight_repeat_delay: f64,
    pub knight_radius: f64,
    pub knight_push_distance: f64,
    pub knight_push_duration: f64,
    pub levels: BTreeMap<u32, FiveCostAnimalStrengthenerLevelValues>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FiveCostAnimalStrengthenerLevelValues {
    pub knight: f64,
    pub bishop: f64,
    pub castle: f64,
}
impl Default for FiveCostAnimalStrengthenerEchoConfig {
    fn default() -> Self {
        Self {
            mana_per_piece: 5.,
            max_stored_mana: 20.,
            castle_seconds: 20.,
            bishop_speed_multiplier: 2.2,
            bishop_flame_window: 2.,
            bishop_followup_fraction: 0.1,
            knight_start_delay: 0.8,
            knight_speed: 150.,
            knight_repeat_delay: 2.,
            knight_radius: 19.,
            knight_push_distance: 7.,
            knight_push_duration: 0.4,
            levels: BTreeMap::new(),
        }
    }
}
impl FiveCostAnimalStrengthenerEchoConfig {
    pub fn values_at(&self, level: u32) -> Option<FiveCostAnimalStrengthenerLevelValues> {
        if level == 0 {
            return None;
        }
        if let Some(row) = self.levels.get(&level) {
            return Some(row.clone());
        }
        let (&low, first) = self.levels.first_key_value()?;
        let (&high, last) = self.levels.last_key_value()?;
        let (row, exponent) = if level < low {
            (first, f64::from(level) - f64::from(low))
        } else if level > high {
            (last, f64::from(level) - f64::from(high))
        } else {
            return None;
        };
        let factor = 1.07_f64.powf(exponent);
        let values = FiveCostAnimalStrengthenerLevelValues {
            knight: (row.knight * factor).round(),
            bishop: (row.bishop * factor).round(),
            castle: (row.castle * factor).round(),
        };
        [values.knight, values.bishop, values.castle]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
            .then_some(values)
    }
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TeleporterEchoConfig {
    pub move_range: f64,
    pub afterimage_radius: f64,
    pub afterimage_lifetime: f64,
    pub retaliation_speed: f64,
    pub retaliation_multiplier: f64,
    pub solo_extra_moves: u32,
    pub duo_extra_moves: u32,
    pub bonus_duration: f64,
    pub spell_multiplier: f64,
    pub partner_retaliation_multiplier: f64,
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NormalAttackStrikerEchoConfig {
    pub damage_multiplier: f64,
    pub range_bonus: f64,
    pub first_speed: f64,
    pub bounce_speed: f64,
    pub bounce_range: f64,
}
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HealerEchoConfig {
    pub heal_multiplier: f64,
    pub summon_multiplier: f64,
    pub bonus_per_layer: f64,
    pub attacks_per_layer: u64,
    pub max_layers: u64,
}
impl Default for HealerEchoConfig {
    fn default() -> Self {
        Self {
            heal_multiplier: 0.85,
            summon_multiplier: 1.75,
            bonus_per_layer: 0.1,
            attacks_per_layer: 50,
            max_layers: 5,
        }
    }
}
impl Default for NormalAttackStrikerEchoConfig {
    fn default() -> Self {
        Self {
            damage_multiplier: 1.57,
            range_bonus: 10.,
            first_speed: 200.,
            bounce_speed: 165.,
            bounce_range: 65.,
        }
    }
}
impl Default for TeleporterEchoConfig {
    fn default() -> Self {
        Self {
            move_range: 100.,
            afterimage_radius: 4.,
            afterimage_lifetime: 3.5,
            retaliation_speed: 350.,
            retaliation_multiplier: 1.26,
            solo_extra_moves: 3,
            duo_extra_moves: 8,
            bonus_duration: 1.,
            spell_multiplier: 1.07,
            partner_retaliation_multiplier: 1.6,
        }
    }
}
impl Default for ResourceConverterEchoConfig {
    fn default() -> Self {
        Self {
            moves_per_snitch: 4,
            snitch_mana: 1.,
            mana_per_move: 8.,
        }
    }
}
impl Default for SixCompanionCarrierEchoConfig {
    fn default() -> Self {
        Self {
            companion_health_multiplier: 0.95,
            cooldown_reduction: 12.,
            max_extra_companions: 3,
        }
    }
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BattleConfig {
    #[serde(default)]
    pub duo: DuoConfig,
    #[serde(skip)]
    pub(super) active_card_level_overrides: BTreeMap<String, BTreeMap<u32, BTreeMap<String, f64>>>,
    #[serde(skip)]
    pub(super) duo_active: bool,
    #[serde(default)]
    pub battle_seed: Option<u64>,
    pub sudden_death_start: f64,
    pub sudden_death_first: f64,
    pub sudden_death_interval: f64,
    pub sudden_death_initial_ratio: f64,
    pub sudden_death_ratio_step: f64,
    pub late_healing_enabled: bool,
    pub late_healing_start: f64,
    pub late_healing_multiplier: f64,
    pub width: f64,
    pub height: f64,
    pub player_hit_radius: f64,
    #[serde(default)]
    pub collision: crate::collision::Parameters,
    pub player_speed: f64,
    pub player_max_health: f64,
    pub player_attack_speed: f64,
    pub player_attack_damage: f64,
    pub player_attack_range: f64,
    pub player_attack_period: f64,
    pub player_attack_windup: f64,
    /// Fixed portion of the cycle; missing in older configurations means zero.
    #[serde(default)]
    pub player_attack_fixed: f64,
    pub test_projectile_speed: f64,
    pub test_projectile_intercept_radius: f64,
    pub test_projectile_spawn_offset: f64,
    pub test_projectile_damage: f64,
    pub player_projectile_lifetime: f64,
    pub player_projectile_unit_radius: f64,
    pub test_stop_cost: f64,
    pub test_keep_cost: f64,
    pub test_instant_cost: f64,
    pub test_stop_windup: f64,
    pub test_keep_windup: f64,
    pub test_card_level: u32,
    #[serde(default)]
    pub test_card_levels: BTreeMap<String, u32>,
    #[serde(default = "default_cast_queue_limit")]
    pub cast_queue_limit: usize,
    #[serde(default)]
    pub card_definitions: BTreeMap<String, player::CardDefinition>,
    pub test_deck: Vec<String>,
    pub test_companions: Vec<String>,
    pub mana_initial: f64,
    pub mana_min: f64,
    pub mana_max: f64,
    pub mana_regen_interval: f64,
    pub late_1v1_seconds: f64,
    pub late_2v2_seconds: f64,
    pub late_mana_multiplier: f64,
    pub move_cards_initial: u32,
    pub move_cards_min: u32,
    pub move_cards_max: u32,
    pub move_window: f64,
    pub move_regen_intervals: Vec<f64>,
    pub companion_initial_cooldown: f64,
    pub companion_next_cooldown: f64,
    #[serde(default)]
    pub six_companion_carrier: SixCompanionCarrierEchoConfig,
    #[serde(default)]
    pub resource_converter: ResourceConverterEchoConfig,
    #[serde(default)]
    pub teleporter: TeleporterEchoConfig,
    #[serde(default)]
    pub normal_attack_striker: NormalAttackStrikerEchoConfig,
    #[serde(default)]
    pub healer: HealerEchoConfig,
    #[serde(default)]
    pub five_cost_animal_strengthener: FiveCostAnimalStrengthenerEchoConfig,
    #[serde(default)]
    pub big_animal_strengthener: BigAnimalStrengthenerEchoConfig,
    #[serde(default)]
    pub three_colored: RedEchoConfig,
    #[serde(default)]
    pub bond_strengthener: BondStrengthenerEchoConfig,
    #[serde(default)]
    pub dark_caster_commander: DarkCasterCommanderConfig,
    #[serde(default)]
    pub card_order_strengthener: CardOrderStrengthenerEchoConfig,
}
fn default_cast_queue_limit() -> usize {
    32
}
impl Default for BattleConfig {
    fn default() -> Self {
        Self::parse_source(include_bytes!("../../config/battle.json"))
            .expect("valid default config")
    }
}
impl BattleConfig {
    pub(crate) fn parse_source(source: &[u8]) -> Result<Self, Box<dyn std::error::Error>> {
        let value: UniqueConfigValue = serde_json::from_slice(source)?;
        // Use the JSON deserializer for integer-keyed level tables.
        let normalized = serde_json::to_vec(&Self::normalize_groups(value.0)?)?;
        Ok(serde_json::from_slice(&normalized)?)
    }
    /// Accept both the original flat schema and optional semantic groups.
    /// Reject duplicates instead of silently choosing between conflicting values.
    pub(super) fn normalize_groups(
        mut value: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let root = value
            .as_object_mut()
            .ok_or("battle config must be an object")?;
        for (group, allowed) in [
            ("arena", &["width", "height"][..]),
            (
                "wizard",
                &[
                    "player_hit_radius",
                    "player_speed",
                    "player_max_health",
                    "player_attack_speed",
                    "player_attack_damage",
                    "player_attack_range",
                    "player_attack_period",
                    "player_attack_windup",
                    "player_attack_fixed",
                    "player_projectile_lifetime",
                    "player_projectile_unit_radius",
                ][..],
            ),
            (
                "resources",
                &[
                    "mana_initial",
                    "mana_min",
                    "mana_max",
                    "mana_regen_interval",
                    "late_1v1_seconds",
                    "late_2v2_seconds",
                    "late_mana_multiplier",
                    "move_cards_initial",
                    "move_cards_min",
                    "move_cards_max",
                    "move_window",
                    "move_regen_intervals",
                    "companion_initial_cooldown",
                    "companion_next_cooldown",
                ][..],
            ),
            (
                "rules",
                &[
                    "battle_seed",
                    "sudden_death_start",
                    "sudden_death_first",
                    "sudden_death_interval",
                    "sudden_death_initial_ratio",
                    "sudden_death_ratio_step",
                    "late_healing_enabled",
                    "late_healing_start",
                    "late_healing_multiplier",
                    "cast_queue_limit",
                ][..],
            ),
            (
                "echoes",
                &[
                    "six_companion_carrier",
                    "resource_converter",
                    "teleporter",
                    "normal_attack_striker",
                    "healer",
                    "five_cost_animal_strengthener",
                    "big_animal_strengthener",
                    "three_colored",
                    "bond_strengthener",
                    "dark_caster_commander",
                    "card_order_strengthener",
                ][..],
            ),
        ] {
            if let Some(fields) = root.remove(group) {
                let fields = fields
                    .as_object()
                    .ok_or_else(|| format!("{group} must be an object"))?;
                for (key, value) in fields {
                    if !allowed.contains(&key.as_str()) {
                        return Err(format!("unknown {group} configuration field: {key}"));
                    }
                    if root.insert(key.clone(), value.clone()).is_some() {
                        return Err(format!("duplicate battle configuration field: {key}"));
                    }
                }
            }
        }
        Ok(value)
    }
    pub(crate) fn is_duo(&self) -> bool {
        self.duo_active
    }
    pub(crate) fn card_level_overrides(
        &self,
        kind: &str,
        level: u32,
    ) -> Option<BTreeMap<String, f64>> {
        let levels = self.active_card_level_overrides.get(kind)?;
        if let Some(values) = levels.get(&level) {
            return Some(values.clone());
        }
        let last = *levels.last_key_value()?.0;
        let definition = self.card_definitions.get(kind)?;
        let base_last = definition.levels.last_key_value().map_or(last, |(&n, _)| n);
        if level <= last.max(base_last) {
            return None;
        }
        // Reuse the card's existing field-specific extrapolation rules; the
        // independent mode table, not the solo table, supplies each anchor.
        let mut definition = definition.clone();
        definition.levels = levels.clone();
        definition.effect_level_values(level)
    }
    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        Self::load_with_source().map(|(config, _)| config)
    }
    pub fn load_with_source() -> Result<(Self, Vec<u8>), Box<dyn std::error::Error>> {
        let path = std::env::var_os("CG_BATTLE_CONFIG")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                let cwd = std::path::PathBuf::from("server/config/battle.json");
                if cwd.exists() {
                    cwd
                } else if std::path::Path::new("config/battle.json").exists() {
                    "config/battle.json".into()
                } else {
                    std::env::current_exe()
                        .ok()
                        .and_then(|p| p.parent().map(|p| p.join("config/battle.json")))
                        .unwrap_or_else(|| "config/battle.json".into())
                }
            });
        let source = std::fs::read(path)?;
        let config = Self::parse_source(&source)?;
        if !config.duo.valid() {
            return Err("invalid duo mode configuration".into());
        }
        if ![
            config.sudden_death_start,
            config.sudden_death_first,
            config.sudden_death_interval,
            config.sudden_death_initial_ratio,
            config.sudden_death_ratio_step,
            config.late_healing_start,
            config.late_healing_multiplier,
        ]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0)
            || config.sudden_death_interval <= 0.0
            || config.sudden_death_first < config.sudden_death_start
        {
            return Err("invalid late battle configuration".into());
        }
        if ![
            config.width,
            config.height,
            config.player_speed,
            config.player_hit_radius,
            config.player_max_health,
            config.player_attack_speed,
            config.player_attack_damage,
            config.player_attack_range,
            config.player_attack_period,
            config.player_attack_windup,
            config.test_projectile_speed,
            config.player_projectile_lifetime,
        ]
        .iter()
        .all(|v| v.is_finite() && *v > 0.0)
        {
            return Err("battle config values must be finite and positive".into());
        }
        if !config.collision.separation_speed.is_finite()
            || config.collision.separation_speed < 0.0
            || !config.collision.moving_share.is_finite()
            || !(0.0..=1.0).contains(&config.collision.moving_share)
        {
            return Err("invalid collision configuration".into());
        }
        if ![
            config.collision.unit_radius,
            config.collision.wizard_radius,
            config.collision.spell_copier_radius,
            config.collision.resource_painter_radius,
        ]
        .iter()
        .all(|r| r.is_finite() && *r > 0.0)
            || !config.collision.wizard_placement_radius.is_finite()
            || config.collision.wizard_placement_radius < 0.0
        {
            return Err("invalid collision radii".into());
        }
        if config.player_attack_windup >= config.player_attack_period {
            return Err("attack windup must be shorter than attack period".into());
        }
        if !crate::attack::AttackTiming::cycle(
            config.player_attack_windup,
            config.player_attack_period,
            config.player_attack_fixed,
        )
        .valid()
        {
            return Err("invalid fixed attack cycle portion".into());
        }
        if ![
            config.test_projectile_intercept_radius,
            config.test_projectile_spawn_offset,
            config.test_projectile_damage,
            config.player_projectile_unit_radius,
            config.test_stop_cost,
            config.test_keep_cost,
            config.test_instant_cost,
            config.test_stop_windup,
            config.test_keep_windup,
        ]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0)
        {
            return Err("invalid test projectile configuration".into());
        }
        for (kind, definition) in &config.card_definitions {
            if definition
                .potential
                .as_deref()
                .is_some_and(|p| !matches!(p, "output" | "non_output" | "unknown"))
                || (definition.potential.is_some() && definition.category != "companion")
            {
                return Err(format!("card {kind}: invalid companion potential").into());
            }
            if !crate::auto_target::valid_definition(definition) {
                return Err(format!(
                    "card {kind}: unknown effect or missing automatic targeting strategy"
                )
                .into());
            }
        }
        if ![
            config.mana_initial,
            config.mana_min,
            config.mana_max,
            config.mana_regen_interval,
            config.late_1v1_seconds,
            config.late_2v2_seconds,
            config.late_mana_multiplier,
            config.move_window,
            config.companion_initial_cooldown,
            config.companion_next_cooldown,
        ]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0)
            || !config
                .six_companion_carrier
                .companion_health_multiplier
                .is_finite()
            || !(0.0..=1.0).contains(&config.six_companion_carrier.companion_health_multiplier)
            || config.six_companion_carrier.companion_health_multiplier == 0.
            || !config.six_companion_carrier.cooldown_reduction.is_finite()
            || config.six_companion_carrier.cooldown_reduction < 0.
            || config.resource_converter.moves_per_snitch == 0
            || !config.resource_converter.snitch_mana.is_finite()
            || config.resource_converter.snitch_mana < 0.
            || !config.resource_converter.mana_per_move.is_finite()
            || config.resource_converter.mana_per_move <= 0.
            || ![
                config.bond_strengthener.connect_edge,
                config.bond_strengthener.disconnect_center,
                config.bond_strengthener.level_interval,
                config.bond_strengthener.decay_interval,
                config.bond_strengthener.solo_damage_per_level,
                config.bond_strengthener.duo_damage_per_level,
                config.bond_strengthener.wizard_attack_speed,
                config.bond_strengthener.summon_attack_speed,
                config.bond_strengthener.move_speed,
            ]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
            || ![
                config.card_order_strengthener.note_first_delay,
                config.card_order_strengthener.note_interval,
                config.card_order_strengthener.note_speed,
                config.card_order_strengthener.shadow_delay,
                config.card_order_strengthener.shadow_scale,
                config.card_order_strengthener.mana_radius,
                config.card_order_strengthener.mana_interval,
                config.card_order_strengthener.mana_amount,
            ]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
            || config.dark_caster_commander.threshold == 0
            || ![
                config.dark_caster_commander.decay_seconds,
                config.dark_caster_commander.first_delay,
                config.dark_caster_commander.spawn_interval,
                config.dark_caster_commander.radius_min,
                config.dark_caster_commander.radius_max,
                config.dark_caster_commander.cast_range,
                config.dark_caster_commander.break_range,
                config.dark_caster_commander.cast_cooldown,
                config.dark_caster_commander.linked_damage_low_level_growth,
                config.dark_caster_commander.unit_radius,
                config.dark_caster_commander.unit_move_speed,
                config.dark_caster_commander.unit_attack_range,
                config.dark_caster_commander.unit_attack_period,
                config.dark_caster_commander.unit_attack_fixed,
                config.dark_caster_commander.unit_attack_windup,
                config.dark_caster_commander.unit_spawn_windup,
            ]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
            || config.dark_caster_commander.radius_min > config.dark_caster_commander.radius_max
            || config.dark_caster_commander.unit_attack_fixed
                > config.dark_caster_commander.unit_attack_period
            || config
                .dark_caster_commander
                .levels
                .values()
                .any(|v| !v.hp.is_finite() || v.hp <= 0. || !v.damage.is_finite() || v.damage <= 0.)
            || ![
                config.three_colored.spell_discount,
                config.three_colored.companion_cooldown_reduction,
            ]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.)
            || !config.three_colored.damage_multiplier.is_finite()
            || config.three_colored.damage_multiplier < 1.
            || ![
                config.big_animal_strengthener.speed_multiplier,
                config.big_animal_strengthener.damage_threshold,
                config.big_animal_strengthener.heal_fraction,
                config.big_animal_strengthener.heal_interval,
            ]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
            || config.big_animal_strengthener.heal_ticks == 0
            || config.big_animal_strengthener.charges == 0
            || !config
                .five_cost_animal_strengthener
                .mana_per_piece
                .is_finite()
            || config.five_cost_animal_strengthener.mana_per_piece <= 0.
            || !config
                .five_cost_animal_strengthener
                .max_stored_mana
                .is_finite()
            || config.five_cost_animal_strengthener.max_stored_mana < 0.
            || !config
                .five_cost_animal_strengthener
                .castle_seconds
                .is_finite()
            || config.five_cost_animal_strengthener.castle_seconds <= 0.
            || !config
                .five_cost_animal_strengthener
                .bishop_speed_multiplier
                .is_finite()
            || config.five_cost_animal_strengthener.bishop_speed_multiplier < 1.
            || !config
                .five_cost_animal_strengthener
                .bishop_flame_window
                .is_finite()
            || config.five_cost_animal_strengthener.bishop_flame_window <= 0.
            || !config
                .five_cost_animal_strengthener
                .bishop_followup_fraction
                .is_finite()
            || !(0. ..=1.).contains(
                &config
                    .five_cost_animal_strengthener
                    .bishop_followup_fraction,
            )
            || ![
                config.five_cost_animal_strengthener.knight_start_delay,
                config.five_cost_animal_strengthener.knight_speed,
                config.five_cost_animal_strengthener.knight_repeat_delay,
                config.five_cost_animal_strengthener.knight_radius,
                config.five_cost_animal_strengthener.knight_push_distance,
                config.five_cost_animal_strengthener.knight_push_duration,
            ]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
            || config
                .five_cost_animal_strengthener
                .levels
                .iter()
                .any(|(level, row)| {
                    *level == 0
                        || ![row.knight, row.bishop, row.castle]
                            .iter()
                            .all(|x| x.is_finite() && *x > 0.)
                })
            || ![
                config.teleporter.move_range,
                config.teleporter.afterimage_radius,
                config.teleporter.afterimage_lifetime,
                config.teleporter.retaliation_speed,
                config.teleporter.retaliation_multiplier,
                config.teleporter.bonus_duration,
                config.teleporter.spell_multiplier,
                config.teleporter.partner_retaliation_multiplier,
            ]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
            || ![
                config.normal_attack_striker.damage_multiplier,
                config.normal_attack_striker.first_speed,
                config.normal_attack_striker.bounce_speed,
                config.normal_attack_striker.bounce_range,
            ]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
            || !config.normal_attack_striker.range_bonus.is_finite()
            || config.normal_attack_striker.range_bonus < 0.
            || ![
                config.healer.heal_multiplier,
                config.healer.summon_multiplier,
            ]
            .iter()
            .all(|v| v.is_finite() && *v > 0.)
            || !config.healer.bonus_per_layer.is_finite()
            || config.healer.bonus_per_layer < 0.
            || config.healer.attacks_per_layer == 0
            || config.healer.max_layers == 0
            || config.mana_regen_interval <= 0.0
            || config.mana_min > config.mana_initial
            || config.mana_initial > config.mana_max
            || config.move_cards_min > config.move_cards_initial
            || config.move_cards_initial > config.move_cards_max
            || config
                .card_definitions
                .iter()
                .any(|(id, definition)| !definition.valid(id))
            || config.test_card_levels.values().any(|level| *level == 0)
            || config.cast_queue_limit == 0
            || config.cast_queue_limit > 1024
            || config.test_deck.len() > 90
            || config.test_companions.len() > 10
            || config.test_deck.iter().any(|kind| {
                player::definition(kind, &config)
                    .is_none_or(|d| !matches!(d.category.as_str(), "spell" | "summon"))
            })
            || config.test_companions.iter().any(|kind| {
                player::definition(kind, &config).is_none_or(|d| d.category != "companion")
            })
            || config.move_regen_intervals.is_empty()
            || !config
                .move_regen_intervals
                .iter()
                .all(|v| v.is_finite() && *v > 0.0)
        {
            return Err("invalid resource configuration".into());
        }
        Ok((config, source))
    }
    pub(super) fn battlefield_bounds(&self) -> Rect {
        Rect {
            min: Point { x: 0., y: 0. },
            max: Point {
                x: self.width,
                y: self.height,
            },
        }
    }
    pub(crate) fn movement_bounds(&self, team: Team) -> Rect {
        let mid = self.width / 2.0;
        let (left, right) = match team {
            Team::A => (0.0, mid),
            Team::B => (mid, self.width),
        };
        Rect {
            min: Point { x: left, y: 0.0 },
            max: Point {
                x: right,
                y: self.height,
            },
        }
    }
}
