//! A channel and its independent projectiles share one per-cast hit ledger.
//! Projectiles publish immutable contacts at Grade 3; the ledger consumes the
//! complete set at the normal damage Grade 2, including Grade 1 barriers.
use super::{CardEvent, CastContext};
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team,
    VisualEffect,
};
use crate::geometry::{moving_circles_first_contact, Point};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "speed",
        "width",
        "blast_radius",
        "duration",
        "interval",
        "hits",
        "growth",
    ]
    .iter()
    .all(|key| p.get(*key).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["hits"].fract() == 0.
        && p["hits"] <= 1000.
        && p.get("first_delay").is_some_and(|v| {
            v.is_finite()
                && *v >= 0.
                && *v + (p["hits"] - 1.) * p["interval"] <= p["duration"] + 1e-9
        })
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage").is_some_and(|v| v.is_finite() && *v >= 0.)
}
#[derive(Clone)]
struct Progress {
    age: f64,
    emitted: u32,
    started: bool,
    closed: bool,
    last_launch: Option<u64>,
    hits: BTreeMap<StateId, u32>,
}
pub struct Water {
    ctx: CastContext,
    direction: Point,
    progress: Progress,
}
impl Water {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) || ctx.origin.is_none() {
            return None;
        }
        Some(Self {
            direction: Point {
                x: ctx.facing.cos(),
                y: ctx.facing.sin(),
            },
            ctx,
            progress: Progress {
                age: 0.,
                emitted: 0,
                started: false,
                closed: false,
                last_launch: None,
                hits: BTreeMap::new(),
            },
        })
    }
}
impl State for Water {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        !self.progress.closed
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        if self.progress.closed {
            return None;
        }
        let u = view.get(self.ctx.source)?.unit()?;
        let origin = super::source_position(&self.ctx, u.dynamic.position);
        let bounds = view.battlefield_bounds();
        let extent = bounds.max.x - bounds.min.x + bounds.max.y - bounds.min.y + 1.;
        let end =
            crate::geometry::clip_displacement(origin, origin + self.direction * extent, bounds);
        Some(AreaVisual {
            half_angle: None,
            center: origin,
            source: Some(end),
            radius: self.ctx.values["width"] / 2.,
            progress: (self.progress.age / self.ctx.values["duration"]).clamp(0., 1.),
            visual: "water_channel",
            health: None,
            max_health: None,
        })
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut next = self.progress.clone();
        let mut out = Outcome::default();
        let mut impacts: Vec<_> = view
            .events()
            .filter_map(|e| {
                if let CardEvent::WaterImpact {
                    cast,
                    shot,
                    fraction,
                    targets,
                } = e
                {
                    (*cast == id).then_some((*shot, *fraction, targets))
                } else {
                    None
                }
            })
            .collect();
        impacts.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        for (_, _, targets) in impacts {
            for &target in targets {
                let count = next.hits.entry(target).or_insert(0);
                let damage = (self.ctx.values["damage"]
                    * (1. + self.ctx.values["growth"] * f64::from(*count)))
                .round();
                *count = count.saturating_add(1);
                out.operations.push(TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: super::invocation_damage(&self.ctx, damage),
                        source: Some(self.ctx.source),
                    },
                });
            }
        }
        if !next.closed {
            let source = view
                .get(self.ctx.source)
                .filter(|s| !s.is_dead())
                .and_then(|s| s.unit())
                .filter(|u| u.dynamic.health > 0.);
            let bound = super::source_control_bound(&self.ctx);
            let new_cast = next.started
                && bound
                && view.events().any(
                    |e| matches!(e,CardEvent::PlayerCardAccepted(c,_) if c.source==self.ctx.source),
                );
            let knocked = bound
                && source.is_some_and(|u| !u.effective().control_immune)
                && view.iter().any(|(_, s)| {
                    s.as_any()
                        .downcast_ref::<crate::movement::ForcedMove>()
                        .is_some_and(|m| m.target() == self.ctx.source)
                });
            let interrupted = source.is_none()
                || source.is_some_and(|u| bound && u.effective().block_cast)
                || new_cast
                || knocked;
            if interrupted {
                next.closed = true;
            } else if let Some(source) = source {
                if !next.started && bound {
                    out.operations.push(TargetOperation {
                        target: self.ctx.source,
                        operation: Modification::Register {
                            id: 0,
                            value: Modifier::BlockAttack,
                            control: false,
                        },
                    });
                }
                next.started = true;
                next.age += view.dt;
                while next.emitted < self.ctx.values["hits"] as u32
                    && next.age + 1e-9
                        >= self.ctx.values["first_delay"]
                            + self.ctx.values["interval"] * f64::from(next.emitted)
                {
                    let position = super::source_position(&self.ctx, source.dynamic.position);
                    out.spawn.push(Box::new(WaterShot {
                        ctx: self.ctx.clone(),
                        cast: id,
                        shot: next.emitted,
                        position,
                        direction: self.direction,
                    }));
                    next.last_launch = Some(view.tick());
                    next.emitted += 1;
                }
                if next.age + 1e-9 >= self.ctx.values["duration"] {
                    next.closed = true;
                }
            }
            if next.closed && self.progress.started && bound {
                out.operations.push(TargetOperation {
                    target: self.ctx.source,
                    operation: Modification::RemoveModifier { id: 0 },
                });
            }
        }
        let active = view.iter().any(|(_, s)| {
            s.as_any()
                .downcast_ref::<WaterShot>()
                .is_some_and(|shot| shot.cast == id)
        });
        let launched_now = next.last_launch == Some(view.tick());
        if next.closed && !active && !launched_now {
            out.finish = true;
        } else {
            out.own_update = Some(Box::new(next));
        }
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(v) = update.downcast::<Progress>() {
            self.progress = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct WaterShot {
    ctx: CastContext,
    cast: StateId,
    shot: u32,
    position: Point,
    direction: Point,
}
impl State for WaterShot {
    fn grade(&self) -> Grade {
        Grade(3)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((self.position, self.ctx.team, "water_shot"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let intended = self.position + self.direction * (self.ctx.values["speed"] * view.dt);
        let end =
            crate::geometry::clip_displacement(self.position, intended, view.battlefield_bounds());
        let delta = end - self.position;
        let mut first: Option<(f64, StateId)> = None;
        for (id, state) in view.iter() {
            let (team, pos, radius, alive) = if let Some(u) = state.combat_target() {
                (
                    u.team,
                    u.dynamic.position,
                    u.hit_radius,
                    u.dynamic.health > 0.,
                )
            } else if let Some(b) = state.auxiliary_target() {
                (b.team, b.position, b.radius, true)
            } else {
                continue;
            };
            if team == self.ctx.team
                || state.is_dead()
                || !alive
                || view.protected_from(id, self.ctx.team, self.position)
            {
                continue;
            }
            if let Some(t) = moving_circles_first_contact(
                self.position,
                delta,
                pos,
                Point { x: 0., y: 0. },
                self.ctx.values["width"] / 2. + radius,
            ) {
                if first.is_none_or(|(old, old_id)| {
                    t < old - 1e-12 || ((t - old).abs() <= 1e-12 && id < old_id)
                }) {
                    first = Some((t, id));
                }
            }
        }
        if let Some((fraction, _)) = first {
            let center = self.position + delta * fraction;
            let targets = crate::targeting::enemies_in_circle(
                view,
                center,
                self.ctx.team,
                self.ctx.values["blast_radius"],
                Some(self.position),
                |_, _| true,
            );
            Outcome {
                finish: true,
                events: vec![CardEvent::WaterImpact {
                    cast: self.cast,
                    shot: self.shot,
                    // The sweep can be shortened by a wall; normalize contact
                    // to the full Tick, not to the shortened segment.
                    fraction: if view.dt > 0. {
                        fraction * delta.length() / (self.ctx.values["speed"] * view.dt)
                    } else {
                        0.
                    },
                    targets,
                }],
                visuals: vec![VisualEffect {
                    id: 0,
                    kind: "water_impact",
                    origin: center,
                    direction: Point { x: 0., y: 0. },
                    width: self.ctx.values["blast_radius"],
                    tick: 0,
                    amount: 0.,
                }],
                ..Outcome::default()
            }
        } else if (end - intended).length() > 1e-9 {
            Outcome {
                finish: true,
                ..Outcome::default()
            }
        } else {
            Outcome {
                own_update: Some(Box::new(end)),
                ..Outcome::default()
            }
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(v) = update.downcast::<Point>() {
            self.position = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
