//! One accepted cast produces one or three independent charging book units.
use super::CastContext;
use crate::battle::{BattleView, Grade, Outcome, State, StateId};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    super::troll::monster_book_valid(p)
        && p.get("side_angle")
            .is_some_and(|v| v.is_finite() && *v >= 0.)
        && p.get("side_extra_distance")
            .is_some_and(|v| v.is_finite() && *v >= 0.)
}
pub struct MonsterBook(CastContext);
impl MonsterBook {
    pub fn new(context: CastContext) -> Option<Self> {
        (valid(&context.values)
            && super::troll::values(&context.values)
            && context.origin.is_some())
        .then_some(Self(context))
    }
}
impl State for MonsterBook {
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
        if self.0.effect_id == "three_books" {
            3
        } else {
            1
        }
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let origin = self.0.origin.unwrap();
        let displacement = self.0.target - origin;
        let direction = displacement.normalized().unwrap_or(Point {
            x: self.0.facing.cos(),
            y: self.0.facing.sin(),
        });
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        for i in 0..self.summon_reservation() {
            let mut child = self.0.clone();
            if i > 0 {
                let angle = self.0.values["side_angle"] * if i == 1 { 1. } else { -1. };
                let (sin, cos) = angle.sin_cos();
                let side = Point {
                    x: direction.x * cos - direction.y * sin,
                    y: direction.x * sin + direction.y * cos,
                };
                child.target = view.battlefield_bounds().clamp(
                    origin + side * (displacement.length() + self.0.values["side_extra_distance"]),
                );
            }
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
