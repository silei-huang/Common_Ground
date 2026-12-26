//! Instant strip damage and independently expiring disarm registrations.
use super::{formulas, CastContext};
use crate::attributes::Modifier;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use crate::geometry::Point;
use std::any::Any;

pub fn valid_parameters(p: &std::collections::BTreeMap<String, f64>) -> bool {
    let nonnegative = |k: &str| p.get(k).is_some_and(|v| v.is_finite() && *v >= 0.0);
    let integer = |k: &str| {
        p.get(k).is_some_and(|v| {
            v.is_finite() && *v >= 1.0 && v.fract() == 0.0 && *v <= u32::MAX as f64
        })
    };
    integer("base_level")
        && integer("base_damage")
        && integer("growth_numerator")
        && integer("growth_denominator")
        && [
            "half_width",
            "first_multiplier",
            "secondary_multiplier",
            "duration",
        ]
        .into_iter()
        .all(nonnegative)
        && p.get("wizard_reduction")
            .is_some_and(|v| v.is_finite() && (0.0..=1.0).contains(v))
}
pub struct Disarm {
    pub context: CastContext,
    started: bool,
    remaining: Vec<(StateId, f64)>,
}
impl Disarm {
    pub fn new(context: CastContext) -> Self {
        Self {
            context,
            started: false,
            remaining: vec![],
        }
    }
}
impl Disarm {
    fn cast_ready(&self, view: &BattleView<'_>) -> Option<bool> {
        if self.context.instance_id.is_none()
            || self.context.invocation != super::Invocation::PlayerCard
        {
            return Some(true);
        }
        let source = view.get(self.context.source)?;
        if source.is_dead() || source.unit().is_some_and(|u| u.dynamic.health <= 0.0) {
            return None;
        }
        let remaining = source.active_cast_remaining(self.context.instance_id?)?;
        Some(remaining <= view.dt + 1e-9)
    }
}
impl State for Disarm {
    fn effect_is_executing(&self, view: &BattleView<'_>) -> bool {
        !self.started && self.cast_ready(view) == Some(true)
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.context)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome::default();
        if !self.started {
            match self.cast_ready(view) {
                Some(false) => return out,
                None => {
                    out.finish = true;
                    return out;
                }
                Some(true) => {}
            }
            let Some(caster) = view.get(self.context.source) else {
                out.finish = true;
                return out;
            };
            let Some(unit) = caster.unit() else {
                out.finish = true;
                return out;
            };
            let active_player_cast = self.context.instance_id.is_some()
                && self.context.invocation == super::Invocation::PlayerCard;
            let origin = if active_player_cast {
                unit.dynamic.position
            } else {
                self.context.origin.unwrap_or(unit.dynamic.position)
            };
            let facing = if active_player_cast {
                unit.dynamic.facing
            } else {
                self.context.facing
            };
            let direction = Point {
                x: facing.cos(),
                y: facing.sin(),
            };
            let p = &self.context.values;
            if !valid_parameters(p) {
                out.finish = true;
                return out;
            }
            let (
                Some(&base_level),
                Some(&base),
                Some(&num),
                Some(&den),
                Some(&width),
                Some(&first),
                Some(&secondary),
                Some(&duration),
                Some(&reduction),
            ) = (
                p.get("base_level"),
                p.get("base_damage"),
                p.get("growth_numerator"),
                p.get("growth_denominator"),
                p.get("half_width"),
                p.get("first_multiplier"),
                p.get("secondary_multiplier"),
                p.get("duration"),
                p.get("wizard_reduction"),
            )
            else {
                out.finish = true;
                return out;
            };
            let Some(damage) = formulas::recursive_growth(
                base_level as u32,
                base as u64,
                self.context.level,
                num as u64,
                den as u64,
            ) else {
                out.finish = true;
                return out;
            };
            let mut remaining = Vec::new();
            for (index, (target, _)) in view
                .enemy_units_in_strip(origin, direction, width, self.context.team)
                .into_iter()
                .enumerate()
            {
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: super::invocation_damage(
                            &self.context,
                            if index == 0 {
                                (damage as f64 * first).round()
                            } else {
                                (damage as f64 * secondary).round()
                            },
                        ),
                        source: Some(self.context.source),
                    },
                });
                let Some(target_unit) = view.get(target).and_then(|s| s.combat_target()) else {
                    continue;
                };
                let time = if target_unit.kind == UnitKind::Player {
                    duration * (1.0 - reduction)
                } else {
                    duration
                };
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::InterruptRescue,
                });
                let mut modifiers = vec![(0, Modifier::BlockAttack)];
                if target_unit.kind == UnitKind::Player {
                    modifiers.push((1, Modifier::BlockCast));
                }
                for (modifier_id, value) in modifiers {
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::Register {
                            id: modifier_id,
                            value,
                            control: true,
                        },
                    });
                }
                remaining.push((target, time));
            }
            out.own_update = Some(Box::new((true, remaining)));
        } else {
            let mut remaining = Vec::new();
            for &(target, time) in &self.remaining {
                let next = (time - view.dt).max(0.0);
                if next <= 1e-9 {
                    for modifier_id in [0, 1] {
                        out.operations.push(TargetOperation {
                            target,
                            operation: Modification::RemoveModifier { id: modifier_id },
                        })
                    }
                } else {
                    remaining.push((target, next));
                }
            }
            out.finish = remaining.is_empty();
            out.own_update = Some(Box::new((true, remaining)));
        }
        let _ = id;
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(value) = update.downcast::<(bool, Vec<(StateId, f64)>)>() {
            self.started = value.0;
            self.remaining = value.1;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
