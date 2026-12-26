//! Crystal groups are attached to their actual caster and consumed by an attack commit.
use super::CastContext;
use crate::battle::{BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

#[derive(Clone, Debug)]
pub struct CrystalGroup {
    pub level: u32,
    pub base_multiplier: f64,
    pub multiplier_per_level: f64,
    pub speed: f64,
    pub count: u32,
    pub throw_lock: f64,
    /// Independent effect invocations scale the final per-projectile damage.
    pub damage_scale: f64,
}
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "base_multiplier",
        "multiplier_per_level",
        "speed",
        "count",
        "throw_lock",
    ]
    .iter()
    .all(|key| {
        p.get(*key)
            .is_some_and(|value| value.is_finite() && *value > 0.)
    }) && p["count"].fract() == 0.
        && p["count"] <= 32.
}
/// Resolve at the actual caster position; wizards and clones share top priority.
pub fn preferred_target(view: &BattleView<'_>, caster: &crate::battle::Unit) -> Option<StateId> {
    view.iter()
        .filter_map(|(id, state)| {
            if state.is_dead() || !state.can_be_auto_target() {
                return None;
            }
            let (team, position, priority) = if let Some(unit) = state.combat_target() {
                if unit.dynamic.health <= 0. || unit.effective().invisible {
                    return None;
                }
                (
                    unit.team,
                    unit.dynamic.position,
                    if matches!(
                        unit.kind,
                        crate::battle::UnitKind::Player | crate::battle::UnitKind::Clone
                    ) {
                        0
                    } else {
                        1
                    },
                )
            } else {
                let target = state.auxiliary_target()?;
                (target.team, target.position, 1)
            };
            if team == caster.team || view.protected_from(id, caster.team, caster.dynamic.position)
            {
                return None;
            }
            Some((priority, caster.dynamic.position.distance(position), id))
        })
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)))
        .map(|x| x.2)
}
/// Each projectile is independent after the attack commit and carries its real source.
pub fn shots(
    groups: &[CrystalGroup],
    source: StateId,
    caster: &crate::battle::Unit,
    origin: Point,
    target: StateId,
    lifetime: f64,
    attack_damage: f64,
) -> Vec<Box<dyn State>> {
    let mut shots: Vec<Box<dyn State>> = Vec::new();
    for group in groups {
        for _ in 0..group.count {
            shots.push(Box::new(crate::projectile::Projectile {
                position: origin,
                visual: "crystal_ball",
                team: caster.team,
                source: Some(source),
                speed: group.speed,
                movement: crate::projectile::Movement::Tracking(target),
                hit: crate::projectile::HitPolicy::TargetOnly,
                damage: {
                    let base = (attack_damage
                        * (group.base_multiplier
                            + group.multiplier_per_level * group.level as f64))
                        .round();
                    if group.damage_scale == 1. {
                        base
                    } else {
                        (base * group.damage_scale).round()
                    }
                },
                attack_bonus: 0.,
                basic_attack: true,
                primary_attack: false,
                interception: crate::projectile::Interception::None,
                intercept_radius: 0.,
                unit_radius: 0.,
                remaining: lifetime,
                grade: Grade(2),
                arrival_effect: None,
                already_hit: Default::default(),
            }));
        }
    }
    shots
}
pub struct Crystal(CastContext);
impl Crystal {
    pub fn new(c: CastContext) -> Option<Self> {
        (valid(&c.values)
            && c.damage_scale()
                .is_none_or(|scale| scale.is_finite() && scale > 0.))
        .then_some(Self(c))
    }
}
impl State for Crystal {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        let p = &self.0.values;
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.0.source,
                operation: Modification::AddCrystalGroup(CrystalGroup {
                    level: self.0.level,
                    base_multiplier: p["base_multiplier"],
                    multiplier_per_level: p["multiplier_per_level"],
                    speed: p["speed"],
                    count: p["count"] as u32,
                    throw_lock: p["throw_lock"],
                    damage_scale: self.0.damage_scale().unwrap_or(1.),
                }),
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
