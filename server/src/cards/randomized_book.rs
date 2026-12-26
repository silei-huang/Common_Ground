//! Independent delayed book effects; generated instances are committed through Outcome.
use super::CastContext;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, PlayerState, State, StateId, TargetOperation,
};
use crate::player::CardInstance;
use std::{any::Any, collections::BTreeMap};
pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    p.get("delay").is_some_and(|v| v.is_finite() && *v > 0.)
        && p.get("seed").is_some_and(|v| {
            v.is_finite() && *v >= 0. && v.fract() == 0. && *v <= 9007199254740991.
        })
}
pub struct Book {
    ctx: CastContext,
    age: f64,
}
impl Book {
    pub fn new(ctx: CastContext) -> Option<Self> {
        valid(&ctx.values).then_some(Self { ctx, age: 0. })
    }
}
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
impl State for Book {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let age = self.age + view.dt;
        let mut out = Outcome {
            own_update: Some(Box::new(age)),
            ..Default::default()
        };
        if age + 1e-9 < self.ctx.values["delay"] {
            return out;
        }
        let owner = view.iter().find_map(|(id, s)| {
            s.as_any()
                .downcast_ref::<PlayerState>()
                .filter(|p| p.player_id == self.ctx.owner)
                .map(|p| (id, p))
        });
        let Some((owner_id, player)) = owner else {
            out.finish = true;
            return out;
        };
        let pool: Vec<_> = view
            .config()
            .card_definitions
            .values()
            .filter(|d| {
                matches!(d.category.as_str(), "spell" | "summon")
                    && d.kind != "randomized_book"
                    && d.kind != "spell_copy"
                    && d.kind != "empty_mind"
                    && d.effect_id != "virtual"
                    && super::supports(&d.effect_id)
                    && d.supports_effect_level(self.ctx.level)
            })
            .collect();
        if pool.is_empty() {
            out.finish = true;
            return out;
        }
        let mut seed = (self.ctx.values["seed"] as u64)
            ^ view.tick()
            ^ ((self.ctx.owner as u64) << 32)
            ^ self.ctx.instance_id.unwrap_or(0);
        let mut cards = Vec::new();
        for _ in 0..5 {
            let d = pool[pick(&mut seed, pool.len())];
            let owned = player
                .data
                .deck
                .iter()
                .find(|c| c.kind == d.kind)
                .map_or(self.ctx.level, |c| c.level);
            let level = super::formulas::copied_level(owned, self.ctx.level, 0, 0)
                .filter(|&v| d.supports_effect_level(v))
                .unwrap_or(self.ctx.level);
            cards.push(CardInstance {
                id: 0,
                kind: d.kind.clone(),
                level,
                cost: 2.,
                flags: BTreeMap::from([("one_shot".into(), true), ("from_book".into(), true)]),
                parameters: BTreeMap::new(),
            });
        }
        let gift = cards.pop().unwrap();
        out.operations.push(TargetOperation {
            target: owner_id,
            operation: Modification::ReplaceHand { cards },
        });
        let enemies: Vec<_> = view
            .iter()
            .filter_map(|(id, s)| {
                s.as_any()
                    .downcast_ref::<PlayerState>()
                    .filter(|p| {
                        p.unit.team != self.ctx.team
                            && (!view.config().is_duo()
                                || (!p.is_dead() && p.unit.dynamic.health > 0.))
                    })
                    .map(|_| id)
            })
            .collect();
        if !enemies.is_empty() {
            let recipient = enemies[pick(&mut seed, enemies.len())];
            let recipient_player = view.get(recipient).and_then(|s| s.player_identity());
            let name = view
                .config()
                .card_definitions
                .get(&gift.kind)
                .map(|d| d.display_name.as_str())
                .unwrap_or(&gift.kind);
            // The label describes the actual effect source; presentation names
            // may change independently of its authoritative identity.
            let source_is_spell_copier = view
                .get(self.ctx.source)
                .and_then(|s| s.effect_context())
                .is_some_and(|c| c.effect_id == "spell_copier");
            let sender = if source_is_spell_copier {
                format!("玩家 {} 的大敏", self.ctx.owner)
            } else {
                format!("玩家 {}", self.ctx.owner)
            };
            out.operations.push(TargetOperation {
                target: owner_id,
                operation: Modification::NotifyCardEvent {
                    text: format!("赠给玩家 {}：{}", recipient_player.unwrap_or(0), name),
                },
            });
            out.operations.push(TargetOperation {
                target: recipient,
                operation: Modification::NotifyCardEvent {
                    text: format!("{} 赠予：{}", sender, name),
                },
            });
            out.operations.push(TargetOperation {
                target: recipient,
                operation: Modification::InsertPreview { card: gift },
            });
        }
        out.finish = true;
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(age) = u.downcast::<f64>() {
            self.age = *age
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
