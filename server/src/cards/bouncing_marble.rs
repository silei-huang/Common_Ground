//! Independent bouncing projectiles. Each step reads the grade snapshot and
//! commits damage, movement and visual effects through the ordinary Outcome.
use super::CastContext;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team, VisualEffect,
};
use crate::geometry::{growing_circle_first_contact, Point, Rect};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "speed0",
        "speed1",
        "speed2",
        "speed3",
        "radius",
        "blast_radius",
        "spread",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    (0..4).all(|i| {
        p.get(&format!("damage{i}"))
            .is_some_and(|v| v.is_finite() && *v >= 0.)
    })
}
pub struct Gobstones {
    ctx: CastContext,
}
impl Gobstones {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (ctx.origin.is_some() && valid(&ctx.values) && values(&ctx.values)).then_some(Self { ctx })
    }
}
impl State for Gobstones {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        for offset in [-1., 0., 1.] {
            let angle = self.ctx.facing + offset * self.ctx.values["spread"];
            out.spawn.push(Box::new(Stone {
                ctx: self.ctx.clone(),
                position: self.ctx.origin.unwrap(),
                direction: Point {
                    x: angle.cos(),
                    y: angle.sin(),
                },
                bounces: 0,
            }));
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
struct Stone {
    ctx: CastContext,
    position: Point,
    direction: Point,
    bounces: usize,
}
impl State for Stone {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((
            self.position,
            self.ctx.team,
            if self.bounces == 3 {
                "gobstone_unstable"
            } else {
                "gobstone"
            },
        ))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let p = &self.ctx.values;
        let bounds = view.battlefield_bounds();
        let r = p["radius"];
        if bounds.max.x - bounds.min.x <= 2. * r || bounds.max.y - bounds.min.y <= 2. * r {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let limits = Rect {
            min: Point {
                x: bounds.min.x + r,
                y: bounds.min.y + r,
            },
            max: Point {
                x: bounds.max.x - r,
                y: bounds.max.y - r,
            },
        };
        let mut pos = limits.clamp(self.position);
        let mut dir = self.direction;
        let mut bounces = self.bounces;
        let mut time = view.dt;
        // A bounded loop also handles a corner as one collision, never two.
        for _ in 0..8 {
            let delta = dir * (p[&format!("speed{bounces}")] * time);
            let tx = if delta.x > 0. {
                (limits.max.x - pos.x) / delta.x
            } else if delta.x < 0. {
                (limits.min.x - pos.x) / delta.x
            } else {
                f64::INFINITY
            };
            let ty = if delta.y > 0. {
                (limits.max.y - pos.y) / delta.y
            } else if delta.y < 0. {
                (limits.min.y - pos.y) / delta.y
            } else {
                f64::INFINITY
            };
            let wall = tx.min(ty);
            let mut hit: Option<(f64, StateId)> = None;
            for (id, state) in view.iter() {
                let (team, center, radius, alive) = if let Some(unit) = state.combat_target() {
                    (
                        unit.team,
                        unit.dynamic.position,
                        unit.hit_radius,
                        unit.dynamic.health > 0.,
                    )
                } else if let Some(body) = state.auxiliary_target() {
                    (body.team, body.position, body.radius, true)
                } else {
                    continue;
                };
                if state.is_dead()
                    || !alive
                    || team == self.ctx.team
                    || view.protected_from(id, self.ctx.team, pos)
                {
                    continue;
                }
                if let Some(t) = growing_circle_first_contact(pos, delta, center, r + radius, 0.) {
                    if hit.is_none_or(|(old, old_id)| {
                        t < old - 1e-12 || ((t - old).abs() <= 1e-12 && id < old_id)
                    }) {
                        hit = Some((t, id));
                    }
                }
            }
            if let Some((t, id)) = hit.filter(|(t, _)| *t <= wall && *t <= 1.) {
                return self.impact(view, pos + delta * t, bounces, Some(id));
            }
            if wall > 1. || !wall.is_finite() {
                pos = limits.clamp(pos + delta);
                return Outcome {
                    own_update: Some(Box::new((pos, dir, bounces))),
                    ..Outcome::default()
                };
            }
            pos = limits.clamp(pos + delta * wall.max(0.));
            if bounces == 3 {
                return self.impact(view, pos, bounces, None);
            }
            if (tx - wall).abs() <= 1e-10 {
                dir.x = -dir.x;
            }
            if (ty - wall).abs() <= 1e-10 {
                dir.y = -dir.y;
            }
            bounces += 1;
            time *= (1. - wall.max(0.)).max(0.);
            if time <= 1e-12 {
                break;
            }
        }
        Outcome {
            own_update: Some(Box::new((pos, dir, bounces))),
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(v) = update.downcast::<(Point, Point, usize)>() {
            (self.position, self.direction, self.bounces) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
impl Stone {
    fn impact(
        &self,
        view: &BattleView<'_>,
        center: Point,
        bounces: usize,
        direct: Option<StateId>,
    ) -> Outcome {
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        let amount =
            super::invocation_damage(&self.ctx, self.ctx.values[&format!("damage{bounces}")]);
        let targets = if bounces == 3 {
            out.visuals.push(VisualEffect {
                id: 0,
                kind: "sand_impact",
                origin: center,
                direction: Point { x: 0., y: 0. },
                width: self.ctx.values["blast_radius"],
                tick: 0,
                amount: 0.,
            });
            crate::targeting::enemies_in_circle(
                view,
                center,
                self.ctx.team,
                self.ctx.values["blast_radius"],
                Some(self.position),
                |_, _| true,
            )
        } else {
            direct.into_iter().collect()
        };
        for target in targets {
            out.operations.push(TargetOperation {
                target,
                operation: Modification::Damage {
                    amount,
                    source: Some(self.ctx.source),
                },
            });
        }
        out
    }
}
