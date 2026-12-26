//! Follower whose independent sparks react to allied committed damage.
use super::{CardEvent, CastContext};
use crate::attack::{advance_timing_configured, effective_attack_rate, AttackPhase, AttackTiming};
use crate::attributes::{BaseAttributes, Modifiers};
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation, Team, Unit,
    UnitDynamic, UnitKind, VisualEffect, UNIT_GRADE,
};
use crate::geometry::Point;
use rand::{Rng, SeedableRng};
use std::{any::Any, collections::BTreeMap};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "follow_speed",
        "slot1_x",
        "slot1_y",
        "slot2_x",
        "spark_speed",
        "spark_radius",
        "assault_radius",
        "assault_time",
        "takeoff_delay",
        "fixed_cycle",
        "variable_cycle",
        "summon_team_limit",
        "summon_limit_owner",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["summon_team_limit"] == 2.
        && p["summon_limit_owner"] == 1.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["max_hp", "spark_damage", "assault_damage"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
#[derive(Clone)]
enum Phase {
    Following,
    Waiting(f64),
    Airborne,
}
#[derive(Clone)]
struct Progress {
    attack: AttackPhase,
    charge: u8,
    phase: Phase,
    seed: u64,
}
pub struct Dragon {
    ctx: CastContext,
    unit: Unit,
    progress: Progress,
}
impl Dragon {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let p = &ctx.values;
        let unit = Unit {
            base: BaseAttributes {
                max_health: p["max_hp"],
                move_speed: p["follow_speed"],
                attack_speed: 1.,
                attack_damage: 0.,
                attack_range: 0.,
            },
            dynamic: UnitDynamic {
                position: ctx.target,
                facing: ctx.facing,
                health: p["max_hp"],
            },
            modifiers: Modifiers::default(),
            team: ctx.team,
            kind: UnitKind::Animal,
            height: Height::Ground,
            hit_radius: p["radius"],
        };
        let seed =
            ctx.instance_id.unwrap_or(0) ^ (ctx.owner as u64).wrapping_mul(0x9e3779b97f4a7c15);
        Some(Self {
            ctx,
            unit,
            progress: Progress {
                attack: AttackPhase::Ready,
                charge: 0,
                phase: Phase::Following,
                seed,
            },
        })
    }
    fn desired(&self, id: StateId, view: &BattleView<'_>) -> Point {
        if !matches!(self.progress.phase, Phase::Following) || self.unit.effective().block_move {
            return Point { x: 0., y: 0. };
        }
        let Some(owner) = view.get(self.ctx.source).and_then(|s| s.unit()) else {
            return Point { x: 0., y: 0. };
        };
        let index = view
            .iter()
            .filter(|(_, s)| {
                s.as_any().downcast_ref::<Dragon>().is_some_and(|d| {
                    d.ctx.owner == self.ctx.owner && !s.is_dead() && d.unit.dynamic.health > 0.
                })
            })
            .take_while(|(other, _)| *other != id)
            .count();
        let sign = if self.ctx.team == Team::A { 1. } else { -1. };
        let p = &self.ctx.values;
        let offset = if index == 0 {
            Point {
                x: -sign * p["slot1_x"],
                y: p["slot1_y"],
            }
        } else {
            Point {
                x: -sign * p["slot2_x"],
                y: 0.,
            }
        };
        let goal = view
            .battlefield_bounds()
            .clamp(owner.dynamic.position + offset);
        let delta = goal - self.unit.dynamic.position;
        let distance = delta.length();
        if distance <= 1e-9 {
            return Point { x: 0., y: 0. };
        }
        delta
            * (distance.min(
                self.unit.base.move_speed * self.unit.effective().move_speed_multiplier * view.dt,
            ) / distance)
    }
}
impl State for Dragon {
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn unit(&self) -> Option<&Unit> {
        Some(&self.unit)
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        Some(&mut self.unit)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn unit_visual_name(&self) -> Option<&'static str> {
        Some(match self.progress.charge {
            0 => "小龙 0/5",
            1 => "小龙 1/5",
            2 => "小龙 2/5",
            3 => "小龙 3/5",
            4 => "小龙 4/5",
            _ => "小龙 5/5",
        })
    }
    fn collision_profile(
        &self,
        _: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        Some(crate::collision::Profile {
            radius: self.unit.hit_radius,
            placement_radius: Some(self.unit.hit_radius),
            separates: true,
            accepts_displacement: true,
            special_stationary: false,
        })
    }
    fn autonomous_displacement(&self, id: StateId, view: &BattleView<'_>) -> Point {
        self.desired(id, view)
    }
    fn collision_committed_update(&self, v: Box<dyn Any + Send>) -> Box<dyn Any + Send> {
        match v.downcast::<(Point, f64, Progress, Height)>() {
            Ok(v) => Box::new((self.unit.dynamic.position, v.1, v.2, v.3)),
            Err(v) => v,
        }
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut next = self.progress.clone();
        let mut out = Outcome::default();
        let delta = self.desired(id, view);
        let pos = view
            .battlefield_bounds()
            .clamp(self.unit.dynamic.position + delta);
        let face = delta
            .normalized()
            .map_or(self.unit.dynamic.facing, |d| d.y.atan2(d.x));
        let mut height = self.unit.height;
        match self.progress.phase {
            Phase::Following => {
                let target = view.events().find_map(|event| {
                    let CardEvent::OwnedDamage {
                        owner,
                        target,
                        target_team,
                        health_loss,
                        source_effect,
                        ..
                    } = event
                    else {
                        return None;
                    };
                    if *health_loss <= 0.
                        || *target_team == self.ctx.team
                        || source_effect.as_deref() == Some("spark_shooting_dragon")
                    {
                        return None;
                    }
                    view.iter()
                        .any(|(_, state)| {
                            state.player_identity() == Some(*owner)
                                && state.unit().is_some_and(|u| u.team == self.ctx.team)
                        })
                        .then_some(*target)
                });
                let p = &self.ctx.values;
                let timing = AttackTiming::cycle(
                    0.,
                    p["fixed_cycle"] + p["variable_cycle"],
                    p["fixed_cycle"],
                );
                let rate = effective_attack_rate(
                    self.unit.base.attack_speed,
                    self.unit.effective().attack_speed_multiplier,
                );
                let (attack, shot) = advance_timing_configured(
                    self.progress.attack.clone(),
                    target,
                    self.unit.effective().block_attack,
                    rate,
                    view.dt,
                    timing,
                );
                next.attack = attack;
                if let Some(target) = shot {
                    if let Some(last) = view.get(target).and_then(|s| s.position()) {
                        out.spawn.push(Box::new(Flame {
                            ctx: self.ctx.clone(),
                            source: id,
                            target,
                            last,
                            position: self.unit.dynamic.position,
                            speed: p["spark_speed"],
                            radius: p["spark_radius"],
                            damage: p["spark_damage"],
                            clear_source: false,
                        }));
                        next.charge += 1;
                        if next.charge >= 5 {
                            next.phase = Phase::Waiting(p["takeoff_delay"]);
                        }
                    }
                }
            }
            Phase::Waiting(remaining) => {
                if remaining > view.dt + 1e-9 {
                    next.phase = Phase::Waiting(remaining - view.dt);
                } else {
                    let candidates = crate::targeting::ranked_combat_targets(
                        view,
                        self.unit.dynamic.position,
                        self.unit.team,
                        f64::MAX,
                        |_, _| true,
                        |kind| match kind {
                            UnitKind::Player => 0,
                            UnitKind::Animal => 1,
                            _ => 2,
                        },
                    );
                    let first = candidates
                        .iter()
                        .find(|c| matches!(c.kind, UnitKind::Player | UnitKind::Animal));
                    if let Some(first) = first {
                        let kind = first.kind;
                        let eligible: Vec<_> =
                            candidates.iter().filter(|c| c.kind == kind).collect();
                        let mut rng = rand::rngs::StdRng::seed_from_u64(next.seed);
                        let target = eligible[rng.random_range(0..eligible.len())].id;
                        if let Some(last) = view.get(target).and_then(|s| s.position()) {
                            let distance = self.unit.dynamic.position.distance(last);
                            out.spawn.push(Box::new(Flame {
                                ctx: self.ctx.clone(),
                                source: id,
                                target,
                                last,
                                position: self.unit.dynamic.position,
                                speed: (distance / self.ctx.values["assault_time"]).max(1.),
                                radius: self.ctx.values["assault_radius"],
                                damage: self.ctx.values["assault_damage"],
                                clear_source: true,
                            }));
                            next.seed = rng.random();
                            next.phase = Phase::Airborne;
                            height = Height::Air;
                        }
                    }
                }
            }
            Phase::Airborne => {}
        }
        out.own_update = Some(Box::new((pos, face, next, height)));
        out
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<(Point, f64, Progress, Height)>() {
            (
                self.unit.dynamic.position,
                self.unit.dynamic.facing,
                self.progress,
                self.unit.height,
            ) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Flame {
    ctx: CastContext,
    source: StateId,
    target: StateId,
    last: Point,
    position: Point,
    speed: f64,
    radius: f64,
    damage: f64,
    clear_source: bool,
}
impl State for Flame {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((
            self.position,
            self.ctx.team,
            if self.clear_source {
                "chinese_dragon_assault"
            } else {
                "dragon_orb"
            },
        ))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let last = view
            .get(self.target)
            .filter(|s| !s.is_dead())
            .and_then(|s| {
                s.unit()
                    .filter(|u| u.dynamic.health > 0.)
                    .map(|u| u.dynamic.position)
                    .or_else(|| s.auxiliary_target().map(|u| u.position))
            })
            .unwrap_or(self.last);
        let d = last - self.position;
        let n = d.length();
        if n <= self.speed * view.dt + 1e-9 {
            let mut out = Outcome {
                operations: crate::targeting::enemies_in_circle(
                    view,
                    last,
                    self.ctx.team,
                    self.radius,
                    Some(self.position),
                    |_, _| true,
                )
                .into_iter()
                .map(|target| TargetOperation {
                    target,
                    operation: Modification::Damage {
                        amount: self.damage,
                        source: Some(self.source),
                    },
                })
                .collect(),
                visuals: vec![VisualEffect {
                    id: 0,
                    kind: "dragon_fire_impact",
                    origin: last,
                    direction: Point { x: 0., y: 0. },
                    width: self.radius,
                    tick: 0,
                    amount: 0.,
                }],
                finish: true,
                ..Outcome::default()
            };
            if self.clear_source {
                out.operations.push(TargetOperation {
                    target: self.source,
                    operation: Modification::Clear,
                });
            }
            out
        } else {
            Outcome {
                own_update: Some(Box::new((
                    self.position + d * (self.speed * view.dt / n),
                    last,
                ))),
                ..Outcome::default()
            }
        }
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        if let Ok(v) = v.downcast::<(Point, Point)>() {
            (self.position, self.last) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
