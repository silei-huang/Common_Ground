//! Shared timed stun: ordinary control, deliberately distinct from freeze.
use crate::attributes::Modifier;
use crate::battle::{BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation};
use std::any::Any;

pub(crate) struct Stun {
    target: StateId,
    remaining: f64,
    started: bool,
}
impl Stun {
    pub(crate) fn new(target: StateId, duration: f64) -> Self {
        Self {
            target,
            remaining: duration,
            started: false,
        }
    }
}
impl State for Stun {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let valid = view
            .get(self.target)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .is_some_and(|u| u.dynamic.health > 0. && !u.effective().control_immune);
        if !valid || self.remaining <= view.dt + 1e-9 {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let mut out = Outcome::default();
        if !self.started {
            for (id, value) in [
                (0, Modifier::BlockMove),
                (1, Modifier::BlockCast),
                (2, Modifier::BlockAttack),
                (3, Modifier::BlockRescue),
            ] {
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation: Modification::Register {
                        id,
                        value,
                        control: true,
                    },
                });
            }
            for operation in [
                Modification::InterruptCast,
                Modification::InterruptRescue,
                Modification::TerminateMove,
            ] {
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation,
                });
            }
        }
        out.own_update = Some(Box::new((self.remaining - view.dt, true)));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, bool)>() {
            (self.remaining, self.started) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
