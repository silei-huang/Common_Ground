//! Stationary summon with a ready attack and independently travelling shots.
use super::CastContext;
use crate::attack::{advance_timing_configured, effective_attack_rate, AttackPhase, AttackTiming};
use crate::attributes::{BaseAttributes, Modifiers};
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation, Unit,
    UnitDynamic, UnitKind, UNIT_GRADE,
};
use crate::projectile::{HitPolicy, Interception, Movement, Projectile};
use rand::{Rng, SeedableRng};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "first_delay",
        "fixed_cycle",
        "variable_cycle",
        "projectile_speed",
        "self_damage_fraction",
        "move_card_discount",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["self_damage_fraction"] <= 1.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["max_hp", "damage"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub struct Snail {
    ctx: CastContext,
    unit: Unit,
    phase: AttackPhase,
    rng: u64,
}
impl Snail {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let p = &ctx.values;
        let unit = Unit {
            base: BaseAttributes {
                max_health: p["max_hp"],
                move_speed: 0.,
                attack_speed: 1.,
                attack_damage: p["damage"],
                attack_range: f64::MAX,
            },
            dynamic: UnitDynamic {
                position: ctx.target,
                facing: ctx.facing,
                health: p["max_hp"],
            },
            modifiers: Modifiers::default(),
            team: ctx.team,
            kind: UnitKind::Animal,
            height: Height::Ground,
            hit_radius: p["radius"],
        };
        let phase = AttackPhase::FixedCooldown {
            remaining: p["first_delay"],
            variable_remaining: 0.,
        };
        let rng =
            ctx.instance_id.unwrap_or(0) ^ (ctx.owner as u64).wrapping_mul(0x9e3779b97f4a7c15);
        Some(Self {
            ctx,
            unit,
            phase,
            rng,
        })
    }
}
impl State for Snail {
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
    fn unit_visual_name(&self) -> Option<&'static str> {
        Some("螺")
    }
    fn collision_profile(
        &self,
        _: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        Some(crate::collision::Profile {
            radius: self.unit.hit_radius,
            placement_radius: Some(self.unit.hit_radius),
            separates: true,
            accepts_displacement: false,
            special_stationary: true,
        })
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let candidates = crate::targeting::ranked_combat_targets(
            view,
            self.unit.dynamic.position,
            self.unit.team,
            f64::MAX,
            |_, _| true,
            |_| 0,
        );
        let mut rng = rand::rngs::StdRng::seed_from_u64(self.rng);
        let target = if candidates.is_empty() {
            None
        } else {
            Some(candidates[rng.random_range(0..candidates.len())].id)
        };
        let p = &self.ctx.values;
        let timing =
            AttackTiming::cycle(0., p["fixed_cycle"] + p["variable_cycle"], p["fixed_cycle"]);
        let rate = effective_attack_rate(
            self.unit.base.attack_speed,
            self.unit.effective().attack_speed_multiplier,
        );
        let (phase, shot) = advance_timing_configured(
            self.phase.clone(),
            target,
            self.unit.effective().block_attack,
            rate,
            view.dt,
            timing,
        );
        let mut out = Outcome::default();
        let mut seed = self.rng;
        if let Some(target) = shot {
            if let Some(position) = view.get(target).and_then(|s| s.position()) {
                seed = rng.random();
                let mut projectile = Projectile::tracking_with_damage(
                    view.config(),
                    self.unit.dynamic.position,
                    position,
                    target,
                    self.unit.team,
                    Some(id),
                    view.config().player_projectile_lifetime,
                    Grade(2),
                    self.unit.base.attack_damage,
                    0.,
                );
                projectile.position = self.unit.dynamic.position;
                projectile.speed = p["projectile_speed"];
                projectile.movement = Movement::Tracking(target);
                projectile.hit = HitPolicy::TargetOnly;
                projectile.interception = Interception::None;
                projectile.visual = "snail_shot";
                projectile.already_hit = BTreeSet::new();
                out.spawn.push(Box::new(projectile));
                out.spawn.push(Box::new(SelfDamage {
                    target: id,
                    amount: (self.unit.base.max_health * p["self_damage_fraction"]).round(),
                }));
            }
        }
        out.own_update = Some(Box::new((phase, seed)));
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(v) = update.downcast::<(AttackPhase, u64)>() {
            (self.phase, self.rng) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Unit States share a Grade, so their self-damage is emitted by a separate
/// damage State at the ordinary damage Grade and committed through Outcome.
struct SelfDamage {
    target: StateId,
    amount: f64,
}
impl State for SelfDamage {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::Damage {
                    amount: self.amount,
                    source: Some(self.target),
                },
            }],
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
