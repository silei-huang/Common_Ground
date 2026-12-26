//! Independently travelling Healer basic-attack healing projectile.
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Team,
};
use crate::geometry::{moving_circles_first_contact, Point};
use std::any::Any;

pub struct HealShot {
    pub position: Point,
    pub target: StateId,
    pub source: StateId,
    pub team: Team,
    pub amount: f64,
    pub speed: f64,
    pub remaining: f64,
}
impl State for HealShot {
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
        Some((self.position, self.team, "healer_heal"))
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(s) = view.get(self.target) else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let Some(u) = s.combat_target() else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        if s.is_dead()
            || u.team != self.team
            || u.dynamic.health <= 0.
            || !s.tracking_target_available()
            || self.remaining <= 0.
        {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let delta = (u.dynamic.position - self.position)
            .normalized()
            .unwrap_or(Point { x: 0., y: 0. })
            * (self.speed * view.dt);
        if moving_circles_first_contact(
            self.position,
            delta,
            u.dynamic.position,
            Point { x: 0., y: 0. },
            u.hit_radius,
        )
        .is_some()
        {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: self.target,
                    operation: Modification::Heal {
                        amount: self.amount,
                        source: Some(self.source),
                    },
                }],
                ..Outcome::default()
            }
        } else {
            let remaining = (self.remaining - view.dt).max(0.);
            Outcome {
                own_update: Some(Box::new((self.position + delta, remaining))),
                finish: remaining <= 0.,
                ..Outcome::default()
            }
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Point, f64)>() {
            (self.position, self.remaining) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
