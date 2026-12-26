//! Each participating source owns a separately clearable track and its own hits.
use super::{CardEvent, CastContext, Invocation};
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, PlayerState, State, StateId,
    TargetOperation, Team,
};
use crate::geometry::{oriented_rect_circle_intersect, Point};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "length",
        "width",
        "delay",
        "stun_duration",
        "falloff",
        "minimum_multiplier",
        "max_markers",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["minimum_multiplier"] <= 1.
        && p["falloff"] <= 1.
        && p["max_markers"].fract() == 0.
        && p["max_markers"] <= 32.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage").is_some_and(|v| v.is_finite() && *v >= 0.)
}
pub struct MultiIce(CastContext);
impl MultiIce {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (ctx.origin.is_some() && valid(&ctx.values) && values(&ctx.values)).then_some(Self(ctx))
    }
}
impl State for MultiIce {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut sources = vec![(self.0.source, self.0.origin.unwrap(), false, false)];
        if self.0.invocation == Invocation::PlayerCard {
            let mut clones: Vec<_> = view
                .iter()
                .filter_map(|(id, s)| {
                    let clone = s
                        .as_any()
                        .downcast_ref::<super::player_clone::CloneUnit>()?;
                    let context = clone.effect_context()?;
                    let unit = clone.unit()?;
                    (context.source == self.0.source
                        && !clone.is_dead()
                        && unit.dynamic.health > 0.)
                        .then_some((id, unit.dynamic.position, true, false))
                })
                .collect();
            clones.sort_by_key(|s| s.0);
            sources.extend(clones);
        }
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        if self.0.invocation == Invocation::PlayerCard {
            let mut markers: Vec<_> = view
                .iter()
                .filter_map(|(id, s)| {
                    let marker = s.as_any().downcast_ref::<Marker>()?;
                    (marker.owner == self.0.owner
                        && marker.reserved
                            == self
                                .0
                                .runtime
                                .multi_ice_accept_tick
                                .map(|t| (self.0.source, t))
                        && marker.reserved.is_some()
                        && !s.is_dead())
                    .then_some((id, marker.position))
                })
                .collect();
            markers.sort_by(|a, b| {
                a.1.distance_squared(self.0.target)
                    .total_cmp(&b.1.distance_squared(self.0.target))
                    .then(a.0.cmp(&b.0))
            });
            for (marker, position) in markers
                .into_iter()
                .take(self.0.values["max_markers"] as usize)
            {
                sources.push((marker, position, true, true));
            }
        }
        for (order, (source, origin, derived, marker_source)) in sources.into_iter().enumerate() {
            let mut ctx = self.0.clone();
            ctx.source = source;
            ctx.origin = Some(origin);
            if derived {
                ctx.invocation = Invocation::Effect;
                // This is the original spell's one effect, not a new player cast.
                ctx.inherit_red_damage();
            }
            let direction = (ctx.target - origin).normalized().unwrap_or(Point {
                x: ctx.facing.cos(),
                y: ctx.facing.sin(),
            });
            out.spawn.push(Box::new(Track {
                ctx,
                batch: id,
                order,
                origin,
                direction,
                marker_source,
                phase: Phase::Waiting(self.0.values["delay"]),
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
#[derive(Clone)]
enum Phase {
    Waiting(f64),
    Verify(BTreeSet<StateId>),
}
struct Track {
    ctx: CastContext,
    batch: StateId,
    order: usize,
    origin: Point,
    direction: Point,
    marker_source: bool,
    phase: Phase,
}
impl Track {
    fn intersects(&self, position: Point, radius: f64) -> bool {
        let length = self.ctx.values["length"];
        if (position - self.origin).dot(self.direction) > length + 1e-9 {
            return false;
        }
        oriented_rect_circle_intersect(
            self.origin + self.direction * (length * 0.5),
            Point {
                x: length * 0.5,
                y: self.ctx.values["width"] * 0.5,
            },
            self.direction.y.atan2(self.direction.x),
            position,
            radius,
        )
    }
}
impl State for Track {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn area_visual(&self, _: &BattleView<'_>) -> Option<AreaVisual> {
        if let Phase::Waiting(left) = self.phase {
            Some(AreaVisual {
                half_angle: None,
                center: self.origin,
                radius: self.ctx.values["width"] * 0.5,
                progress: (1. - left / self.ctx.values["delay"]).clamp(0., 1.),
                visual: "multi_ice",
                health: None,
                max_health: None,
                source: Some(self.origin + self.direction * self.ctx.values["length"]),
            })
        } else {
            None
        }
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        if self.marker_source
            && matches!(self.phase, Phase::Waiting(_))
            && view.get(self.ctx.source).is_none()
        {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        match &self.phase {
            Phase::Waiting(left) if *left > view.dt + 1e-9 => Outcome {
                own_update: Some(Box::new(Phase::Waiting(left - view.dt))),
                ..Outcome::default()
            },
            Phase::Waiting(_) => {
                let mut out = Outcome::default();
                let mut hit = BTreeSet::new();
                for (target, state) in view.iter() {
                    let unit = state.combat_target();
                    let (team, position, radius, alive) = if let Some(unit) = unit {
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
                        || !self.intersects(position, radius)
                        || view.protected_from(target, self.ctx.team, self.origin)
                    {
                        continue;
                    }
                    let rank = view
                        .iter()
                        .filter_map(|(_, s)| s.as_any().downcast_ref::<Track>())
                        .filter(|t| {
                            t.batch == self.batch
                                && (!t.marker_source || view.get(t.ctx.source).is_some())
                                && t.order < self.order
                                && matches!(t.phase, Phase::Waiting(_))
                                && t.intersects(position, radius)
                                && !view.protected_from(target, t.ctx.team, t.origin)
                        })
                        .count();
                    let multiplier = (1. - self.ctx.values["falloff"] * rank as f64)
                        .max(self.ctx.values["minimum_multiplier"]);
                    out.operations.push(TargetOperation {
                        target,
                        operation: Modification::Damage {
                            amount: super::invocation_damage(
                                &self.ctx,
                                (self.ctx.values["damage"] * multiplier).round(),
                            ),
                            source: Some(self.ctx.source),
                        },
                    });
                    if rank > 0 && unit.is_some_and(|unit| !unit.effective().control_immune) {
                        out.spawn.push(Box::new(super::freezing_zone::IceStun::new(
                            target,
                            self.ctx.values["stun_duration"],
                        )));
                    }
                    if !state.as_any().is::<super::afterimage::Afterimage>() {
                        hit.insert(target);
                    }
                }
                if self.marker_source {
                    out.operations.push(TargetOperation {
                        target: self.ctx.source,
                        operation: Modification::Clear,
                    });
                }
                out.own_update = Some(Box::new(Phase::Verify(hit)));
                out
            }
            Phase::Verify(hit) => {
                let mut out = Outcome {
                    finish: true,
                    ..Outcome::default()
                };
                let still_owned = view
                    .iter()
                    .filter_map(|(_, s)| s.as_any().downcast_ref::<PlayerState>())
                    .any(|p| {
                        p.player_id == self.ctx.owner
                            && p.data.deck.iter().any(|c| c.kind == "multi_ice")
                    });
                if !still_owned {
                    return out;
                }
                let mut awarded = BTreeSet::new();
                for event in view.events() {
                    let (target, position) = match event {
                        CardEvent::AuxiliaryTargetDefeated {
                            emitter,
                            target,
                            position,
                            ..
                        } if *emitter == id => (*target, *position),
                        CardEvent::DamageResolved {
                            emitter,
                            target,
                            before,
                            after,
                            credit_eligible: true,
                            ..
                        } if *emitter == id
                            && *before > 0.
                            && *after <= 0.
                            && !view.get(*target).is_some_and(|s| {
                                !s.is_dead() && s.unit().is_some_and(|u| u.dynamic.health > 0.)
                            }) =>
                        {
                            let Some(position) = view.events().find_map(|e| match e {
                                CardEvent::UnitDefeated {
                                    target: v,
                                    position,
                                } if v == target => Some(*position),
                                _ => None,
                            }) else {
                                continue;
                            };
                            (*target, position)
                        }
                        _ => continue,
                    };
                    if !hit.contains(&target) || !awarded.insert(target) {
                        continue;
                    }
                    out.spawn.push(Box::new(Marker {
                        owner: self.ctx.owner,
                        team: self.ctx.team,
                        position,
                        remaining: None,
                        reserved: None,
                    }));
                }
                out
            }
        }
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<Phase>() {
            self.phase = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Marker {
    owner: usize,
    team: Team,
    position: Point,
    remaining: Option<f64>,
    reserved: Option<(StateId, u64)>,
}
#[cfg(test)]
pub(crate) fn test_marker(owner: usize, team: Team, position: Point) -> Box<dyn State> {
    Box::new(Marker {
        owner,
        team,
        position,
        remaining: None,
        reserved: None,
    })
}
impl State for Marker {
    fn grade(&self) -> Grade {
        Grade(1)
    }
    fn position(&self) -> Option<Point> {
        Some(self.position)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((
            self.position,
            self.team,
            if self.remaining.is_some() {
                "multi_ice_snowman"
            } else {
                "multi_ice_marker"
            },
        ))
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        if let Some(left) = self.remaining {
            if left <= view.dt + 1e-9 {
                return Outcome {
                    finish: true,
                    ..Outcome::default()
                };
            }
            return Outcome {
                own_update: Some(Box::new((Some(left - view.dt), self.reserved))),
                ..Outcome::default()
            };
        }
        let selected = view.events().find_map(|event| match event {
            CardEvent::PlayerCardAccepted(context, windup)
                if context.effect_id == "multi_ice" && context.owner == self.owner =>
            {
                let key = (self.position.distance_squared(context.target), id);
                let rank = view
                    .iter()
                    .filter_map(|(other_id, state)| {
                        let other = state.as_any().downcast_ref::<Marker>()?;
                        (other.owner == self.owner && other.remaining.is_none() && !state.is_dead())
                            .then_some((other.position.distance_squared(context.target), other_id))
                    })
                    .filter(|other| other.0.total_cmp(&key.0).then(other.1.cmp(&key.1)).is_lt())
                    .count();
                (rank < context.values["max_markers"] as usize).then_some((
                    context.source,
                    *windup,
                    context.values["delay"],
                ))
            }
            _ => None,
        });
        if let Some((source, windup, delay)) = selected {
            Outcome {
                own_update: Some(Box::new((
                    Some(windup + delay + view.dt * 4.),
                    Some((source, view.tick())),
                ))),
                ..Outcome::default()
            }
        } else {
            Outcome::default()
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(value) = update.downcast::<(Option<f64>, Option<(StateId, u64)>)>() {
            (self.remaining, self.reserved) = *value;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
