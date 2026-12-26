//! Two-stage, independent basic-attack projectile used by the NormalAttackStriker echo.
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team,
};
use crate::geometry::{moving_circles_first_contact, Point};
use std::any::Any;

pub struct Shot {
    pub position: Point,
    pub target: StateId,
    pub source: StateId,
    pub team: Team,
    pub damage: f64,
    pub speed: f64,
    pub bounce_speed: f64,
    pub bounce_range: f64,
    pub remaining: f64,
    pub bounced: bool,
    pub seed: u64,
}
impl State for Shot {
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn is_basic_attack_effect(&self) -> bool {
        true
    }
    fn position(&self) -> Option<Point> {
        Some(self.position)
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        Some((self.position, self.team, "normal_attack_striker_attack"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(state) = view.get(self.target) else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let target = state
            .combat_target()
            .and_then(|unit| {
                (unit.dynamic.health > 0.).then_some((unit.dynamic.position, unit.hit_radius))
            })
            .or_else(|| {
                state
                    .auxiliary_target()
                    .map(|body| (body.position, body.radius))
            });
        let Some((target_position, target_radius)) = target else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        if state.is_dead() || !state.tracking_target_available() || self.remaining <= 0. {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let delta = (target_position - self.position)
            .normalized()
            .unwrap_or(Point { x: 0., y: 0. })
            * (self.speed * view.dt);
        let mut out = Outcome::default();
        let remaining = (self.remaining - view.dt).max(0.);
        if let Some(t) = moving_circles_first_contact(
            self.position,
            delta,
            target_position,
            Point { x: 0., y: 0. },
            target_radius,
        ) {
            // The first blue attack is the wizard's primary hit; the later
            // ricochet does not inherit the temporary primary-attack bonus.
            let bonus = if !self.bounced {
                view.get(self.source)
                    .and_then(|state| state.as_any().downcast_ref::<crate::battle::PlayerState>())
                    .map_or(0., |player| player.unit.effective().primary_attack_bonus)
            } else {
                0.
            };
            out.operations.push(TargetOperation {
                target: self.target,
                operation: Modification::Damage {
                    amount: self.damage + bonus,
                    source: Some(self.source),
                },
            });
            if !self.bounced {
                let center = target_position;
                let candidates: Vec<_> = view
                    .iter()
                    .filter_map(|(id, s)| {
                        let (team, position, visible) = if let Some(unit) = s.combat_target() {
                            (
                                unit.team,
                                unit.dynamic.position,
                                unit.dynamic.health > 0. && !unit.effective().invisible,
                            )
                        } else {
                            let body = s.auxiliary_target()?;
                            (body.team, body.position, true)
                        };
                        (id != self.target
                            && team != self.team
                            && !s.is_dead()
                            && s.can_be_auto_target()
                            && visible
                            && center.distance(position) <= self.bounce_range
                            && !view.protected_from(id, self.team, center))
                        .then_some(id)
                    })
                    .collect();
                if !candidates.is_empty() {
                    let mut seed = self.seed;
                    let next = candidates[super::chain::pick(&mut seed, candidates.len())];
                    out.own_update =
                        Some(Box::new((self.position + delta * t, next, remaining, seed)));
                    return out;
                }
            }
            out.finish = true;
        } else {
            out.own_update = Some(Box::new((
                self.position + delta,
                self.target,
                remaining,
                self.seed,
            )));
            out.finish = remaining <= 0.;
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Point, StateId, f64, u64)>() {
            let (p, target, remaining, seed) = *v;
            if target != self.target {
                self.bounced = true;
                self.speed = self.bounce_speed;
            }
            self.position = p;
            self.target = target;
            self.remaining = remaining;
            self.seed = seed;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
