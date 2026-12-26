//! Player-specific ordinary attack policy; no assumptions about other Units.
use crate::battle::{BattleConfig, BattleView, Grade, PlayerState, StateId};
use crate::projectile::Projectile;

#[derive(Clone, Debug, Default)]
pub struct PlayerAttack {
    pub target: Option<StateId>,
    pub phase: AttackPhase,
    pub normal_attack_striker_commits: u64,
    pub healer_commits: u64,
}
pub fn player_damage(player: &PlayerState, config: &BattleConfig) -> f64 {
    if player.data.echo.as_deref() == Some("normal_attack_striker") {
        (player.unit.base.attack_damage * config.normal_attack_striker.damage_multiplier).round()
    } else {
        player.unit.base.attack_damage
    }
}
#[derive(Clone, Debug)]
pub enum AttackPhase<T = StateId> {
    Ready,
    Windup {
        target: T,
        remaining: f64,
    },
    FixedWindup {
        target: T,
        remaining: f64,
        variable_remaining: f64,
    },
    Cooldown {
        remaining: f64,
    },
    /// Fixed wall-clock recovery, followed by variable recovery progress.
    FixedCooldown {
        remaining: f64,
        variable_remaining: f64,
    },
}
impl<T> Default for AttackPhase<T> {
    fn default() -> Self {
        Self::Ready
    }
}

/// Effect policy, selected by the attacker; the timer does not implement
/// projectile, area or direct-damage mechanics itself.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AttackTarget {
    Tracking(StateId),
    FixedPosition(crate::geometry::Point),
    Direct(StateId),
}

/// Attack phases in base-rate seconds. Windup counts towards the variable
/// portion of the complete cycle; projectile flight is independent.
#[derive(Clone, Copy, Debug)]
pub struct AttackTiming {
    pub fixed_windup: f64,
    pub windup: f64,
    pub fixed_recovery: f64,
    pub variable_recovery: f64,
}
impl AttackTiming {
    /// Fixed cycle time is scheduled after commit without assigning animation semantics.
    pub fn cycle(windup: f64, period: f64, fixed: f64) -> Self {
        let raw = period - windup - fixed;
        let tolerance =
            8.0 * f64::EPSILON * period.abs().max(windup.abs()).max(fixed.abs()).max(1.0);
        Self {
            fixed_windup: 0.0,
            windup,
            fixed_recovery: fixed,
            variable_recovery: if raw < 0.0 && raw >= -tolerance {
                0.0
            } else {
                raw
            },
        }
    }
    pub fn valid(self) -> bool {
        [
            self.fixed_windup,
            self.windup,
            self.fixed_recovery,
            self.variable_recovery,
        ]
        .into_iter()
        .all(|v| v.is_finite() && v >= 0.0)
    }
}
/// Numeric guard only; does not define an original-game attack-speed cap.
const MAX_ENGINE_RATE: f64 = 1_000_000.0;

pub fn effective_attack_rate(base: f64, multiplier: f64) -> f64 {
    if !base.is_finite() || base < 0.0 || !multiplier.is_finite() || multiplier < 0.0 {
        return 0.0;
    }
    if base == 0.0 || multiplier == 0.0 {
        return 0.0;
    }
    if base > MAX_ENGINE_RATE / multiplier {
        MAX_ENGINE_RATE
    } else {
        base * multiplier
    }
}

/// Optional local floor quantization, never applied to the Battle clock.
/// Values within eight floating-point ulps of an integer grid line snap to it.
#[allow(dead_code)]
pub fn floor_local_quantum(duration: f64, quantum: f64) -> Option<f64> {
    if !duration.is_finite() || duration < 0.0 || !quantum.is_finite() || quantum <= 0.0 {
        return None;
    }
    let units = duration / quantum;
    if !units.is_finite() || units > (1_u64 << 53) as f64 {
        return None;
    }
    let nearest = units.round();
    let whole = if (units - nearest).abs() <= 8.0 * f64::EPSILON * units.max(1.0) {
        nearest
    } else {
        units.floor()
    };
    let result = whole * quantum;
    result.is_finite().then_some(result)
}

