//! Projectile policies and simultaneous event resolution.
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team,
};
use crate::geometry::{moving_circles_first_contact, Point};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

#[derive(Clone, Copy, Debug)]
pub enum Movement {
    Tracking(StateId),
    Direction(Point),
    Destination(Point),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interception {
    None,
    NormalAttack,
}
#[derive(Clone, Copy, Debug)]
pub enum HitPolicy {
    TargetOnly,
    EnemyUnits { piercing: bool },
    None,
}
/// An independent State: source may no longer exist. Direction is normalized at evaluation.
pub struct Projectile {
    pub position: Point,
    pub visual: &'static str,
    pub team: Team,
    pub source: Option<StateId>,
    pub speed: f64,
    pub movement: Movement,
    pub hit: HitPolicy,
    pub damage: f64,
    /// Attack-scoped additive damage, kept separate until this projectile hits.
    pub attack_bonus: f64,
    pub basic_attack: bool,
    /// True only for the wizard's primary basic-attack projectile.
    pub primary_attack: bool,
    pub interception: Interception,
    pub intercept_radius: f64,
    pub unit_radius: f64,
    pub remaining: f64,
    pub grade: Grade,
    pub arrival_effect: Option<(StateId, f64)>,
    pub already_hit: BTreeSet<StateId>,
}
#[derive(Clone)]
pub struct Motion {
    start: Point,
    delta: Point,
    end_time: f64,
    finish_at_end: bool,
    arrived: bool,
    arrival_effect: Option<(StateId, f64)>,
    team: Team,
    source: Option<StateId>,
    damage: f64,
    attack_bonus: f64,
    interception: Interception,
    intercept_radius: f64,
    unit_radius: f64,
    hit: HitPolicy,
    target: Option<StateId>,
    remaining: f64,
    already_hit: BTreeSet<StateId>,
}
struct ProjectileUpdate {
    position: Point,
    remaining: f64,
    already_hit: BTreeSet<StateId>,
}
impl Projectile {
    /// Test profile; caller supplies the independent target and source IDs.
    pub fn normal_tracking(
        config: &crate::battle::BattleConfig,
        start: Point,
        target_position: Point,
        target: StateId,
        team: Team,
        source: Option<StateId>,
        lifetime: f64,
        grade: Grade,
    ) -> Self {
        Self::tracking_with_damage(
            config,
            start,
            target_position,
            target,
            team,
            source,
            lifetime,
            grade,
            config.test_projectile_damage,
            0.0,
        )
    }
    pub fn tracking_with_damage(
        config: &crate::battle::BattleConfig,
        start: Point,
        target_position: Point,
        target: StateId,
        team: Team,
        source: Option<StateId>,
        lifetime: f64,
        grade: Grade,
        damage: f64,
        unit_radius: f64,
    ) -> Self {
        let direction = (target_position - start)
            .normalized()
            .unwrap_or(Point { x: 0.0, y: 0.0 });
        Self {
            position: start + direction * config.test_projectile_spawn_offset,
            visual: "projectile",
            team,
            source,
            speed: config.test_projectile_speed,
            movement: Movement::Tracking(target),
            hit: HitPolicy::TargetOnly,
            damage,
            attack_bonus: 0.,
            basic_attack: true,
            primary_attack: false,
            interception: Interception::NormalAttack,
            intercept_radius: config.test_projectile_intercept_radius,
            unit_radius,
            remaining: lifetime,
            grade,
            arrival_effect: None,
            already_hit: BTreeSet::new(),
        }
    }
}
impl State for Projectile {
    fn is_basic_attack_effect(&self) -> bool {
        self.basic_attack
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((self.position, self.team, self.visual))
    }
    fn grade(&self) -> Grade {
        self.grade
    }
    fn position(&self) -> Option<Point> {
        Some(self.position)
    }
    fn step(&self, _id: StateId, view: &BattleView<'_>) -> Outcome {
        let valid = [
            self.position.x,
            self.position.y,
            self.speed,
            self.damage,
            self.attack_bonus,
            self.intercept_radius,
            self.unit_radius,
            self.remaining,
            view.dt,
        ]
        .iter()
        .all(|x| x.is_finite())
            && self.speed > 0.0
            && self.remaining > 0.0
            && view.dt > 0.0
            && self.intercept_radius >= 0.0
            && self.unit_radius >= 0.0
            && self.damage >= 0.0;
        let valid =
            valid && self.attack_bonus >= 0.0 && (self.damage + self.attack_bonus).is_finite();
        if !valid {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let (direction, distance, target, arrives) = match self.movement {
            Movement::Tracking(id) => {
                let Some(state) = view.get(id) else {
                    return Outcome {
                        finish: true,
                        ..Outcome::default()
                    };
                };
                let Some(position) = state
                    .combat_target()
                    .map(|unit| unit.dynamic.position)
                    .or_else(|| state.auxiliary_target().map(|target| target.position))
                else {
                    return Outcome {
                        finish: true,
                        ..Outcome::default()
                    };
                };
                if state.is_dead() {
                    return Outcome {
                        finish: true,
                        ..Outcome::default()
                    };
                }
                let d = position - self.position;
                (
                    d.normalized().unwrap_or(Point { x: 0., y: 0. }),
                    d.length(),
                    Some(id),
                    false,
                )
            }
            Movement::Direction(v) => {
                let Some(d) = v.normalized() else {
                    return Outcome {
                        finish: true,
                        ..Outcome::default()
                    };
                };
                (d, f64::INFINITY, None, false)
            }
            Movement::Destination(p) => {
                let d = p - self.position;
                if !p.x.is_finite() || !p.y.is_finite() {
                    return Outcome {
                        finish: true,
                        ..Outcome::default()
                    };
                }
                (
                    d.normalized().unwrap_or(Point { x: 0., y: 0. }),
                    d.length(),
                    None,
                    true,
                )
            }
        };
        let available = self.remaining.min(view.dt);
        let max_distance = self.speed * available;
        if !max_distance.is_finite()
            || !distance.is_finite() && !matches!(self.movement, Movement::Direction(_))
        {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let traveled = distance.min(max_distance);
        let end_time = if traveled < max_distance {
            traveled / self.speed / view.dt
        } else {
            available / view.dt
        };
        let finish_at_end = (arrives && distance <= max_distance) || self.remaining <= view.dt;
        Outcome {
            projectile: Some(Motion {
                start: self.position,
                delta: direction * (self.speed * view.dt),
                end_time,
                finish_at_end,
                arrived: arrives && distance <= max_distance,
                arrival_effect: self.arrival_effect,
                team: self.team,
                source: self.source,
                damage: self.damage,
                // Only the wizard's own primary attack reads this modifier,
                // and it is read at the projectile's current hit evaluation.
                attack_bonus: self.attack_bonus
                    + if self.primary_attack {
                        self.source
                            .and_then(|id| view.get(id))
                            .and_then(|state| {
                                state.as_any().downcast_ref::<crate::battle::PlayerState>()
                            })
                            .map_or(0., |player| player.unit.effective().primary_attack_bonus)
                    } else {
                        0.
                    },
                interception: self.interception,
                intercept_radius: self.intercept_radius,
                unit_radius: self.unit_radius,
                hit: self.hit,
                target,
                remaining: (self.remaining - view.dt).max(0.0),
                already_hit: self.already_hit.clone(),
            }),
            ..Outcome::default()
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(u) = update.downcast::<ProjectileUpdate>() {
            self.position = u.position;
            self.remaining = u.remaining;
            self.already_hit = u.already_hit;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum EventKind {
    Cancel,
    Hit,
    Arrival,
    End,
}
struct Event {
    time: f64,
    kind: EventKind,
    a: StateId,
    b: Option<StateId>,
}
/// Resolve only projectile proposals; ordinary States remain in their original delayed outcomes.
pub fn resolve(
    mut outcomes: Vec<(StateId, Outcome)>,
    view: &BattleView<'_>,
) -> Vec<(StateId, Outcome)> {
    let motions: BTreeMap<_, _> = outcomes
        .iter()
        .filter_map(|(id, o)| o.projectile.as_ref().map(|m| (*id, m.clone())))
        .collect();
    if motions.is_empty() {
        return outcomes;
    }
    let mut events = Vec::new();
    for (&id, m) in &motions {
        if m.finish_at_end {
            events.push(Event {
                time: m.end_time,
                kind: if m.arrived {
                    EventKind::Arrival
                } else {
                    EventKind::End
                },
                a: id,
                b: None,
            });
        }
        for (target, state) in view.iter() {
            let Some((team, position, hit_radius)) = state
                .combat_target()
                .map(|u| (u.team, u.dynamic.position, u.hit_radius))
                .or_else(|| {
                    state
                        .auxiliary_target()
                        .map(|u| (u.team, u.position, u.radius))
                })
            else {
                continue;
            };
            if state.is_dead() {
                continue;
            }
            let eligible = match m.hit {
                HitPolicy::TargetOnly => m.target == Some(target),
                HitPolicy::EnemyUnits { .. } => team != m.team,
                HitPolicy::None => false,
            };
            if !eligible || m.already_hit.contains(&target) {
                continue;
            }
            let radius = hit_radius + m.unit_radius;
            if let Some(t) = moving_circles_first_contact(
                m.start,
                m.delta,
                position,
                Point { x: 0., y: 0. },
                radius,
            ) {
                if t <= m.end_time {
                    events.push(Event {
                        time: t,
                        kind: EventKind::Hit,
                        a: id,
                        b: Some(target),
                    });
                }
            }
        }
    }
    let list: Vec<_> = motions.iter().collect();
    for i in 0..list.len() {
        for j in i + 1..list.len() {
            let (&a, ma) = list[i];
            let (&b, mb) = list[j];
            if ma.team == mb.team
                || ma.interception == Interception::None
                || ma.interception != mb.interception
            {
                continue;
            }
            if let Some(t) = moving_circles_first_contact(
                ma.start,
                ma.delta,
                mb.start,
                mb.delta,
                ma.intercept_radius + mb.intercept_radius,
            ) {
                if t <= ma.end_time.min(mb.end_time) {
                    events.push(Event {
                        time: t,
                        kind: EventKind::Cancel,
                        a,
                        b: Some(b),
                    });
                }
            }
        }
    }
    events.sort_by(|a, b| {
        a.time
            .total_cmp(&b.time)
            .then(a.kind.cmp(&b.kind))
            .then(a.a.cmp(&b.a))
            .then(a.b.cmp(&b.b))
    });
    let mut ended = BTreeSet::new();
    let mut hits: BTreeMap<StateId, Vec<StateId>> = BTreeMap::new();
    let mut arrival_hits: BTreeMap<StateId, Vec<(StateId, f64)>> = BTreeMap::new();
    for e in events {
        if ended.contains(&e.a) {
            continue;
        }
        match e.kind {
            EventKind::Cancel => {
                let other = e.b.unwrap();
                if ended.contains(&other) {
                    continue;
                }
                ended.insert(e.a);
                ended.insert(other);
            }
            EventKind::Hit => {
                let target = e.b.unwrap();
                hits.entry(e.a).or_default().push(target);
                if !matches!(motions[&e.a].hit, HitPolicy::EnemyUnits { piercing: true }) {
                    ended.insert(e.a);
                }
            }
            EventKind::Arrival => {
                if let Some((target, amount)) = motions[&e.a].arrival_effect {
                    if amount.is_finite() && amount >= 0.0 {
                        arrival_hits.entry(e.a).or_default().push((target, amount));
                    }
                }
                ended.insert(e.a);
            }
            EventKind::End => {
                ended.insert(e.a);
            }
        }
    }
    for (id, outcome) in &mut outcomes {
        if let Some(m) = outcome.projectile.take() {
            outcome.finish = ended.contains(id);
            if !outcome.finish {
                let mut already_hit = m.already_hit.clone();
                if let Some(targets) = hits.get(id) {
                    already_hit.extend(targets.iter().copied());
                }
                outcome.own_update = Some(Box::new(ProjectileUpdate {
                    position: m.start + m.delta * m.end_time,
                    remaining: m.remaining,
                    already_hit,
                }));
            }
            if let Some(targets) = arrival_hits.remove(id) {
                for (target, amount) in targets {
                    outcome.operations.push(TargetOperation {
                        target,
                        operation: Modification::Damage {
                            amount,
                            source: m.source,
                        },
                    });
                }
            }
            if let Some(targets) = hits.remove(id) {
                for target in targets {
                    outcome.operations.push(TargetOperation {
                        target,
                        operation: Modification::Damage {
                            amount: m.damage + m.attack_bonus,
                            source: m.source,
                        },
                    });
                }
            }
        }
    }
    outcomes
}
