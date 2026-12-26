use super::CastContext;
use crate::battle::{BattleView, Grade, Outcome, State, StateId};
use std::any::Any;
/// Existing virtual cards intentionally have no battle effect.
pub struct VirtualEffect(pub CastContext);
pub fn execute(context: CastContext) -> Box<dyn State> {
    Box::new(VirtualEffect(context))
}
impl State for VirtualEffect {
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn grade(&self) -> Grade {
        Grade(1)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        let _context = &self.0;
        Outcome {
            finish: true,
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