fn valid(player: &PlayerState, id: StateId, view: &BattleView<'_>) -> bool {
    let bonus = if player.data.echo.as_deref() == Some("normal_attack_striker") {
        view.config().normal_attack_striker.range_bonus
    } else {
        0.
    };
    let Some(state) = view.get(id) else {
        return false;
    };
    let Some(unit) = state.combat_target() else {
        return state.auxiliary_target().is_some_and(|target| {
            target.team != player.unit.team
                && !state.is_dead()
                && state.can_be_auto_target()
                && !view.protected_from(id, player.unit.team, player.unit.dynamic.position)
                && (!player.unit.modifiers.crystal_groups.is_empty()
                    || player.unit.dynamic.position.distance(target.position)
                        <= player.unit.base.attack_range + bonus + target.radius)
        });
    };
    unit.team != player.unit.team
        && !state.is_dead()
        && unit.dynamic.health > 0.0
        && state.can_be_auto_target()
        && !view.protected_from(id, player.unit.team, player.unit.dynamic.position)
        && !unit.effective().invisible
        && (!player.unit.modifiers.crystal_groups.is_empty()
            || player.unit.dynamic.position.distance(unit.dynamic.position)
                <= player.unit.base.attack_range + bonus + unit.hit_radius)
}
fn select(player: &PlayerState, view: &BattleView<'_>) -> Option<StateId> {
    if !player.unit.modifiers.crystal_groups.is_empty() {
        return crate::cards::crystal_ball::preferred_target(view, &player.unit);
    }
    view.iter()
        .filter(|(id, _)| valid(player, *id, view))
        .map(|(id, s)| {
            (
                id,
                player.unit.dynamic.position.distance(s.position().unwrap()),
            )
        })
        .min_by(|(a, da), (b, db)| da.total_cmp(db).then(a.cmp(b)))
        .map(|v| v.0)
}
pub fn healer_heal_valid(
    player: &PlayerState,
    source: StateId,
    id: StateId,
    view: &BattleView<'_>,
) -> bool {
    healer_unit_heal_valid(&player.unit, source, player.player_id, id, view)
}
pub(crate) fn healer_unit_heal_valid(
    caster: &crate::battle::Unit,
    source: StateId,
    owner: usize,
    id: StateId,
    view: &BattleView<'_>,
) -> bool {
    let Some(state) = view.get(id) else {
        return false;
    };
    let Some(unit) = state.unit() else {
        return false;
    };
    id != source
        && !state.is_dead()
        && state.can_be_auto_target()
        && unit.team == caster.team
        && unit.dynamic.health > 0.
        && unit.dynamic.health < unit.base.max_health
        && state.player_identity() != Some(owner)
        && !(unit.kind == crate::battle::UnitKind::Clone
            && state.effect_context().is_some_and(|c| c.owner == owner))
        && caster.dynamic.position.distance(unit.dynamic.position)
            <= caster.base.attack_range + unit.hit_radius
}
pub(crate) fn select_healer_unit_ally(
    caster: &crate::battle::Unit,
    source: StateId,
    owner: usize,
    view: &BattleView<'_>,
) -> Option<StateId> {
    view.iter()
        .filter(|(id, _)| healer_unit_heal_valid(caster, source, owner, *id, view))
        .map(|(id, s)| (id, caster.dynamic.position.distance(s.position().unwrap())))
        .min_by(|(a, da), (b, db)| da.total_cmp(db).then(a.cmp(b)))
        .map(|x| x.0)
}
fn select_healer_ally(
    player: &PlayerState,
    source: StateId,
    view: &BattleView<'_>,
) -> Option<StateId> {
    select_healer_unit_ally(&player.unit, source, player.player_id, view)
}
/// Computes next state and optional spawn using only the Grade-start view.
pub fn advance(
    player: &PlayerState,
    id: StateId,
    view: &BattleView<'_>,
    config: &BattleConfig,
) -> (PlayerAttack, Option<Projectile>) {
    let mut next = player.attack.clone();
    if let Some(target) = crate::targeting::nearest_forced_target(
        &player.unit.modifiers,
        view,
        player.unit.dynamic.position,
    ) {
        next.target = valid(player, target, view).then_some(target);
    } else if player.data.echo.as_deref() == Some("healer")
        && player.unit.modifiers.crystal_groups.is_empty()
    {
        let ally = next
            .target
            .filter(|target| healer_heal_valid(player, id, *target, view))
            .or_else(|| select_healer_ally(player, id, view));
        if ally.is_some() {
            next.target = ally;
        } else if !next
            .target
            .is_some_and(|target| valid(player, target, view))
        {
            next.target = select(player, view);
        }
    } else if !player.unit.modifiers.crystal_groups.is_empty()
        || !next.target.is_some_and(|t| valid(player, t, view))
    {
        next.target = select(player, view);
    }
    let blocked = player.data.casting.is_some()
        || player.data.soft_action_remaining > 1e-9
        || player.unit.effective().block_attack
        || player.rescue_target.is_some();
    let (phase, fired) = advance_timing_configured(
        next.phase,
        next.target,
        blocked,
        effective_attack_rate(
            player.unit.base.attack_speed,
            player.unit.effective().attack_speed_multiplier,
        ),
        view.dt,
        AttackTiming::cycle(
            config.player_attack_windup,
            config.player_attack_period,
            config.player_attack_fixed,
        ),
    );
    next.phase = phase;
    let Some(target) = fired else {
        return (next, None);
    };
    let Some(target_pos) = view.get(target).and_then(|s| s.position()) else {
        return (next, None);
    };
    if player.data.echo.as_deref() == Some("normal_attack_striker") {
        next.normal_attack_striker_commits = next.normal_attack_striker_commits.saturating_add(1);
    }
    if player.data.echo.as_deref() == Some("healer") {
        next.healer_commits = next.healer_commits.saturating_add(1);
    }
    let mut shot = Projectile::tracking_with_damage(
        config,
        player.unit.dynamic.position,
        target_pos,
        target,
        player.unit.team,
        Some(id),
        config.player_projectile_lifetime,
        Grade(2),
        player_damage(player, config),
        config.player_projectile_unit_radius,
    );
    shot.primary_attack = true;
    shot.visual = if player.unit.team == crate::battle::Team::A {
        "normal_blue"
    } else {
        "normal_orange"
    };
    (next, Some(shot))
}

