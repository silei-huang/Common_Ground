//! Instant first-contact curse. Layer credit is awarded only after committed lethal damage.
use super::{CardEvent, CastContext};
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, VisualEffect,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    p.get("half_width")
        .is_some_and(|v| v.is_finite() && *v > 0.)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    (0..4).all(|i| {
        p.get(&format!("damage{i}"))
            .is_some_and(|v| v.is_finite() && *v >= 0.)
    })
}
#[derive(Clone, Copy)]
enum Phase {
    Hit,
    Verify(StateId),
}
pub struct KillingMelon {
    ctx: CastContext,
    phase: Phase,
}
impl KillingMelon {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && values(&ctx.values) && ctx.origin.is_some()).then_some(Self {
            ctx,
            phase: Phase::Hit,
        })
    }
}
impl State for KillingMelon {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        matches!(self.phase, Phase::Hit)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        match self.phase {
            Phase::Hit => {
                let origin = self.ctx.origin.unwrap();
                let direction = Point {
                    x: self.ctx.facing.cos(),
                    y: self.ctx.facing.sin(),
                };
                let visual = VisualEffect {
                    id: 0,
                    kind: "killing_melon_impact",
                    origin,
                    direction,
                    width: self.ctx.values["half_width"] * 2.,
                    amount: view.battlefield_bounds().max.x - view.battlefield_bounds().min.x
                        + view.battlefield_bounds().max.y
                        - view.battlefield_bounds().min.y,
                    tick: 0,
                };
                let Some((target, _)) = view
                    .enemy_units_in_strip(
                        origin,
                        direction,
                        self.ctx.values["half_width"],
                        self.ctx.team,
                    )
                    .first()
                    .copied()
                else {
                    return Outcome {
                        finish: true,
                        visuals: vec![visual],
                        ..Outcome::default()
                    };
                };
                let layers = view
                    .get(self.ctx.source)
                    .and_then(|s| s.killing_melon_layers())
                    .unwrap_or(0)
                    .min(4);
                let operation =
                    if layers >= 4 && view.get(target).is_some_and(|s| s.unit().is_some()) {
                        Modification::InstantDefeat {
                            source: Some(self.ctx.source),
                        }
                    } else {
                        Modification::Damage {
                            amount: self.ctx.values[&format!("damage{}", layers.min(3))],
                            source: Some(self.ctx.source),
                        }
                    };
                Outcome {
                    operations: vec![TargetOperation { target, operation }],
                    visuals: vec![visual],
                    own_update: Some(Box::new(Phase::Verify(target))),
                    ..Outcome::default()
                }
            }
            Phase::Verify(target) => {
                let killed=view.events().any(|event|matches!(event,CardEvent::DamageResolved{emitter,target:t,before,after,credit_eligible:true,..} if *emitter==id&&*t==target&&*before>0.&&*after<=0.) || matches!(event,CardEvent::AuxiliaryTargetDefeated{emitter,target:t,..} if *emitter==id&&*t==target));
                let dead = view.get(target).is_none_or(|s| {
                    s.is_dead() || s.unit().is_some_and(|u| u.dynamic.health <= 0.)
                });
                let owner = view.iter().find_map(|(owner, state)| {
                    (state.player_identity() == Some(self.ctx.owner)).then_some(owner)
                });
                let mut out = Outcome {
                    finish: true,
                    ..Outcome::default()
                };
                if killed && dead {
                    if let Some(owner) = owner {
                        out.operations.push(TargetOperation {
                            target: owner,
                            operation: Modification::AwardKillingMelonLayer,
                        });
                    }
                    if owner != Some(self.ctx.source)
                        && view
                            .get(self.ctx.source)
                            .is_some_and(|s| s.killing_melon_layers().is_some())
                    {
                        out.operations.push(TargetOperation {
                            target: self.ctx.source,
                            operation: Modification::AwardKillingMelonLayer,
                        });
                    }
                }
                out
            }
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(p) = u.downcast::<Phase>() {
            self.phase = *p;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
