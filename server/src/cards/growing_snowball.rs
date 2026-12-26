//! Rolling, growing projectile and independently-lived slowing snow area.
use super::CastContext;
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation,
    Team, UnitKind,
};
use crate::geometry::{circles_intersect, growing_circle_first_contact, Point};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "speed",
        "max_distance",
        "hit_radius",
        "hit_growth",
        "blast_radius",
        "blast_growth",
        "air_distance",
        "band_distance",
        "band_growth",
        "max_bands",
        "push_distance",
        "push_duration",
        "snow_delay",
        "snow_duration",
        "snow_radius_base",
        "slow_multiplier",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v >= 0.))
        && [
            "speed",
            "max_distance",
            "hit_radius",
            "blast_radius",
            "band_distance",
            "push_duration",
            "snow_duration",
        ]
        .iter()
        .all(|k| p[*k] > 0.)
        && p["slow_multiplier"] > 0.
        && p["slow_multiplier"] <= 1.
        && p["max_bands"].fract() == 0.
        && p["max_bands"] <= 1000.
        && p.get("max_damage_multiplier")
            .is_none_or(|v| v.is_finite() && *v >= 1.)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("damage").is_some_and(|v| v.is_finite() && *v >= 0.)
}
pub struct Snowball {
    ctx: CastContext,
    position: Point,
    direction: Point,
    distance: f64,
}
impl Snowball {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let position = ctx.origin?;
        let direction = (ctx.target - position).normalized().unwrap_or(Point {
            x: ctx.facing.cos(),
            y: ctx.facing.sin(),
        });
        Some(Self {
            ctx,
            position,
            direction,
            distance: 0.,
        })
    }
}
impl State for Snowball {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((self.position, self.ctx.team, "growing_snowball"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let p = &self.ctx.values;
        let length = (p["speed"] * view.dt).min((p["max_distance"] - self.distance).max(0.));
        let intended = self.position + self.direction * length;
        let end =
            crate::geometry::clip_displacement(self.position, intended, view.battlefield_bounds());
        let delta = end - self.position;
        let travel = delta.length();
        let mut first: Option<(f64, StateId)> = None;
        for (id, state) in view.iter() {
            let (team, height, position, hit_radius, alive) =
                if let Some(unit) = state.combat_target() {
                    (
                        unit.team,
                        unit.height,
                        unit.dynamic.position,
                        unit.hit_radius,
                        unit.dynamic.health > 0.,
                    )
                } else if let Some(body) = state.auxiliary_target() {
                    (body.team, body.height, body.position, body.radius, true)
                } else {
                    continue;
                };
            if state.is_dead()
                || !alive
                || team == self.ctx.team
                || view.protected_from(id, self.ctx.team, self.position)
            {
                continue;
            }
            let t0 = if height == Height::Air && self.distance < p["air_distance"] {
                if travel <= 0. {
                    continue;
                }
                ((p["air_distance"] - self.distance) / travel).max(0.)
            } else {
                0.
            };
            if t0 > 1. {
                continue;
            }
            let start = self.position + delta * t0;
            let rest = delta * (1. - t0);
            let radius =
                p["hit_radius"] + p["hit_growth"] * (self.distance + travel * t0) + hit_radius;
            if let Some(local) = growing_circle_first_contact(
                start,
                rest,
                position,
                radius,
                p["hit_growth"] * travel * (1. - t0),
            ) {
                let t = t0 + (1. - t0) * local;
                if first.is_none_or(|(old, old_id)| {
                    t < old - 1e-12 || ((t - old).abs() <= 1e-12 && id < old_id)
                }) {
                    first = Some((t, id));
                }
            }
        }
        let expired = self.distance + travel + 1e-9 >= p["max_distance"] || travel + 1e-9 < length;
        if first.is_none() && !expired {
            return Outcome {
                own_update: Some(Box::new((end, self.distance + travel))),
                ..Outcome::default()
            };
        }
        let t = first.map_or(1., |(t, _)| t);
        let center = self.position + delta * t;
        let distance = self.distance + travel * t;
        let bands =
            ((distance / p["band_distance"] + 1e-9).floor() as u32).min(p["max_bands"] as u32);
        let amount = super::invocation_damage(
            &self.ctx,
            (p["damage"]
                * (1. + p["band_growth"] * bands as f64)
                    .min(p.get("max_damage_multiplier").copied().unwrap_or(4.)))
            .round(),
        );
        let radius = p["blast_radius"] + p["blast_growth"] * distance;
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        for target in crate::targeting::enemies_in_circle(
            view,
            center,
            self.ctx.team,
            radius,
            Some(self.position),
            |_, height| height == Height::Ground || distance + 1e-9 >= p["air_distance"],
        ) {
            out.operations.push(TargetOperation {
                target,
                operation: Modification::Damage {
                    amount,
                    source: Some(self.ctx.source),
                },
            });
            let Some(unit) = view.get(target).and_then(|s| s.unit()) else {
                continue;
            };
            if unit.effective().control_immune {
                continue;
            }
            let direction = (unit.dynamic.position - center)
                .normalized()
                .unwrap_or(self.direction);
            if let Some(motion) = crate::movement::ForcedMove::new(
                target,
                unit.dynamic.position,
                unit.dynamic.position + direction * p["push_distance"],
                p["push_duration"],
            ) {
                let motion = motion
                    .relative()
                    .with_source(self.ctx.owner, "growing_snowball");
                let motion = if unit.kind == UnitKind::Player {
                    motion.within_own_half()
                } else {
                    motion
                };
                out.spawn.push(Box::new(motion));
            }
        }
        out.spawn.push(Box::new(SnowArea {
            center,
            team: self.ctx.team,
            radius: p["snow_radius_base"] + self.ctx.level as f64,
            delay: p["snow_delay"],
            duration: p["snow_duration"],
            slow: p["slow_multiplier"],
            age: 0.,
            affected: BTreeSet::new(),
        }));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Point, f64)>() {
            (self.position, self.distance) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct SnowArea {
    center: Point,
    team: Team,
    radius: f64,
    delay: f64,
    duration: f64,
    slow: f64,
    age: f64,
    affected: BTreeSet<StateId>,
}
impl State for SnowArea {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn position(&self) -> Option<Point> {
        Some(self.center)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((self.center, self.team, "snowball_snowman"))
    }
    fn area_visual(&self, _: &BattleView<'_>) -> Option<AreaVisual> {
        (self.age >= self.delay && self.age < self.delay + self.duration).then_some(AreaVisual {
            half_angle: None,
            center: self.center,
            radius: self.radius,
            progress: 0.,
            visual: "snow_area",
            health: None,
            max_health: None,
            source: None,
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let age = self.age + view.dt;
        let mut out = Outcome::default();
        let mut inside = BTreeSet::new();
        if age >= self.delay && age < self.delay + self.duration {
            for (id, state) in view.iter() {
                let Some(unit) = state.unit() else { continue };
                if state.is_dead()
                    || unit.dynamic.health <= 0.
                    || unit.team == self.team
                    || !circles_intersect(
                        self.center,
                        self.radius,
                        unit.dynamic.position,
                        unit.hit_radius,
                    )
                {
                    continue;
                }
                inside.insert(id);
                out.operations.push(TargetOperation {
                    target: id,
                    operation: Modification::Register {
                        id: 0,
                        value: Modifier::GroupedMoveSpeed {
                            group: ("growing_snowball", 0),
                            multiplier: self.slow,
                        },
                        control: true,
                    },
                });
            }
        }
        for &target in self.affected.difference(&inside) {
            out.operations.push(TargetOperation {
                target,
                operation: Modification::RemoveModifier { id: 0 },
            });
        }
        if age >= self.delay + self.duration {
            out.finish = true;
        } else {
            out.own_update = Some(Box::new((age, inside)));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(f64, BTreeSet<StateId>)>() {
            (self.age, self.affected) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
