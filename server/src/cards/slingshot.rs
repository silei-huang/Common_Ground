//! Stationary five-shot summon. Each impact is settled by a separate Grade state.
use super::{CardEvent, CastContext, Invocation};
use crate::attack::effective_attack_rate;
use crate::attributes::{BaseAttributes, Modifiers};
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation, Unit,
    UnitDynamic, UnitKind, VisualEffect, UNIT_GRADE,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

// Keep the same left-to-right arithmetic in validation and recovery so the
// externally configured five-shot cadence has one source of truth.
fn intershot_total(p: &BTreeMap<String, f64>) -> f64 {
    p["shot_interval_1"] + p["shot_interval_2"] + p["shot_interval_3"] + p["shot_interval_4"]
}

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    [
        "radius",
        "first_delay",
        "visible_delay",
        "fixed_cycle",
        "variable_cycle",
        "shot_interval_1",
        "shot_interval_2",
        "shot_interval_3",
        "shot_interval_4",
        "width",
        "self_cost",
        "summon_team_limit",
    ]
    .iter()
    .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["self_cost"] <= 1.
        && p["visible_delay"] <= p["first_delay"]
        && p["summon_team_limit"].fract() == 0.
        && p["variable_cycle"] >= intershot_total(p)
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["max_hp", "damage"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
#[derive(Clone)]
struct Progress {
    age: f64,
    fixed_wait: f64,
    variable_wait: f64,
    shot: usize,
    locked: Option<StateId>,
    rewarded: bool,
    bishop_round_bonus: Option<f64>,
}
pub struct Slingshot {
    ctx: CastContext,
    unit: Unit,
    progress: Progress,
}
impl Slingshot {
    pub fn new(ctx: CastContext) -> Option<Self> {
        if !valid(&ctx.values) || !values(&ctx.values) {
            return None;
        }
        let p = &ctx.values;
        let unit = Unit {
            base: BaseAttributes {
                max_health: p["max_hp"],
                move_speed: 0.,
                attack_speed: 1.,
                attack_damage: p["damage"],
                attack_range: f64::MAX,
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
        let progress = Progress {
            age: 0.,
            fixed_wait: p["first_delay"],
            variable_wait: 0.,
            shot: 0,
            locked: None,
            rewarded: false,
            bishop_round_bonus: None,
        };
        Some(Self {
            ctx,
            unit,
            progress,
        })
    }
}
impl State for Slingshot {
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
        (self.progress.age + 1e-9 >= self.ctx.values["visible_delay"]).then_some("弹弓")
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
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut next = self.progress.clone();
        next.age += view.dt;
        if next.locked.is_none() {
            for e in view.events() {
                if let CardEvent::SlingTargetAcquired {
                    parent,
                    target,
                    bishop_bonus,
                } = e
                {
                    if *parent == id {
                        next.locked = Some(*target);
                        next.rewarded = true;
                        next.bishop_round_bonus = *bishop_bonus;
                        break;
                    }
                }
            }
        }
        let effective = self.unit.effective();
        let rate = effective_attack_rate(
            self.unit.base.attack_speed,
            effective.attack_speed_multiplier,
        );
        if effective.block_attack || rate <= 0. {
            return Outcome {
                own_update: Some(Box::new((next, self.unit.dynamic.health))),
                ..Outcome::default()
            };
        }
        let fixed_elapsed = next.fixed_wait.min(view.dt);
        next.fixed_wait = (next.fixed_wait - fixed_elapsed).max(0.);
        next.variable_wait -= (view.dt - fixed_elapsed) * rate;
        let mut out = Outcome::default();
        let mut health = self.unit.dynamic.health;
        if next.fixed_wait <= 1e-9 && next.variable_wait <= 1e-9 {
            if next.shot == 0 {
                next.locked = None;
                next.rewarded = false;
                next.bishop_round_bonus = None;
            }
            let owner = view.iter().find_map(|(id, s)| {
                (s.player_identity() == Some(self.ctx.owner)).then_some((id, s.position()?))
            });
            let direction = owner
                .and_then(|(_, position)| (position - self.unit.dynamic.position).normalized())
                .unwrap_or(Point {
                    x: self.unit.dynamic.facing.cos(),
                    y: self.unit.dynamic.facing.sin(),
                });
            let multipliers = [1., 1.25, 1.5, 1.75, 2.25];
            let damage = (self.unit.base.attack_damage * multipliers[next.shot]).ceil();
            let mut context = self.ctx.clone();
            context.source = id;
            context.origin = Some(self.unit.dynamic.position);
            context.invocation = Invocation::Effect;
            out.spawn.push(Box::new(SlingShot {
                ctx: context,
                parent: id,
                origin: self.unit.dynamic.position,
                direction,
                locked: next.locked,
                reward: !next.rewarded,
                owner: owner.map(|v| v.0),
                damage,
                bishop_round_bonus: next.bishop_round_bonus,
            }));
            if next.shot == 4 {
                health = (health
                    - (self.unit.base.max_health * self.ctx.values["self_cost"]).round())
                .max(0.);
                next.shot = 0;
                next.fixed_wait = self.ctx.values["fixed_cycle"];
                next.variable_wait +=
                    self.ctx.values["variable_cycle"] - intershot_total(&self.ctx.values);
            } else {
                next.shot += 1;
                let key = format!("shot_interval_{}", next.shot);
                next.variable_wait += self.ctx.values[&key];
            }
        }
        out.own_update = Some(Box::new((next, health)));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<(Progress, f64)>() {
            (self.progress, self.unit.dynamic.health) = *v;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct SlingShot {
    ctx: CastContext,
    parent: StateId,
    origin: Point,
    direction: Point,
    locked: Option<StateId>,
    reward: bool,
    owner: Option<StateId>,
    damage: f64,
    bishop_round_bonus: Option<f64>,
}
impl State for SlingShot {
    fn damage_source(&self) -> Option<StateId> {
        Some(self.parent)
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn is_basic_attack_effect(&self) -> bool {
        true
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let target = if let Some(target) = self.locked {
            view.get(target)
                .and_then(|s| s.combat_target())
                .filter(|u| u.dynamic.health > 0. && u.team != self.ctx.team)
                .map(|_| target)
        } else {
            view.enemy_units_in_strip(
                self.origin,
                self.direction,
                self.ctx.values["width"] / 2.,
                self.ctx.team,
            )
            .first()
            .map(|v| v.0)
        };
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        if let Some(target) = target {
            let first_bishop = if self.locked.is_none() && self.reward {
                view.get(self.parent)
                    .and_then(|s| s.unit())
                    .and_then(|u| u.modifiers.five_cost_animal_strengthener_bishop_bonus())
            } else {
                None
            };
            let bonus = first_bishop.unwrap_or_else(|| {
                self.bishop_round_bonus.map_or(0., |v| {
                    (v * view
                        .config()
                        .five_cost_animal_strengthener
                        .bishop_followup_fraction)
                        .round()
                })
            });
            if first_bishop.is_some() {
                out.operations.push(TargetOperation {
                    target: self.parent,
                    operation: Modification::ConsumeRonBishop,
                });
            }
            let direction = view
                .get(target)
                .and_then(|s| s.position())
                .and_then(|p| (p - self.origin).normalized())
                .unwrap_or(self.direction);
            out.visuals.push(VisualEffect {
                id: 0,
                kind: "sling_shot",
                origin: self.origin,
                direction,
                width: self.ctx.values["width"],
                amount: view
                    .get(target)
                    .and_then(|s| s.position())
                    .map_or(0., |p| p.distance(self.origin)),
                tick: 0,
            });
            out.operations.push(TargetOperation {
                target,
                operation: Modification::Damage {
                    amount: self.damage + bonus,
                    source: Some(self.parent),
                },
            });
            if self.locked.is_none() && self.reward {
                out.events.push(CardEvent::SlingTargetAcquired {
                    parent: self.parent,
                    target,
                    bishop_bonus: first_bishop,
                });
                if let Some(owner) = self.owner {
                    out.operations.push(TargetOperation {
                        target: owner,
                        operation: Modification::AddMoves { amount: 1 },
                    });
                }
            }
        } else {
            out.visuals.push(VisualEffect {
                id: 0,
                kind: "sling_shot",
                origin: self.origin,
                direction: self.direction,
                width: self.ctx.values["width"],
                amount: view.battlefield_bounds().max.x - view.battlefield_bounds().min.x
                    + view.battlefield_bounds().max.y
                    - view.battlefield_bounds().min.y,
                tick: 0,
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