/// Advance using one Grade-start rate. The caller owns eligibility and target
/// policy; each invocation emits at most one irreversible commit.
pub fn advance_timing_configured<T: Copy + PartialEq>(
    mut phase: AttackPhase<T>,
    target: Option<T>,
    blocked: bool,
    speed: f64,
    dt: f64,
    timing: AttackTiming,
) -> (AttackPhase<T>, Option<T>) {
    if !timing.valid() || !dt.is_finite() || dt <= 0.0 {
        return (phase, None);
    }
    let speed = if speed.is_finite() && speed > 0.0 {
        speed.min(MAX_ENGINE_RATE)
    } else {
        0.0
    };
    if let AttackPhase::Windup { target: locked, .. }
    | AttackPhase::FixedWindup { target: locked, .. } = phase
    {
        if blocked || Some(locked) != target {
            phase = AttackPhase::Ready;
        }
    }
    let mut wall = dt;
    if let AttackPhase::FixedCooldown {
        remaining,
        variable_remaining,
    } = phase
    {
        if wall + 1e-12 < remaining {
            return (
                AttackPhase::FixedCooldown {
                    remaining: remaining - wall,
                    variable_remaining,
                },
                None,
            );
        }
        wall = (wall - remaining).max(0.0);
        phase = AttackPhase::Cooldown {
            remaining: variable_remaining,
        };
    }
    if let AttackPhase::Cooldown { remaining } = phase {
        let budget = wall * speed;
        if budget + 1e-12 < remaining {
            return (
                AttackPhase::Cooldown {
                    remaining: remaining - budget,
                },
                None,
            );
        }
        if speed > 0.0 {
            wall = (wall - remaining / speed).max(0.0);
        }
        phase = AttackPhase::Ready;
    }
    if blocked || target.is_none() {
        return (phase, None);
    }
    if matches!(phase, AttackPhase::Ready) {
        if speed <= 0.0 {
            return (phase, None);
        }
        phase = if timing.fixed_windup > 0.0 {
            AttackPhase::FixedWindup {
                target: target.unwrap(),
                remaining: timing.fixed_windup,
                variable_remaining: timing.windup,
            }
        } else {
            AttackPhase::Windup {
                target: target.unwrap(),
                remaining: timing.windup,
            }
        };
    }
    if let AttackPhase::FixedWindup {
        target: locked,
        remaining,
        variable_remaining,
    } = phase
    {
        if wall + 1e-12 < remaining {
            return (
                AttackPhase::FixedWindup {
                    target: locked,
                    remaining: remaining - wall,
                    variable_remaining,
                },
                None,
            );
        }
        wall = (wall - remaining).max(0.0);
        phase = AttackPhase::Windup {
            target: locked,
            remaining: variable_remaining,
        };
    }
    if let AttackPhase::Windup {
        target: locked,
        remaining,
    } = phase
    {
        let budget = wall * speed;
        if budget + 1e-12 < remaining {
            return (
                AttackPhase::Windup {
                    target: locked,
                    remaining: remaining - budget,
                },
                None,
            );
        }
        if speed > 0.0 {
            wall = (wall - remaining / speed).max(0.0);
        }
        if wall + 1e-12 < timing.fixed_recovery {
            return (
                AttackPhase::FixedCooldown {
                    remaining: timing.fixed_recovery - wall,
                    variable_remaining: timing.variable_recovery,
                },
                Some(locked),
            );
        }
        wall = (wall - timing.fixed_recovery).max(0.0);
        let cooldown = (timing.variable_recovery - wall * speed).max(0.0);
        return (
            if cooldown > 0.0 {
                AttackPhase::Cooldown {
                    remaining: cooldown,
                }
            } else {
                AttackPhase::Ready
            },
            Some(locked),
        );
    }
    (phase, None)
}

#[cfg(test)]
#[path = "attack/tests/tests.rs"]
mod tests;
