//! Charged directional rush; the committed rush remains independent of its caster.
use super::{CardEvent, CastContext};
use crate::battle::{
    AreaVisual, BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation,
    UnitKind,
};
use crate::geometry::{moving_circles_first_contact, Point};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "charge_duration",
        "speed",
        "half_width",
        "stun_duration",
        "push_distance",
        "push_duration",
        "secondary_multiplier",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["secondary_multiplier"] <= 1.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage").is_some_and(|v| v.is_finite() && *v >= 0.)
}
pub struct Charge {
    ctx: CastContext,
    direction: Point,
    age: f64,
    started: bool,
    pending: Option<(f64, u8)>,
}
impl Charge {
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
            age: 0.,
            started: false,
            pending: None,
        })
    }
}
impl State for Charge {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        let unit = view.get(self.ctx.source)?.unit()?;
        let start = super::source_position(&self.ctx, unit.dynamic.position);
        let bounds = view.battlefield_bounds();
        let extent = bounds.max.x - bounds.min.x + bounds.max.y - bounds.min.y + 1.;
        let end =
            crate::geometry::clip_displacement(start, start + self.direction * extent, bounds);
        Some(AreaVisual {
            half_angle: None,
            center: start,
            source: Some(end),
            radius: self.ctx.values["half_width"],
            progress: (self.age / self.ctx.values["charge_duration"]).min(1.),
            visual: "boar_charge",
            health: None,
            max_health: None,
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(source) = view
            .get(self.ctx.source)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let mut direction = self.direction;
        let mut clicked = false;
        let mut teleport = false;
        if self.started && self.pending.is_none() && super::source_control_bound(&self.ctx) {
            for event in view.events() {
                if let CardEvent::PlayerMoveIntent {
                    owner,
                    delta,
                    source,
                    teleport: is_teleport,
                } = event
                {
                    if *owner == self.ctx.owner {
                        if let Some(d) = delta.normalized() {
                            direction = d;
                        }
                        clicked |= matches!(
                            *source,
                            crate::battle::MoveSource::GroundClick
                                | crate::battle::MoveSource::HudTap
                        );
                        teleport |=
                            *is_teleport && *source == crate::battle::MoveSource::GroundClick;
                    }
                }
            }
        }
        let interrupted = self.started
            && view.events().any(
                |e| matches!(e,CardEvent::PlayerCardAccepted(c,_) if c.source==self.ctx.source),
            );
        let age = self
            .pending
            .map(|p| p.0)
            .unwrap_or_else(|| (self.age + view.dt).min(self.ctx.values["charge_duration"]));
        if let Some((age, remaining)) = self.pending.filter(|p| p.1 > 0) {
            return Outcome {
                own_update: Some(Box::new((age, true, direction, Some((age, remaining - 1))))),
                ..Outcome::default()
            };
        }
        if self.pending.is_some()
            || interrupted
            || (!clicked && age + 1e-9 >= self.ctx.values["charge_duration"])
        {
            let full = age + 1e-9 >= self.ctx.values["charge_duration"];
            let damage = (self.ctx.values["damage"] * (1. + age).min(3.)).round();
            return Outcome {
                finish: true,
                spawn: vec![Box::new(Rush {
                    ctx: self.ctx.clone(),
                    position: super::source_position(&self.ctx, source.dynamic.position),
                    direction,
                    damage,
                    full,
                    hit: BTreeSet::new(),
                })],
                ..Outcome::default()
            };
        }
        Outcome {
            own_update: Some(Box::new((
                age,
                true,
                direction,
                clicked.then_some((age, u8::from(teleport))),
            ))),
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, bool, Point, Option<(f64, u8)>)>() {
            (self.age, self.started, self.direction, self.pending) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Rush {
    ctx: CastContext,
    position: Point,
    direction: Point,
    damage: f64,
    full: bool,
    hit: BTreeSet<StateId>,
}
impl State for Rush {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn moving_visual(&self) -> Option<(Point, crate::battle::Team, &'static str)> {
        Some((self.position, self.ctx.team, "boar_rush"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let bounds = view.battlefield_bounds();
        let next = crate::geometry::clip_displacement(
            self.position,
            self.position + self.direction * (self.ctx.values["speed"] * view.dt),
            bounds,
        );
        let delta = next - self.position;
        let mut contacts: Vec<_> = view
            .iter()
            .filter_map(|(id, s)| {
                if self.hit.contains(&id) || s.is_dead() {
                    return None;
                }
                let (team, height, pos, radius) =
                    if let Some(u) = s.combat_target().filter(|u| u.dynamic.health > 0.) {
                        (u.team, u.height, u.dynamic.position, u.hit_radius)
                    } else {
                        let u = s.auxiliary_target()?;
                        (u.team, u.height, u.position, u.radius)
                    };
                if team == self.ctx.team
                    || height != Height::Ground
                    || view.protected_from(id, self.ctx.team, self.position)
                {
                    return None;
                }
                moving_circles_first_contact(
                    self.position,
                    delta,
                    pos,
                    Point { x: 0., y: 0. },
                    self.ctx.values["half_width"] + radius,
                )
                .map(|t| (t, id, pos))
            })
            .collect();
        contacts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut out = Outcome::default();
        let mut hit = self.hit.clone();
        for (_, target, pos) in contacts {
            let amount = if hit.is_empty() {
                self.damage
            } else {
                self.damage * self.ctx.values["secondary_multiplier"]
            };
            hit.insert(target);
            out.operations.push(TargetOperation {
                target,
                operation: Modification::Damage {
                    amount,
                    source: Some(self.ctx.source),
                },
            });
            if let Some(u) = view.get(target).and_then(|s| s.unit()) {
                if !u.effective().control_immune {
                    out.spawn.push(Box::new(super::status::Stun::new(
                        target,
                        self.ctx.values["stun_duration"],
                    )));
                    if self.full {
                        if let Some(m) = crate::movement::ForcedMove::new(
                            target,
                            pos,
                            pos + self.direction * self.ctx.values["push_distance"],
                            self.ctx.values["push_duration"],
                        ) {
                            let m = m.relative().with_source(self.ctx.owner, "charging_pig");
                            out.spawn.push(Box::new(if u.kind == UnitKind::Player {
                                m.within_own_half()
                            } else {
                                m
                            }));
                        }
                    }
                }
            }
        }
        out.finish = delta.length() + 1e-9 < self.ctx.values["speed"] * view.dt;
        if !out.finish {
            out.own_update = Some(Box::new((next, hit)));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Point, BTreeSet<StateId>)>() {
            (self.position, self.hit) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
