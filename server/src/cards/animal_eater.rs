//! Companion entry cast is independently scheduled from her ordinary attacks.
use super::CastContext;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, VisualEffect,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    super::troll::valid(p)
        && [
            "selection_radius",
            "projectile_speed",
            "intercept_radius",
            "spawn_min",
            "spawn_ratio",
            "first_unit_delay",
            "first_wizard_delay",
            "wizard_interval",
            "defeat_delay",
        ]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p.get("hostile_companion") == Some(&1.)
        && ["wizard_damage_multiplier", "unit_damage_multiplier"]
            .iter()
            .all(|key| p.get(*key).is_none_or(|v| v.is_finite() && *v >= 0.))
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    super::troll::values(p)
}
#[derive(Clone, Default)]
struct Progress {
    spawned: bool,
    actor: Option<StateId>,
    age: f64,
    hits: u8,
    defeat_wait: Option<f64>,
}
pub struct AnimalEater {
    ctx: CastContext,
    progress: Progress,
}
impl AnimalEater {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values)
            && values(&ctx.values)
            && ctx.origin.is_some()
            && ctx.target_unit.is_some())
        .then_some(Self {
            ctx,
            progress: Progress::default(),
        })
    }
}
impl State for AnimalEater {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn action_lock_owner(&self) -> Option<StateId> {
        (self.progress.hits == 0)
            .then_some(self.progress.actor)
            .flatten()
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut next = self.progress.clone();
        let mut out = Outcome::default();
        if !next.spawned {
            let origin = self.ctx.origin.unwrap();
            let delta = self.ctx.target - origin;
            let direction = delta.normalized().unwrap_or(Point {
                x: self.ctx.facing.cos(),
                y: self.ctx.facing.sin(),
            });
            let mut child = self.ctx.clone();
            child.target = view.battlefield_bounds().clamp(
                origin
                    + direction
                        * self.ctx.values["spawn_min"]
                            .max(delta.length() * self.ctx.values["spawn_ratio"]),
            );
            if let Some(actor) = super::troll::Troll::new(child) {
                out.spawn.push(Box::new(actor));
            }
            next.spawned = true;
            out.own_update = Some(Box::new(next));
            return out;
        }
        if next.actor.is_none() {
            next.actor = view.iter().find_map(|(id, s)| {
                (s.unit().is_some()
                    && s.effect_context().is_some_and(|c| {
                        c.effect_id == "animal_eater"
                            && c.instance_id == self.ctx.instance_id
                            && c.owner == self.ctx.owner
                    }))
                .then_some(id)
            });
            if next.actor.is_none() {
                out.finish = true;
                return out;
            }
        }
        let actor = next.actor.unwrap();
        let target = self.ctx.target_unit.unwrap();
        let Some(state) = view.get(target).filter(|s| !s.is_dead()) else {
            out.finish = true;
            return out;
        };
        let position = if let Some(unit) = state.combat_target() {
            if unit.dynamic.health <= 0. {
                out.finish = true;
                return out;
            }
            unit.dynamic.position
        } else if let Some(body) = state.auxiliary_target() {
            body.position
        } else {
            out.finish = true;
            return out;
        };
        if next.hits == 0
            && view.get(actor).is_none_or(|s| {
                s.is_dead()
                    || s.unit()
                        .is_none_or(|u| u.dynamic.health <= 0. || u.effective().block_cast)
            })
        {
            out.finish = true;
            return out;
        }
        let is_wizard = state.player_identity().is_some()
            || state.as_any().is::<super::player_clone::CloneUnit>();
        next.age += view.dt;
        if let Some(wait) = next.defeat_wait {
            if wait <= view.dt + 1e-9 {
                if !is_wizard {
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::InstantDefeat {
                            source: Some(actor),
                        },
                    });
                    out.spawn.push(Box::new(DefeatVisual {
                        emitter: id,
                        target,
                        position,
                    }));
                }
                out.finish = true;
            } else {
                next.defeat_wait = Some(wait - view.dt);
            }
        } else {
            let first = self.ctx.values["spawn_windup"]
                + if is_wizard {
                    self.ctx.values["first_wizard_delay"]
                } else {
                    self.ctx.values["first_unit_delay"]
                };
            let due = first + self.ctx.values["wizard_interval"] * next.hits as f64;
            if next.age + 1e-9 >= due {
                let damage = if is_wizard {
                    (self.ctx.values["damage"]
                        * self
                            .ctx
                            .values
                            .get("wizard_damage_multiplier")
                            .copied()
                            .unwrap_or(0.5))
                    .round()
                } else {
                    self.ctx.values["damage"]
                        * self
                            .ctx
                            .values
                            .get("unit_damage_multiplier")
                            .copied()
                            .unwrap_or(2.)
                };
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: damage,
                        source: Some(actor),
                    },
                });
                next.hits += 1;
                if is_wizard && next.hits >= 3 {
                    out.finish = true;
                }
                if !is_wizard {
                    next.defeat_wait = Some(self.ctx.values["defeat_delay"]);
                }
            }
        }
        if !out.finish {
            out.own_update = Some(Box::new(next));
        }
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(p) = update.downcast::<Progress>() {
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
struct DefeatVisual {
    emitter: StateId,
    target: StateId,
    position: Point,
}
impl State for DefeatVisual {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let credited = view.events().any(|event| matches!(event, super::CardEvent::DamageResolved { emitter, target, before, after, .. } if *emitter == self.emitter && *target == self.target && *before > 0. && *after <= 0.));
        let defeated = view.events().any(|event| matches!(event, super::CardEvent::UnitDefeated { target, .. } if *target == self.target));
        Outcome {
            finish: true,
            visuals: if credited && defeated {
                vec![VisualEffect {
                    id: 0,
                    kind: "animal_eater_vanish",
                    origin: self.position,
                    direction: Point { x: 0., y: 0. },
                    width: 5.,
                    tick: 0,
                    amount: 0.,
                }]
            } else {
                vec![]
            },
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
