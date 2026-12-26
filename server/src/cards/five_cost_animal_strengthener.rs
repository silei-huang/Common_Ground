//! FiveCostAnimalStrengthener's independent castle shield; the source State owns its remaining shield.
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team, UnitKind,
};
use crate::geometry::Point;
use rand::{Rng, SeedableRng};
use std::any::Any;

#[derive(Clone)]
enum KnightPhase {
    Select {
        wait: f64,
        initial: bool,
    },
    Travel {
        target: StateId,
        last: Point,
        position: Point,
        delay: f64,
    },
}
pub(crate) struct Knights {
    pub source: StateId,
    pub owner: usize,
    pub team: Team,
    pub damage: f64,
    pub count: u8,
    pub seed: u64,
    origin: Point,
    phase: KnightPhase,
}
impl Knights {
    pub fn new(
        source: StateId,
        owner: usize,
        team: Team,
        damage: f64,
        count: u8,
        seed: u64,
        origin: Point,
    ) -> Self {
        Self {
            source,
            owner,
            team,
            damage,
            count,
            seed,
            origin,
            phase: KnightPhase::Select {
                wait: 0.,
                initial: true,
            },
        }
    }
}
impl State for Knights {
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        if let KnightPhase::Travel { position, .. } = self.phase {
            Some((position, self.team, "five_cost_animal_strengthener_knight"))
        } else {
            None
        }
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let cfg = &view.config().five_cost_animal_strengthener;
        let mut out = Outcome::default();
        match self.phase.clone() {
            KnightPhase::Select { wait, initial } if wait > view.dt => {
                out.own_update = Some(Box::new((
                    KnightPhase::Select {
                        wait: wait - view.dt,
                        initial,
                    },
                    self.count,
                    self.seed,
                    self.origin,
                )));
            }
            KnightPhase::Select { initial, .. } => {
                let origin = view
                    .get(self.source)
                    .and_then(|s| s.position())
                    .unwrap_or(self.origin);
                let candidates = crate::targeting::ranked_combat_targets(
                    view,
                    origin,
                    self.team,
                    f64::MAX,
                    |_, _| true,
                    |kind| match kind {
                        UnitKind::Player => 0,
                        UnitKind::Clone => 1,
                        _ => 2,
                    },
                );
                let Some(first) = candidates.first() else {
                    out.finish = true;
                    return out;
                };
                let priority = |kind| match kind {
                    UnitKind::Player => 0,
                    UnitKind::Clone => 1,
                    _ => 2,
                };
                let n = candidates
                    .iter()
                    .take_while(|c| priority(c.kind) == priority(first.kind))
                    .count();
                let mut rng = rand::rngs::StdRng::seed_from_u64(self.seed);
                let chosen = candidates[rng.random_range(0..n)].id;
                let Some(last) = view.get(chosen).and_then(|s| s.position()) else {
                    out.finish = true;
                    return out;
                };
                out.own_update = Some(Box::new((
                    KnightPhase::Travel {
                        target: chosen,
                        last,
                        position: origin,
                        delay: if initial { cfg.knight_start_delay } else { 0. },
                    },
                    self.count,
                    self.seed.wrapping_add(1),
                    origin,
                )));
            }
            KnightPhase::Travel {
                target,
                last,
                position,
                delay,
            } => {
                let destination = view
                    .get(target)
                    .filter(|s| !s.is_dead() && s.unit().is_some_and(|u| u.dynamic.health > 0.))
                    .and_then(|s| s.position())
                    .unwrap_or(last);
                if delay > view.dt {
                    out.own_update = Some(Box::new((
                        KnightPhase::Travel {
                            target,
                            last: destination,
                            position,
                            delay: delay - view.dt,
                        },
                        self.count,
                        self.seed,
                        self.origin,
                    )));
                    return out;
                }
                let delta = destination - position;
                let distance = delta.length();
                let travel = cfg.knight_speed * view.dt;
                if distance <= travel + 1e-9 {
                    let direction = delta
                        .normalized()
                        .or_else(|| (destination - self.origin).normalized())
                        .unwrap_or(Point { x: 1., y: 0. });
                    for target in crate::targeting::enemies_in_circle(
                        view,
                        destination,
                        self.team,
                        cfg.knight_radius,
                        Some(position),
                        |_, _| true,
                    ) {
                        out.operations.push(TargetOperation {
                            target,
                            operation: Modification::Damage {
                                amount: self.damage,
                                source: Some(self.source),
                            },
                        });
                        if let Some(unit) = view.get(target).and_then(|s| s.unit()) {
                            if let Some(movement) = crate::movement::ForcedMove::new(
                                target,
                                unit.dynamic.position,
                                unit.dynamic.position - direction * cfg.knight_push_distance,
                                cfg.knight_push_duration,
                            ) {
                                let movement =
                                    movement.relative().with_source(self.owner, "five_cost_animal_strengthener_knight");
                                out.spawn.push(Box::new(if unit.kind == UnitKind::Player {
                                    movement.within_own_half()
                                } else {
                                    movement
                                }));
                            }
                        }
                    }
                    let remaining = self.count.saturating_sub(1);
                    out.finish = remaining == 0;
                    if !out.finish {
                        out.own_update = Some(Box::new((
                            KnightPhase::Select {
                                wait: cfg.knight_repeat_delay,
                                initial: false,
                            },
                            remaining,
                            self.seed,
                            self.origin,
                        )));
                    }
                } else {
                    let position = position + delta * (travel / distance);
                    out.own_update = Some(Box::new((
                        KnightPhase::Travel {
                            target,
                            last: destination,
                            position,
                            delay: 0.,
                        },
                        self.count,
                        self.seed,
                        self.origin,
                    )));
                }
            }
        }
        out
    }
    fn apply_update(&mut self, value: Box<dyn Any + Send>) {
        if let Ok(v) = value.downcast::<(KnightPhase, u8, u64, Point)>() {
            (self.phase, self.count, self.seed, self.origin) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

pub(crate) struct BishopGrant {
    pub target: StateId,
    pub damage: f64,
    pub speed: f64,
}
impl State for BishopGrant {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::GrantRonBishop {
                    damage: self.damage,
                    speed: self.speed,
                },
            }],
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

/// Consumption follows one actual attack commit, not the number of targets hit.
pub(crate) struct BishopCommit(pub StateId);
impl State for BishopCommit {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.0,
                operation: Modification::ConsumeRonBishop,
            }],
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

pub(crate) struct Castle {
    pub target: StateId,
    pub amount: f64,
    pub remaining: f64,
    pub started: bool,
}
impl State for Castle {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        if !view
            .get(self.target)
            .is_some_and(|s| !s.is_dead() && s.unit().is_some_and(|u| u.dynamic.health > 0.))
        {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let mut out = Outcome::default();
        if !self.started {
            out.operations.push(TargetOperation {
                target: self.target,
                operation: if view
                    .get(self.target)
                    .is_some_and(|s| s.five_cost_animal_strengthener_castle_adds_health())
                {
                    Modification::FiveCostAnimalStrengthenerCastleHealth {
                        amount: self.amount,
                    }
                } else {
                    Modification::GrantShield {
                        amount: self.amount,
                    }
                },
            });
        }
        let remaining = (self.remaining - view.dt).max(0.);
        out.finish = remaining <= 1e-9 && self.started;
        if !out.finish {
            out.own_update = Some(Box::new(remaining));
        }
        out
    }
    fn apply_update(&mut self, value: Box<dyn Any + Send>) {
        if let Ok(v) = value.downcast::<f64>() {
            self.remaining = *v;
            self.started = true;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
