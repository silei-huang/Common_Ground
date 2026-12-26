//! Delayed radial impact; damage and control are independent outcomes.
use super::CastContext;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation,
    VisualEffect,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};
pub fn valid_parameters(p: &BTreeMap<String, f64>) -> bool {
    ["delay", "radius", "distance", "speed"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub struct Sand {
    context: CastContext,
    age: f64,
}
impl Sand {
    pub fn new(context: CastContext) -> Option<Self> {
        if !valid_parameters(&context.values)
            || !context
                .values
                .get("damage")
                .is_some_and(|v| v.is_finite() && *v >= 0.)
        {
            return None;
        }
        Some(Self { context, age: 0. })
    }
}
impl State for Sand {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.context)
    }
    fn area_visual(&self, _: &BattleView<'_>) -> Option<AreaVisual> {
        Some(AreaVisual {
            half_angle: None,
            source: None,
            health: None,
            max_health: None,
            center: self.context.target,
            radius: self.context.values["radius"],
            progress: (self.age / self.context.values["delay"]).clamp(0., 1.),
            visual: "exploding_sand",
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome::default();
        let age = self.age + view.dt;
        out.own_update = Some(Box::new(age));
        if age + 1e-9 < self.context.values["delay"] {
            return out;
        }
        let center = self.context.target;
        let p = &self.context.values;
        out.visuals.push(VisualEffect {
            id: 0,
            kind: "sand_impact",
            origin: center,
            direction: Point { x: 0., y: 0. },
            width: p["radius"],
            tick: 0,
            amount: 0.,
        });
        for target in crate::targeting::enemies_in_circle(
            view,
            center,
            self.context.team,
            p["radius"],
            self.context.origin,
            |_, _| true,
        ) {
            out.operations.push(TargetOperation {
                target,
                operation: Modification::InterruptRescue,
            });
            out.operations.push(TargetOperation {
                target,
                operation: Modification::Damage {
                    amount: p["damage"],
                    source: Some(self.context.source),
                },
            });
            if let Some(unit) = view.get(target).and_then(|s| s.unit()) {
                if !unit.effective().control_immune {
                    let from = unit.dynamic.position;
                    let direction = (from - center)
                        .normalized()
                        .unwrap_or(Point { x: 1., y: 0. });
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::InterruptKnockback,
                    });
                    if let Some(movement) = crate::movement::ForcedMove::new(
                        target,
                        from,
                        from + direction * p["distance"],
                        p["distance"] / p["speed"],
                    ) {
                        let movement = movement
                            .relative()
                            .with_source(self.context.owner, "exploding_sand");
                        let movement = if unit.kind == crate::battle::UnitKind::Player {
                            movement.within_own_half()
                        } else {
                            movement
                        };
                        out.spawn.push(Box::new(movement));
                    }
                }
            }
        }
        out.finish = true;
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<f64>() {
            self.age = *v
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
