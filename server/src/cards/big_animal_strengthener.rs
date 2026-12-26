//! Per-summon BigAnimalStrengthener echo state. Damage and healing use ordinary Grade operations.
use crate::attributes::Modifier;
use crate::battle::{BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation};
use crate::cards::CardEvent;
use std::any::Any;

pub(crate) struct BigAnimalStrengthenerBuff {
    target: StateId,
    started: bool,
    accumulated: f64,
    charges: u8,
    remaining: u8,
    next_heal: f64,
}
impl BigAnimalStrengthenerBuff {
    #[cfg(test)]
    pub fn targets(&self, target: StateId) -> bool {
        self.target == target
    }
    pub fn new(target: StateId) -> Self {
        Self {
            target,
            started: false,
            accumulated: 0.,
            charges: 0,
            remaining: 0,
            next_heal: 0.,
        }
    }
}
impl State for BigAnimalStrengthenerBuff {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(unit) = view
            .get(self.target)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        if unit.dynamic.health <= 0. {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let cfg = &view.config().big_animal_strengthener;
        let mut out = Outcome::default();
        let mut charges = if self.started {
            self.charges
        } else {
            cfg.charges
        };
        if !self.started {
            out.operations.push(TargetOperation {
                target: self.target,
                operation: Modification::Register {
                    id: 0,
                    value: Modifier::AttackSpeed(cfg.speed_multiplier),
                    control: false,
                },
            });
        }
        let damage: f64 = view
            .events()
            .filter_map(|event| match event {
                CardEvent::DamageResolved {
                    target,
                    before,
                    after,
                    ..
                } if *target == self.target && before > after => Some(before - after),
                _ => None,
            })
            .sum();
        let mut accumulated = self.accumulated + damage;
        let mut remaining = self.remaining;
        let mut next = self.next_heal;
        if damage > 0. && charges > 0 && accumulated >= unit.base.max_health * cfg.damage_threshold
        {
            accumulated -= unit.base.max_health * cfg.damage_threshold;
            charges -= 1;
            remaining = cfg.heal_ticks;
            next = cfg.heal_interval;
        } else if remaining > 0 {
            next -= view.dt;
            while next <= 1e-9 && remaining > 0 {
                out.operations.push(TargetOperation {
                    target: self.target,
                    operation: Modification::Heal {
                        amount: (unit.base.max_health * cfg.heal_fraction).round(),
                        source: None,
                    },
                });
                remaining -= 1;
                next += cfg.heal_interval;
            }
        }
        out.own_update = Some(Box::new((accumulated, charges, remaining, next)));
        out
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(update) = update.downcast::<(f64, u8, u8, f64)>() {
            (
                self.accumulated,
                self.charges,
                self.remaining,
                self.next_heal,
            ) = *update;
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
