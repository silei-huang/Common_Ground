//! Temporary aggregation rules; registrations are owned by the effect State.
use crate::battle::StateId;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BaseAttributes {
    pub max_health: f64,
    pub move_speed: f64,
    pub attack_speed: f64,
    pub attack_damage: f64,
    pub attack_range: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modifier {
    SuddenDeathImmune,
    PreventLethal,
    BlockMove,
    BlockCast,
    BlockAttack,
    BlockRescue,
    /// Freeze restrictions are typed separately from unrelated control.
    FrozenMove,
    FrozenCast,
    FrozenAttack,
    FrozenRescue,
    ColdImmune,
    /// Added once to a player's primary basic-attack projectile.
    PrimaryAttackBonus(f64),
    /// Control-owned forced attack target; independent of movement and cast locks.
    ForcedAttackTarget(StateId),
    /// Consumed once by qualifying damage; other modifiers from the same
    /// control source are removed with it.
    BreakableVulnerability {
        group: &'static str,
        cap: f64,
        bonus_multiplier: f64,
        bonus_scale: f64,
        remove_source_on_hit: bool,
    },
    /// Reverse point-targeted player input around the current caster position.
    ReverseTargets,
    ControlImmune,
    Invisible,
    MistInvisible,
    Mounted,
    MoveSpeed(f64),
    /// Effect implementations choose a stable group shared by equivalent effects.
    /// Registrations still belong to their individual source States.
    GroupedMoveSpeed {
        /// (effect identity, scope): use scope 0 to share across casters,
        /// or a stable caller-selected owner identity for per-caster groups.
        group: (&'static str, u64),
        multiplier: f64,
    },
    /// Per-source factor: 1.4 represents a +40% contribution. Distinct
    /// registrations add their deviations from 1 rather than multiplying.
    AttackSpeed(f64),
    /// Additive outgoing damage contribution; 1.09 means +9%.
    DamageDealt(f64),
    /// Equivalent effects refresh rather than stack with one another.
    GroupedAttackSpeed {
        group: &'static str,
        multiplier: f64,
    },
    /// Physical collision size; independent from the hit radius.
    CollisionScale {
        group: &'static str,
        multiplier: f64,
    },
    CostRegen(f64),
    DamageTaken(f64),
    HealingTaken(f64),
    GroupedHealingTaken {
        group: &'static str,
        multiplier: f64,
    },
    LightningHealingTaken(f64),
}
impl Modifier {
    pub fn valid(self) -> bool {
        match self {
            Self::BreakableVulnerability {
                group,
                cap,
                bonus_multiplier,
                bonus_scale,
                ..
            } => {
                !group.is_empty()
                    && cap.is_finite()
                    && cap >= 0.
                    && bonus_multiplier.is_finite()
                    && bonus_multiplier >= 0.
                    && bonus_scale.is_finite()
                    && bonus_scale >= 0.
            }
            Self::GroupedHealingTaken { group, multiplier } => {
                !group.is_empty() && multiplier.is_finite() && (0.0..=1.0).contains(&multiplier)
            }
            Self::GroupedAttackSpeed { group, multiplier }
            | Self::CollisionScale { group, multiplier } => {
                !group.is_empty() && multiplier.is_finite() && multiplier >= 1.0
            }
            Self::GroupedMoveSpeed { group, multiplier } => {
                !group.0.is_empty() && multiplier.is_finite() && multiplier >= 0.0
            }
            Self::MoveSpeed(v)
            | Self::AttackSpeed(v)
            | Self::DamageDealt(v)
            | Self::PrimaryAttackBonus(v)
            | Self::CostRegen(v)
            | Self::DamageTaken(v)
            | Self::HealingTaken(v) => v.is_finite() && v >= 0.0,
            Self::LightningHealingTaken(v) => v.is_finite() && (0.0..=1.0).contains(&v),
            _ => true,
        }
    }
}
#[derive(Clone, Copy, Debug)]
struct Registered {
    value: Modifier,
    control: bool,
}
#[derive(Default)]
pub struct Modifiers {
    entries: BTreeMap<(StateId, u32), Registered>,
    shields: BTreeMap<StateId, Shield>,
    mist_reveal_remaining: f64,
    linked_damage_stacks: u8,
    pub(crate) crystal_groups: Vec<crate::cards::crystal_ball::CrystalGroup>,
    pub(crate) bird_flocks: BTreeMap<StateId, (u8, f64)>,
    pub(crate) five_cost_animal_strengthener_bishops: std::collections::VecDeque<(f64, u8, f64)>,
}
#[derive(Clone, Copy, Debug)]
struct Shield {
    initial: f64,
    decay_percent: u32,
    absorbed: f64,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct EffectiveAttributes {
    #[serde(skip_serializing)]
    pub sudden_death_immune: bool,
    #[serde(skip_serializing)]
    pub prevent_lethal: bool,
    pub block_move: bool,
    pub block_cast: bool,
    pub block_attack: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse_targets: bool,
    #[serde(skip_serializing)]
    pub block_rescue: bool,
    #[serde(skip_serializing)]
    pub cold_immune: bool,
    #[serde(skip_serializing)]
    pub primary_attack_bonus: f64,
    pub control_immune: bool,
    pub invisible: bool,
    pub mounted: bool,
    pub move_speed_multiplier: f64,
    pub attack_speed_multiplier: f64,
    #[serde(skip_serializing)]
    pub damage_dealt_multiplier: f64,
    pub cost_regen_multiplier: f64,
    pub damage_taken_multiplier: f64,
    pub healing_taken_multiplier: f64,
}
impl Default for EffectiveAttributes {
    fn default() -> Self {
        Self {
            sudden_death_immune: false,
            prevent_lethal: false,
            block_move: false,
            block_cast: false,
            block_attack: false,
            reverse_targets: false,
            block_rescue: false,
            cold_immune: false,
            primary_attack_bonus: 0.,
            control_immune: false,
            invisible: false,
            mounted: false,
            move_speed_multiplier: 1.0,
            attack_speed_multiplier: 1.0,
            damage_dealt_multiplier: 1.0,
            cost_regen_multiplier: 1.0,
            damage_taken_multiplier: 1.0,
            healing_taken_multiplier: 1.0,
        }
    }
}
impl Modifiers {
    pub(crate) fn five_cost_animal_strengthener_bishop_bonus(&self) -> Option<f64> {
        self.five_cost_animal_strengthener_bishops.front().map(|v| v.0)
    }
    pub(crate) fn consume_five_cost_animal_strengthener_bishop(&mut self) {
        if let Some(front) = self.five_cost_animal_strengthener_bishops.front_mut() {
            front.1 = front.1.saturating_sub(1);
            if front.1 == 0 {
                self.five_cost_animal_strengthener_bishops.pop_front();
            }
        }
    }
    pub(crate) fn consume_bird_guard(&mut self) -> Option<f64> {
        let (_, (count, reduction)) = self
            .bird_flocks
            .iter_mut()
            .find(|(_, (count, _))| *count > 0)?;
        *count -= 1;
        Some(1. - *reduction)
    }
    pub(crate) fn has_any_control(&self) -> bool {
        self.entries.values().any(|entry| entry.control)
    }
    pub(crate) fn linked_damage_stacks(&self) -> u8 {
        self.linked_damage_stacks
    }
    pub(crate) fn increment_linked_damage_stacks(&mut self) {
        self.linked_damage_stacks = self.linked_damage_stacks.saturating_add(1).min(4);
    }
    #[cfg(test)]
    pub(crate) fn has_breakable_vulnerability(&self) -> bool {
        self.entries
            .values()
            .any(|entry| matches!(entry.value, Modifier::BreakableVulnerability { .. }))
    }
    pub(crate) fn has_breakable_vulnerability_group(&self, group: &str) -> bool {
        self.entries.values().any(|entry| {
            matches!(entry.value,
            Modifier::BreakableVulnerability { group: existing, .. } if existing == group)
        })
    }
    pub(crate) fn consume_breakable_vulnerability(&mut self) -> Option<(f64, f64, f64)> {
        let (key, cap, multiplier, scale, remove_source) =
            self.entries
                .iter()
                .find_map(|(&key, entry)| match entry.value {
                    Modifier::BreakableVulnerability {
                        cap,
                        bonus_multiplier,
                        bonus_scale,
                        remove_source_on_hit,
                        ..
                    } => Some((
                        key,
                        cap,
                        bonus_multiplier,
                        bonus_scale,
                        remove_source_on_hit,
                    )),
                    _ => None,
                })?;
        if remove_source {
            self.remove_source(key.0);
        } else {
            self.entries.remove(&key);
        }
        Some((cap, multiplier, scale))
    }
    pub(crate) fn forced_attack_target(&self) -> Option<StateId> {
        self.entries.values().find_map(|entry| match entry.value {
            Modifier::ForcedAttackTarget(target) => Some(target),
            _ => None,
        })
    }
    pub(crate) fn forced_attack_targets(&self) -> impl Iterator<Item = StateId> + '_ {
        self.entries.values().filter_map(|entry| match entry.value {
            Modifier::ForcedAttackTarget(target) => Some(target),
            _ => None,
        })
    }
    pub(crate) fn collision_scale(&self) -> f64 {
        let mut groups: BTreeMap<&str, f64> = BTreeMap::new();
        for entry in self.entries.values() {
            if let Modifier::CollisionScale { group, multiplier } = entry.value {
                groups
                    .entry(group)
                    .and_modify(|v| *v = v.max(multiplier))
                    .or_insert(multiplier);
            }
        }
        groups
            .into_values()
            .fold(1., |product, value| (product * value).min(1_000_000.))
    }
    pub(crate) fn reveal_mist(&mut self, duration: f64) {
        if duration.is_finite() && duration >= 0. {
            self.mist_reveal_remaining = duration;
        }
    }
    pub(crate) fn advance_mist_reveal(&mut self, dt: f64) {
        if dt.is_finite() && dt > 0. {
            self.mist_reveal_remaining = (self.mist_reveal_remaining - dt).max(0.);
        }
    }
    pub(crate) fn grant_shield(&mut self, source: StateId, amount: f64) {
        if amount.is_finite() && amount > 0. {
            self.shields.insert(
                source,
                Shield {
                    initial: amount,
                    decay_percent: 0,
                    absorbed: 0.,
                },
            );
        }
    }
    pub(crate) fn decay_shield(&mut self, source: StateId, percent: u32) {
        if let Some(shield) = self.shields.get_mut(&source) {
            shield.decay_percent = percent.min(100);
        }
    }
    pub fn shield_total(&self) -> f64 {
        self.shields
            .values()
            .map(|s| {
                ((s.initial * (100 - s.decay_percent) as f64 / 100.).floor() - s.absorbed).max(0.)
            })
            .sum()
    }
    pub(crate) fn absorb_damage(&mut self, amount: f64) -> f64 {
        let mut remaining = amount;
        for s in self.shields.values_mut() {
            let capacity =
                ((s.initial * (100 - s.decay_percent) as f64 / 100.).floor() - s.absorbed).max(0.);
            let taken = remaining.min(capacity);
            s.absorbed += taken;
            remaining -= taken;
            if remaining <= 0. {
                break;
            }
        }
        remaining
    }
    pub(crate) fn lightning_healing_active(&self) -> bool {
        self.entries
            .values()
            .any(|entry| matches!(entry.value, Modifier::LightningHealingTaken(_)))
    }
    pub(crate) fn cleanse_mobility(&mut self) {
        self.entries.retain(|_, entry| {
            !matches!(entry.value, Modifier::BlockMove if entry.control)
                && !matches!(entry.value, Modifier::FrozenMove if entry.control)
                && !matches!(entry.value, Modifier::MoveSpeed(v) if v < 1.0)
                && !matches!(entry.value, Modifier::GroupedMoveSpeed { multiplier, .. } if multiplier < 1.0)
        });
    }
    pub(crate) fn cleanse_cold(&mut self) {
        self.entries.retain(|_, entry| !matches!(entry.value,
            Modifier::FrozenMove | Modifier::FrozenCast | Modifier::FrozenAttack | Modifier::FrozenRescue)
            && !matches!(entry.value, Modifier::MoveSpeed(v) if v < 1.)
            && !matches!(entry.value, Modifier::GroupedMoveSpeed { multiplier, .. } if multiplier < 1.));
    }
    pub(crate) fn cold_immune(&self) -> bool {
        self.entries
            .values()
            .any(|entry| matches!(entry.value, Modifier::ColdImmune))
    }
    pub fn effective(&self) -> EffectiveAttributes {
        let mut e = EffectiveAttributes::default();
        e.cold_immune = self.cold_immune();
        let mut damage: Option<f64> = None;
        let mut lightning_healing: Option<f64> = None;
        let mut move_speed = Vec::new();
        let mut speed_groups: BTreeMap<(&str, u64), f64> = BTreeMap::new();
        let mut attack_speed = Vec::new();
        let mut outgoing_damage = Vec::new();
        if let Some((_, _, multiplier)) = self.five_cost_animal_strengthener_bishops.front() {
            attack_speed.push(*multiplier);
        }
        let mut attack_groups: BTreeMap<&str, f64> = BTreeMap::new();
        let mut cost_regen = Vec::new();
        let mut healing = Vec::new();
        let mut healing_groups: BTreeMap<&str, f64> = BTreeMap::new();
        for entry in self.entries.values() {
            match entry.value {
                Modifier::SuddenDeathImmune => e.sudden_death_immune = true,
                Modifier::PreventLethal => e.prevent_lethal = true,
                Modifier::BlockMove => e.block_move = true,
                Modifier::BlockCast => e.block_cast = true,
                Modifier::BlockAttack => e.block_attack = true,
                Modifier::BlockRescue => e.block_rescue = true,
                Modifier::FrozenMove if !e.cold_immune => e.block_move = true,
                Modifier::FrozenCast if !e.cold_immune => e.block_cast = true,
                Modifier::FrozenAttack if !e.cold_immune => e.block_attack = true,
                Modifier::FrozenRescue if !e.cold_immune => e.block_rescue = true,
                Modifier::FrozenMove
                | Modifier::FrozenCast
                | Modifier::FrozenAttack
                | Modifier::FrozenRescue
                | Modifier::ColdImmune => {}
                Modifier::PrimaryAttackBonus(v) => e.primary_attack_bonus = v,
                Modifier::ForcedAttackTarget(_) => {}
                Modifier::BreakableVulnerability { .. } => {}
                Modifier::ReverseTargets => e.reverse_targets = true,
                Modifier::ControlImmune => e.control_immune = true,
                Modifier::Invisible => e.invisible = true,
                Modifier::MistInvisible if self.mist_reveal_remaining <= 1e-9 => e.invisible = true,
                Modifier::MistInvisible => {}
                Modifier::Mounted => e.mounted = true,
                Modifier::MoveSpeed(v) if !e.cold_immune || v >= 1. => move_speed.push(v),
                Modifier::MoveSpeed(_) => {}
                Modifier::GroupedMoveSpeed { group, multiplier } => {
                    if e.cold_immune && multiplier < 1. {
                        continue;
                    }
                    speed_groups
                        .entry(group)
                        .and_modify(|current| {
                            if multiplier < 1.0 || *current < 1.0 {
                                *current = current.min(multiplier);
                            } else {
                                *current = current.max(multiplier);
                            }
                        })
                        .or_insert(multiplier);
                }
                Modifier::AttackSpeed(v) => attack_speed.push(v),
                Modifier::DamageDealt(v) => outgoing_damage.push(v),
                Modifier::GroupedAttackSpeed { group, multiplier } => {
                    attack_groups
                        .entry(group)
                        .and_modify(|v| *v = v.max(multiplier))
                        .or_insert(multiplier);
                }
                Modifier::CollisionScale { .. } => {}
                Modifier::CostRegen(v) => cost_regen.push(v),
                Modifier::HealingTaken(v) => healing.push(v),
                Modifier::GroupedHealingTaken { group, multiplier } => {
                    healing_groups
                        .entry(group)
                        .and_modify(|v| *v = v.min(multiplier))
                        .or_insert(multiplier);
                }
                Modifier::LightningHealingTaken(v) => {
                    lightning_healing = Some(lightning_healing.map_or(v, |current| current.min(v)))
                }
                Modifier::DamageTaken(v) => {
                    damage = Some(damage.map_or(v, |current| current.min(v)))
                }
            }
        }
        let product = |mut values: Vec<f64>| {
            values.sort_by(f64::total_cmp);
            values.into_iter().product::<f64>()
        };
        move_speed.extend(speed_groups.into_values());
        move_speed.sort_by(f64::total_cmp);
        e.move_speed_multiplier = move_speed.into_iter().fold(1.0_f64, |a, b| {
            let value = a * b;
            if value.is_finite() {
                value
            } else {
                f64::MAX
            }
        });
        attack_speed.extend(attack_groups.into_values());
        attack_speed.sort_by(f64::total_cmp);
        let sum = attack_speed.into_iter().fold(1.0_f64, |a, factor| {
            let value = a + (factor - 1.0);
            if value.is_finite() {
                value
            } else if value.is_sign_negative() {
                -f64::MAX
            } else {
                f64::MAX
            }
        });
        // Zero pauses variable attack progress. This is a numerical safeguard,
        // not a claim about the original game's minimum attack rate.
        e.attack_speed_multiplier = sum.max(0.0);
        outgoing_damage.sort_by(f64::total_cmp);
        e.damage_dealt_multiplier = outgoing_damage
            .into_iter()
            .fold(1.0_f64, |sum, factor| (sum + factor - 1.0).min(f64::MAX))
            .max(0.0);
        e.cost_regen_multiplier = product(cost_regen);
        healing.extend(healing_groups.into_values());
        healing.extend(lightning_healing);
        let reduction: f64 = healing.iter().filter(|&&v| v < 1.).map(|&v| 1. - v).sum();
        e.healing_taken_multiplier =
            (1. - reduction).max(0.) * product(healing.into_iter().filter(|&v| v >= 1.).collect());
        e.damage_taken_multiplier = damage.unwrap_or(1.0);
        e
    }
    pub(crate) fn register(&mut self, source: StateId, id: u32, value: Modifier, control: bool) {
        let effective = self.effective();
        let existing = self.has_control(source, id);
        self.register_with_immunity(
            source,
            id,
            value,
            control,
            effective.control_immune,
            effective.cold_immune,
            existing,
        );
    }
    pub(crate) fn register_with_immunity(
        &mut self,
        source: StateId,
        id: u32,
        value: Modifier,
        control: bool,
        immune: bool,
        cold_immune: bool,
        existing_control: bool,
    ) {
        if !value.valid() {
            return;
        }
        if cold_immune
            && (matches!(
                value,
                Modifier::FrozenMove
                    | Modifier::FrozenCast
                    | Modifier::FrozenAttack
                    | Modifier::FrozenRescue
            ) || matches!(value, Modifier::MoveSpeed(v) if v < 1.)
                || matches!(value, Modifier::GroupedMoveSpeed { multiplier, .. } if multiplier < 1.))
        {
            return;
        }
        let key = (source, id);
        // Mixed acceleration/deceleration in one group has no defined policy.
        // Neutral 1.0 may coexist with either. Reject conflicting registrations.
        if let Modifier::GroupedMoveSpeed { group, multiplier } = value {
            if self.entries.iter().any(|(other_key, entry)| {
                *other_key != key
                    && matches!(entry.value,
                    Modifier::GroupedMoveSpeed { group: other, multiplier: v }
                    if other == group && ((v < 1.0 && multiplier > 1.0)
                        || (v > 1.0 && multiplier < 1.0)))
            }) {
                return;
            }
        }
        if control && !existing_control && immune {
            return;
        }
        self.entries.insert(key, Registered { value, control });
    }
    pub(crate) fn has_control(&self, source: StateId, id: u32) -> bool {
        self.entries.get(&(source, id)).is_some_and(|m| m.control)
    }
    pub(crate) fn remove(&mut self, source: StateId, id: u32) {
        self.entries.remove(&(source, id));
    }
    pub(crate) fn remove_source(&mut self, source: StateId) {
        self.entries.retain(|(owner, _), _| *owner != source);
        self.bird_flocks.remove(&source);
        self.shields.remove(&source);
    }
}

/// Effective ordinary movement speed; finite saturation is an engineering
/// safeguard for malformed extreme inputs, not a gameplay speed limit.
pub fn effective_move_speed(base: f64, multiplier: f64) -> f64 {
    if !base.is_finite() || base < 0.0 || !multiplier.is_finite() || multiplier < 0.0 {
        return 0.0;
    }
    let speed = base * multiplier;
    if speed.is_finite() {
        speed
    } else {
        f64::MAX
    }
}

#[cfg(test)]
#[path = "attributes/tests/order_tests.rs"]
mod order_tests;
