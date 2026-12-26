//! One accepted cast reserves and creates six independent ground summons.
use super::CastContext;
use crate::battle::{BattleView, Grade, Outcome, State, StateId};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(values: &BTreeMap<String, f64>) -> bool {
    super::troll::valid(values)
        && values
            .get("formation_radius")
            .is_some_and(|x| x.is_finite() && *x > 0.)
        && values.get("visible_stagger").is_some_and(|x| {
            x.is_finite() && *x >= 0. && values["visible_delay"] + *x * 5. <= values["spawn_windup"]
        })
}
pub struct SpiderSwarm(CastContext);
impl SpiderSwarm {
    pub fn new(context: CastContext) -> Option<Self> {
        (valid(&context.values) && super::troll::values(&context.values)).then_some(Self(context))
    }
}
impl State for SpiderSwarm {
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
        6
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let origin = self.0.origin.unwrap_or(self.0.target);
        let direction = (self.0.target - origin).normalized().unwrap_or(Point {
            x: self.0.facing.cos(),
            y: self.0.facing.sin(),
        });
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        for i in 0..6 {
            let mut child = self.0.clone();
            let offset = if i == 0 {
                Point { x: 0., y: 0. }
            } else {
                let angle = (i - 1) as f64 * std::f64::consts::TAU / 5.;
                let (sin, cos) = angle.sin_cos();
                Point {
                    x: direction.x * cos - direction.y * sin,
                    y: direction.x * sin + direction.y * cos,
                } * self.0.values["formation_radius"]
            };
            child.target = view.battlefield_bounds().clamp(self.0.target + offset);
            *child.values.get_mut("visible_delay").unwrap() +=
                self.0.values["visible_stagger"] * i as f64;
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
