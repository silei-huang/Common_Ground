//! Self-heal and temporary hand discount through normal grade operations.
use super::CastContext;
use crate::battle::{BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation};
use std::{any::Any, collections::BTreeMap};
pub fn valid_parameters(p: &BTreeMap<String, f64>) -> bool {
    ["discount", "self_cost_increment"]
        .iter()
        .all(|key| p.get(*key).is_some_and(|v| v.is_finite() && *v >= 0.))
}
pub struct Renew(pub CastContext);
impl State for Renew {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome::default();
        out.operations.push(TargetOperation {
            target: self.0.source,
            operation: Modification::Heal {
                amount: self.0.values["heal"],
                source: Some(self.0.source),
            },
        });
        if let Some((owner, _)) = view
            .iter()
            .find(|(_, s)| s.player_identity() == Some(self.0.owner))
        {
            out.operations.push(TargetOperation {
                target: owner,
                operation: Modification::DiscountHand {
                    amount: self.0.values["discount"],
                },
            });
        }
        out.finish = true;
        out
    }
    fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
