//! Player-first seeded card selection and one-use generated cards.
use super::CastContext;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, PlayerState, State, StateId, TargetOperation,
};
use crate::player::CardInstance;
use std::{any::Any, collections::BTreeMap};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    p.get("seed")
        .is_some_and(|v| v.is_finite() && *v >= 0. && v.fract() == 0. && *v <= 9007199254740991.)
}
pub struct MindRead(pub CastContext);
fn pick(seed: &mut u64, n: usize) -> usize {
    let n = n as u64;
    let threshold = n.wrapping_neg() % n;
    loop {
        *seed = seed.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = *seed;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^= x >> 31;
        if x >= threshold {
            return (x % n) as usize;
        }
    }
}
impl State for MindRead {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome {
            finish: true,
            ..Default::default()
        };
        let Some(owner) = view
            .iter()
            .find_map(|(id, s)| (s.player_identity() == Some(self.0.owner)).then_some(id))
        else {
            return out;
        };
        let enemies: Vec<_> = view
            .iter()
            .filter_map(|(id, s)| s.as_any().downcast_ref::<PlayerState>().map(|p| (id, p)))
            .filter(|(_, p)| {
                p.unit.team != self.0.team
                    && p.unit.dynamic.health > 0.
                    && !p.unit.effective().invisible
                    && !p.unit.effective().mounted
                    && !view.iter().any(|(_, state)| {
                        state.barrier().is_some_and(|(center, team, radius, _)| {
                            team == p.unit.team
                                && center.distance(p.unit.dynamic.position) <= radius
                        })
                    })
                    && !p.data.deck.is_empty()
            })
            .collect();
        let mut seed = (self.0.values["seed"] as u64)
            ^ view.tick()
            ^ ((self.0.owner as u64) << 32)
            ^ self.0.instance_id.unwrap_or(0);
        let selected = if enemies.is_empty() {
            None
        } else {
            let (enemy_id, enemy) = enemies[pick(&mut seed, enemies.len())];
            let card = &enemy.data.deck[pick(&mut seed, enemy.data.deck.len().min(4))];
            enemy.data.resolve_card(card, view.config()).map(|r| {
                out.operations.push(TargetOperation {
                    target: owner,
                    operation: Modification::NotifyCardEvent {
                        text: format!(
                            "复制玩家 {} 的 {}",
                            enemy.player_id, r.definition.display_name
                        ),
                    },
                });
                out.operations.push(TargetOperation {
                    target: enemy_id,
                    operation: Modification::NotifyCardEvent {
                        text: format!(
                            "玩家 {} 复制了你的 {}",
                            self.0.owner, r.definition.display_name
                        ),
                    },
                });
                out.operations.push(TargetOperation {
                    target: enemy_id,
                    operation: Modification::NotifySteal {
                        name: r.definition.display_name.clone(),
                    },
                });
                (r.definition.kind, (r.cost - 6.).max(0.))
            })
        };
        let (kind, cost) = selected.unwrap_or(("empty_mind".into(), 0.));
        let card = CardInstance {
            id: 0,
            kind,
            level: self.0.level,
            cost,
            flags: BTreeMap::from([("one_shot".into(), true), ("from_mind_read".into(), true)]),
            parameters: BTreeMap::new(),
        };
        out.operations.push(TargetOperation {
            target: owner,
            operation: Modification::InsertPreview { card },
        });
        out
    }
    fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
pub struct EmptyMind(pub CastContext);
impl State for EmptyMind {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome {
            finish: true,
            ..Default::default()
        };
        if let Some(id) = view
            .iter()
            .find_map(|(id, s)| (s.player_identity() == Some(self.0.owner)).then_some(id))
        {
            out.operations.push(TargetOperation {
                target: id,
                operation: Modification::AddMana { amount: 2. },
            });
        }
        out
    }
    fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
