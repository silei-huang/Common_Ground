//! Records player resources at card acceptance and restores only missing amounts.
use super::{CastContext, Invocation};
use crate::attributes::{BaseAttributes, Modifier, Modifiers};
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, PlayerState, State, StateId, TargetOperation,
    Unit, UnitDynamic, UnitKind, UNIT_GRADE,
};
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    ["radius", "lifetime"]
        .iter()
        .all(|key| p.get(*key).is_some_and(|x| x.is_finite() && *x > 0.))
        && p.get("owner_unique") == Some(&1.)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    p.get("max_hp").is_some_and(|x| x.is_finite() && *x > 0.)
}
pub struct MemoryBottle {
    ctx: CastContext,
    unit: Unit,
    elapsed: f64,
    recorded: Option<(f64, u32)>,
}
impl MemoryBottle {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let recorded = if ctx.invocation == Invocation::PlayerCard {
            let mana = ctx.runtime.player_mana_before?;
            let moves = ctx.runtime.player_moves_before?;
            if !mana.is_finite() || mana < 0. {
                return None;
            }
            Some((mana, moves))
        } else {
            None
        };
        let mut modifiers = Modifiers::default();
        modifiers.register(StateId(0), 51, Modifier::ControlImmune, false);
        let unit = Unit {
            base: BaseAttributes {
                max_health: ctx.values["max_hp"],
                move_speed: 0.,
                attack_speed: 0.,
                attack_damage: 0.,
                attack_range: 0.,
            },
            dynamic: UnitDynamic {
                position: ctx.target,
                facing: ctx.facing,
                health: ctx.values["max_hp"],
            },
            modifiers,
            team: ctx.team,
            kind: UnitKind::Structure,
            height: Height::Ground,
            hit_radius: ctx.values["radius"],
        };
        Some(Self {
            ctx,
            unit,
            elapsed: 0.,
            recorded,
        })
    }
}
impl State for MemoryBottle {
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
    fn unit_visual_name(&self) -> Option<&'static str> {
        (self.elapsed >= self.ctx.values.get("visible_delay").copied().unwrap_or(0.))
            .then_some("瓶子")
    }
    fn collision_profile(
        &self,
        _: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        Some(crate::collision::Profile {
            radius: self.unit.hit_radius,
            placement_radius: Some(self.unit.hit_radius),
            separates: true,
            accepts_displacement: false,
            special_stationary: true,
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        if self.unit.dynamic.health <= 0. {
            return Outcome::default();
        }
        let elapsed = self.elapsed + view.dt;
        if elapsed + 1e-9 >= self.ctx.values["lifetime"] {
            let mut out = Outcome {
                finish: true,
                ..Outcome::default()
            };
            if let Some((mana, moves)) = self.recorded {
                out.spawn.push(Box::new(Restore {
                    target: self.ctx.source,
                    owner: self.ctx.owner,
                    mana,
                    moves,
                }));
            }
            out
        } else {
            Outcome {
                own_update: Some(Box::new(elapsed)),
                ..Outcome::default()
            }
        }
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<f64>() {
            self.elapsed = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct Restore {
    target: StateId,
    owner: usize,
    mana: f64,
    moves: u32,
}
impl State for Restore {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(player) = view
            .get(self.target)
            .and_then(|s| s.as_any().downcast_ref::<PlayerState>())
            .filter(|p| p.player_id == self.owner)
        else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let mana = (self.mana - player.data.mana).max(0.);
        let moves = self.moves.saturating_sub(player.data.move_cards);
        let mut operations = Vec::new();
        if mana > 0. {
            operations.push(TargetOperation {
                target: self.target,
                operation: Modification::AddMana { amount: mana },
            });
        }
        if moves > 0 {
            operations.push(TargetOperation {
                target: self.target,
                operation: Modification::AddMoves { amount: moves },
            });
        }
        Outcome {
            operations,
            finish: true,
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
