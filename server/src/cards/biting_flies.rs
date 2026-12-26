//! Three independent air summons share one accepted cast and reservation.
use super::CastContext;
use crate::battle::{BattleView, Grade, Outcome, State, StateId};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(values: &BTreeMap<String, f64>) -> bool {
    super::troll::valid(values)
        && [
            "formation_back",
            "formation_side",
            "visible_stagger",
            "non_attack_multiplier",
        ]
        .iter()
        .all(|key| values.get(*key).is_some_and(|v| v.is_finite() && *v >= 0.))
        && values["visible_delay"] + 2. * values["visible_stagger"] <= values["spawn_windup"]
        && values["non_attack_multiplier"] <= 1.
}
pub struct Pixies(CastContext);
impl Pixies {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && super::troll::values(&ctx.values)).then_some(Self(ctx))
    }
}
impl State for Pixies {
    fn five_cost_animal_strengthener_unit_batch(&self) -> bool {
        true
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn summon_reservation(&self) -> usize {
        3
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let direction = (self.0.target - self.0.origin.unwrap_or(self.0.target))
            .normalized()
            .unwrap_or(Point {
                x: self.0.facing.cos(),
                y: self.0.facing.sin(),
            });
        let normal = Point {
            x: -direction.y,
            y: direction.x,
        };
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        for i in 0..3 {
            let mut child = self.0.clone();
            let offset = if i == 0 {
                Point { x: 0., y: 0. }
            } else {
                direction * -self.0.values["formation_back"]
                    + normal * self.0.values["formation_side"] * if i == 1 { 1. } else { -1. }
            };
            child.target = view.battlefield_bounds().clamp(self.0.target + offset);
            *child.values.get_mut("visible_delay").unwrap() +=
                i as f64 * self.0.values["visible_stagger"];
            if let Some(unit) = super::troll::Troll::new(child) {
                out.spawn.push(Box::new(unit));
            }
        }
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
