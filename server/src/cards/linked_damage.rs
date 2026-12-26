//! Caster-bound hostile channel. Damage, control and stacks commit through Outcome.
use super::{CardEvent, CastContext};
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "range",
        "selection_range",
        "selection_radius",
        "first_hit",
        "interval",
        "stack_bonus",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p.get("hostile_channel") == Some(&1.)
        && p.get("wizard_damage_multiplier")
            .is_none_or(|v| v.is_finite() && *v >= 0.)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage").is_some_and(|v| v.is_finite() && *v > 0.)
}
#[derive(Clone, Default)]
struct Progress {
    age: f64,
    pulses: u8,
    stacks: Option<u8>,
    hit: bool,
    control_started: bool,
    complete: bool,
}
pub struct LinkedDamage {
    ctx: CastContext,
    progress: Progress,
}
impl LinkedDamage {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (ctx.target_unit.is_some() && valid(&ctx.values) && values(&ctx.values)).then_some(Self {
            ctx,
            progress: Progress::default(),
        })
    }
}
impl State for LinkedDamage {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        let source = view.get(self.ctx.source)?.unit()?;
        let target = view.get(self.ctx.target_unit?)?.unit()?;
        Some(AreaVisual {
            half_angle: None,
            source: Some(super::source_position(&self.ctx, source.dynamic.position)),
            center: target.dynamic.position,
            radius: target.hit_radius,
            progress: 0.,
            visual: "linked_damage_channel",
            health: None,
            max_health: None,
        })
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let target_id = self.ctx.target_unit.unwrap();
        let mut next = self.progress.clone();
        next.hit |= view.events().any(|e| {
            matches!(e, CardEvent::DamageResolved { emitter, target, before, after, .. }
            if *emitter == id && *target == target_id && after < before)
                || matches!(e, CardEvent::ShieldAbsorbed { emitter, target }
                    if *emitter == id && *target == target_id)
        });
        let source = view
            .get(self.ctx.source)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit());
        let target = view
            .get(target_id)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit());
        let control_bound = super::source_control_bound(&self.ctx);
        let interrupted_by_cast = control_bound
            && next.stacks.is_some()
            && view.events().any(|e| {
                matches!(e,
            CardEvent::PlayerCardAccepted(c, _) if c.source == self.ctx.source)
            });
        let knocked = control_bound
            && source.is_some_and(|from| !from.effective().control_immune)
            && view.iter().any(|(_, state)| {
                state
                    .as_any()
                    .downcast_ref::<crate::movement::ForcedMove>()
                    .is_some_and(|movement| movement.target() == self.ctx.source)
            });
        let valid = source.zip(target).is_some_and(|(from, to)| {
            from.dynamic.health > 0.
                && to.dynamic.health > 0.
                && to.team != self.ctx.team
                && (!control_bound || !from.effective().block_cast)
                && !knocked
                && !interrupted_by_cast
                && super::source_position(&self.ctx, from.dynamic.position)
                    .distance(to.dynamic.position)
                    - from.hit_radius
                    - to.hit_radius
                    <= self.ctx.values["range"]
        });
        let mut out = Outcome::default();
        if !valid || next.complete {
            if next.hit {
                out.operations.push(TargetOperation {
                    target: target_id,
                    operation: Modification::IncreaseLinkedDamageStacks,
                });
            }
            out.finish = true;
            return out;
        }
        let target = target.unwrap();
        let stacks = *next.stacks.get_or_insert(target.modifiers.linked_damage_stacks());
        if !next.control_started
            && target.kind != UnitKind::Player
            && target.kind != UnitKind::Clone
            && !target.effective().control_immune
        {
            for (i, value) in [
                Modifier::BlockMove,
                Modifier::BlockAttack,
                Modifier::BlockCast,
                Modifier::BlockRescue,
            ]
            .into_iter()
            .enumerate()
            {
                out.operations.push(TargetOperation {
                    target: target_id,
                    operation: Modification::Register {
                        id: i as u32,
                        value,
                        control: true,
                    },
                });
            }
            out.operations.push(TargetOperation {
                target: target_id,
                operation: Modification::InterruptCast,
            });
            out.operations.push(TargetOperation {
                target: target_id,
                operation: Modification::InterruptRescue,
            });
            next.control_started = true;
        }
        next.age += view.dt;
        while next.pulses < 8
            && next.age + 1e-9
                >= self.ctx.values["first_hit"]
                    + self.ctx.values["interval"] * f64::from(next.pulses)
        {
            let base = if matches!(target.kind, UnitKind::Player | UnitKind::Clone) {
                (self.ctx.values["damage"]
                    * self
                        .ctx
                        .values
                        .get("wizard_damage_multiplier")
                        .copied()
                        .unwrap_or(0.5))
                .round()
            } else {
                self.ctx.values["damage"]
            };
            let multiplier = f64::from((next.pulses + 1).min(4));
            let amount = super::invocation_damage(
                &self.ctx,
                (base * multiplier * (1. + self.ctx.values["stack_bonus"] * f64::from(stacks)))
                    .round(),
            );
            out.operations.push(TargetOperation {
                target: target_id,
                operation: Modification::Damage {
                    amount,
                    source: Some(self.ctx.source),
                },
            });
            next.pulses += 1;
        }
        next.complete = next.pulses == 8;
        out.own_update = Some(Box::new(next));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<Progress>() {
            self.progress = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
