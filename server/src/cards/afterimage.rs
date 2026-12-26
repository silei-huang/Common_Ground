//! A transient damageable body, deliberately without Unit or ordinary HP.
use crate::battle::{
    AuxiliaryTarget, BattleView, Grade, Height, Outcome, State, StateId, Team, UnitKind, UNIT_GRADE,
};
use crate::geometry::Point;
use crate::projectile::{Interception, Projectile};
use std::any::Any;

pub struct Afterimage {
    pub position: Point,
    pub team: Team,
    pub owner: StateId,
    pub damage: f64,
    pub radius: f64,
    pub speed: f64,
    pub remaining: f64,
    hit: Option<Option<StateId>>,
}
impl Afterimage {
    pub fn new(
        position: Point,
        team: Team,
        owner: StateId,
        damage: f64,
        radius: f64,
        speed: f64,
        lifetime: f64,
    ) -> Self {
        Self {
            position,
            team,
            owner,
            damage,
            radius,
            speed,
            remaining: lifetime,
            hit: None,
        }
    }
}
impl State for Afterimage {
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn auxiliary_target(&self) -> Option<AuxiliaryTarget> {
        self.hit.is_none().then_some(AuxiliaryTarget {
            position: self.position,
            team: self.team,
            height: Height::Ground,
            kind: UnitKind::Clone,
            radius: self.radius,
            collision_radius: Some(self.radius),
        })
    }
    fn damage_auxiliary(&mut self, amount: f64, source: Option<StateId>) -> bool {
        if self.hit.is_none() && amount.is_finite() && amount > 0. {
            self.hit = Some(source);
            true
        } else {
            false
        }
    }
    fn moving_visual(&self) -> Option<(Point, Team, &'static str)> {
        self.hit
            .is_none()
            .then_some((self.position, self.team, "teleport_afterimage"))
    }
    fn position(&self) -> Option<Point> {
        self.auxiliary_target().map(|target| target.position)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        if let Some(source) = self.hit {
            let mut out = Outcome {
                finish: true,
                ..Outcome::default()
            };
            if let Some((target, position)) = source.and_then(|id| {
                view.get(id)
                    .and_then(|s| s.unit())
                    .filter(|u| u.team != self.team && u.dynamic.health > 0.)
                    .map(|u| (id, u.dynamic.position))
            }) {
                let mut shot = Projectile::tracking_with_damage(
                    view.config(),
                    self.position,
                    position,
                    target,
                    self.team,
                    Some(self.owner),
                    view.config().player_projectile_lifetime,
                    Grade(2),
                    self.damage,
                    0.,
                );
                shot.position = self.position;
                shot.speed = self.speed;
                shot.basic_attack = false;
                shot.interception = Interception::None;
                out.spawn.push(Box::new(shot));
            }
            out
        } else if self.remaining <= view.dt + 1e-9 {
            Outcome {
                finish: true,
                ..Outcome::default()
            }
        } else {
            Outcome {
                own_update: Some(Box::new(self.remaining - view.dt)),
                ..Outcome::default()
            }
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(remaining) = update.downcast::<f64>() {
            self.remaining = *remaining;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
