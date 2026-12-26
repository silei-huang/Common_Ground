//! Robin's independently scheduled entry and marked-target follow-up.
use super::CastContext;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    super::troll::dragon_valid(p)
        && [
            "spawn_offset",
            "entry_delay",
            "mark_delay",
            "entry_radius",
            "followup_speed",
            "followup_delay",
            "push_distance",
            "push_duration",
        ]
        .iter()
        .all(|key| p.get(*key).is_some_and(|x| x.is_finite() && *x > 0.))
}
#[derive(Clone, Default)]
struct Progress {
    age: f64,
    spawned: bool,
    marked: Option<Vec<StateId>>,
    source: Option<StateId>,
}
pub struct Robin {
    ctx: CastContext,
    progress: Progress,
}
impl Robin {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && super::troll::values(&ctx.values) && ctx.origin.is_some()).then_some(
            Self {
                ctx,
                progress: Progress::default(),
            },
        )
    }
}
impl State for Robin {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut next = self.progress.clone();
        next.age += view.dt;
        let mut out = Outcome::default();
        if !next.spawned {
            let origin = self.ctx.origin.unwrap();
            let direction = (self.ctx.target - origin).normalized().unwrap_or(Point {
                x: self.ctx.facing.cos(),
                y: self.ctx.facing.sin(),
            });
            let mut child = self.ctx.clone();
            child.target = view
                .battlefield_bounds()
                .clamp(origin + direction * self.ctx.values["spawn_offset"]);
            if let Some(unit) = super::troll::Troll::new(child) {
                out.spawn.push(Box::new(unit));
            }
            next.spawned = true;
        }
        if next.source.is_none() {
            next.source = view.iter().find_map(|(id, s)| {
                (s.unit().is_some()
                    && s.effect_context().is_some_and(|c| {
                        c.kind == self.ctx.kind
                            && c.instance_id == self.ctx.instance_id
                            && c.owner == self.ctx.owner
                    }))
                .then_some(id)
            });
        }
        if next.marked.is_none() && next.age + 1e-9 >= self.ctx.values["entry_delay"] {
            let targets = crate::targeting::enemies_in_circle(
                view,
                self.ctx.target,
                self.ctx.team,
                self.ctx.values["entry_radius"],
                self.ctx.origin,
                |_, _| true,
            );
            let source = next.source.unwrap_or(self.ctx.source);
            for &target in &targets {
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: self.ctx.values["damage"],
                        source: Some(source),
                    },
                });
            }
            next.marked = Some(targets);
        }
        if next.age + 1e-9 >= self.ctx.values["entry_delay"] + self.ctx.values["mark_delay"] {
            let source = next.source.unwrap_or(self.ctx.source);
            let origin = view
                .get(source)
                .and_then(|s| s.position())
                .unwrap_or(self.ctx.origin.unwrap());
            for &target in next.marked.as_deref().unwrap_or(&[]) {
                out.spawn.push(Box::new(RobinBolt {
                    position: origin,
                    target,
                    source,
                    team: self.ctx.team,
                    speed: self.ctx.values["followup_speed"],
                    delay: self.ctx.values["followup_delay"],
                    damage: self.ctx.values["damage"] * 2.,
                    push: self.ctx.values["push_distance"],
                    duration: self.ctx.values["push_duration"],
                    owner: self.ctx.owner,
                }));
            }
            out.finish = true;
        } else {
            out.own_update = Some(Box::new(next));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(p) = u.downcast::<Progress>() {
            self.progress = *p;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct RobinBolt {
    position: Point,
    target: StateId,
    source: StateId,
    team: crate::battle::Team,
    speed: f64,
    delay: f64,
    damage: f64,
    push: f64,
    duration: f64,
    owner: usize,
}
impl State for RobinBolt {
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        Some((self.position, self.team, "robin_bolt"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(unit) = view
            .get(self.target)
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let delay = (self.delay - view.dt).max(0.);
        let dt = (view.dt - self.delay).max(0.);
        let delta = unit.dynamic.position - self.position;
        let distance = delta.length();
        let direction = delta.normalized().unwrap_or(Point { x: 1., y: 0. });
        if dt > 0. && distance <= self.speed * dt + unit.hit_radius {
            let mut out = Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: self.target,
                    operation: Modification::Damage {
                        amount: self.damage,
                        source: Some(self.source),
                    },
                }],
                ..Outcome::default()
            };
            if !unit.effective().control_immune {
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation: Modification::InterruptKnockback,
                });
                if let Some(movement) = crate::movement::ForcedMove::new(
                    self.target,
                    unit.dynamic.position,
                    unit.dynamic.position + direction * self.push,
                    self.duration,
                ) {
                    let movement = movement.relative().with_source(self.owner, "ball_striker");
                    let movement = if unit.kind == UnitKind::Player {
                        movement.within_own_half()
                    } else {
                        movement
                    };
                    out.spawn.push(Box::new(movement));
                }
            }
            out
        } else {
            Outcome {
                own_update: Some(Box::new((
                    self.position + direction * (self.speed * dt).min(distance),
                    delay,
                ))),
                ..Outcome::default()
            }
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Point, f64)>() {
            (self.position, self.delay) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
