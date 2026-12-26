//! Player-clone clones are Units with independent attack and health lifecycles.
use super::CastContext;
use crate::attack::{advance_timing_configured, effective_attack_rate, AttackPhase, AttackTiming};
use crate::attributes::{BaseAttributes, Modifiers};
use crate::battle::{
    BattleView, Grade, Height, Modification, Outcome, State, StateId, TargetOperation, Unit,
    UnitDynamic, UnitKind, UNIT_GRADE,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    ["damage_ratio", "summon_team_limit"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
        && p["summon_team_limit"].fract() == 0.
}
pub fn values(p: &BTreeMap<String, f64>) -> bool {
    ["max_hp", "self_cost"]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub struct Turner(CastContext);
impl Turner {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && values(&ctx.values)).then_some(Self(ctx))
    }
}
impl State for Turner {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn summon_reservation(&self) -> usize {
        1
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(source_state) = view.get(self.0.source) else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let Some(source) = source_state.unit() else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        let config = view.config();
        let attack_timing = source_state.basic_attack_timing().unwrap_or_else(|| {
            AttackTiming::cycle(
                config.player_attack_windup,
                config.player_attack_period,
                config.player_attack_fixed,
            )
        });
        let player = view
            .get(self.0.source)
            .and_then(|s| s.as_any().downcast_ref::<crate::battle::PlayerState>());
        let normal_attack_striker_phase = player
            .filter(|p| p.data.echo.as_deref() == Some("normal_attack_striker"))
            .map(|p| p.attack.normal_attack_striker_commits);
        let healer_owner = player
            .filter(|p| p.data.echo.as_deref() == Some("healer"))
            .map(|_| self.0.source);
        let attack_damage = if let Some(player) = player {
            crate::attack::player_damage(player, view.config())
        } else {
            source.base.attack_damage
        };
        let unit = Unit {
            base: BaseAttributes {
                max_health: self.0.values["max_hp"],
                move_speed: source.base.move_speed,
                attack_speed: source.base.attack_speed,
                attack_damage: super::invocation_damage(
                    &self.0,
                    (attack_damage * self.0.values["damage_ratio"]).round(),
                ),
                attack_range: source.base.attack_range
                    + if normal_attack_striker_phase.is_some() {
                        view.config().normal_attack_striker.range_bonus
                    } else {
                        0.
                    },
            },
            dynamic: UnitDynamic {
                position: self.0.target,
                facing: source.dynamic.facing,
                health: self.0.values["max_hp"],
            },
            modifiers: Modifiers::default(),
            team: self.0.team,
            kind: UnitKind::Clone,
            height: Height::Ground,
            hit_radius: source.hit_radius,
        };
        Outcome {
            finish: true,
            spawn: vec![Box::new(CloneUnit {
                ctx: self.0.clone(),
                unit,
                attack: AttackPhase::Ready,
                attack_timing,
                target: None,
                motion: None,
                normal_attack_striker_phase,
                healer_owner,
                inherited_swell: super::strengthen_liquid::inheritance(view, self.0.source),
                inherited_control_immune_carrots: super::control_immune_carrot::ControlImmuneCarrot::snapshot(
                    view,
                    self.0.source,
                ),
            })],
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
pub(crate) struct CloneUnit {
    ctx: CastContext,
    unit: Unit,
    attack: AttackPhase,
    attack_timing: AttackTiming,
    target: Option<StateId>,
    motion: Option<(Point, f64)>,
    normal_attack_striker_phase: Option<u64>,
    healer_owner: Option<StateId>,
    inherited_swell: Option<super::strengthen_liquid::InheritedSwell>,
    inherited_control_immune_carrots: Vec<CastContext>,
}
struct CloneUpdate {
    attack: AttackPhase,
    target: Option<StateId>,
    position: Point,
    facing: f64,
    motion: Option<(Point, f64)>,
    normal_attack_striker_phase: Option<u64>,
}
impl State for CloneUnit {
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn basic_attack_timing(&self) -> Option<AttackTiming> {
        Some(self.attack_timing)
    }
    fn unit(&self) -> Option<&Unit> {
        Some(&self.unit)
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        Some(&mut self.unit)
    }
    fn collision_profile(
        &self,
        _: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        Some(crate::collision::Profile {
            radius: self.unit.hit_radius,
            placement_radius: Some(self.unit.hit_radius),
            separates: true,
            accepts_displacement: true,
            special_stationary: false,
        })
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn unit_visual_name(&self) -> Option<&'static str> {
        Some("分身")
    }
    fn autonomous_displacement(&self, id: StateId, view: &BattleView<'_>) -> Point {
        self.step(id, view)
            .own_update
            .as_ref()
            .and_then(|u| u.downcast_ref::<CloneUpdate>())
            .map_or(Point { x: 0., y: 0. }, |update| {
                update.position - self.unit.dynamic.position
            })
    }
    fn collision_committed_update(&self, update: Box<dyn Any + Send>) -> Box<dyn Any + Send> {
        match update.downcast::<CloneUpdate>() {
            Ok(mut v) => {
                v.position = self.unit.dynamic.position;
                v
            }
            Err(v) => v,
        }
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut motion = self.motion;
        let mut teleport = None;
        if view.get(self.ctx.source).and_then(|s| s.player_identity()) == Some(self.ctx.owner) {
            for event in view.events() {
                if let super::CardEvent::PlayerMoveAccepted { owner, delta } = event {
                    if *owner == self.ctx.owner {
                        motion = delta.normalized().map(|d| (d, delta.length()));
                    }
                }
                if let super::CardEvent::PlayerTeleportCommitted { owner, delta } = event {
                    if *owner == self.ctx.owner {
                        teleport = Some(*delta);
                        motion = None;
                    }
                }
            }
        }
        let forced = view.iter().any(|(_, s)| {
            s.as_any()
                .downcast_ref::<crate::movement::ForcedMove>()
                .is_some_and(|m| m.target() == id)
        });
        let mut position = self.unit.dynamic.position;
        let mut facing = self.unit.dynamic.facing;
        if !forced && !self.unit.effective().block_move {
            if let Some((direction, remaining)) = motion {
                let distance = (crate::attributes::effective_move_speed(
                    self.unit.base.move_speed,
                    self.unit.effective().move_speed_multiplier,
                ) * view.dt)
                    .min(remaining);
                let next = view
                    .battlefield_bounds()
                    .clamp(position + direction * distance);
                let actual = next.distance(position);
                position = next;
                if actual > 1e-12 {
                    facing = direction.y.atan2(direction.x);
                }
                motion = if actual + 1e-9 < distance || remaining - actual <= 1e-9 {
                    None
                } else {
                    Some((direction, remaining - actual))
                };
            }
        }
        let candidates = crate::targeting::ranked_combat_targets(
            view,
            self.unit.dynamic.position,
            self.unit.team,
            self.unit.base.attack_range,
            |_, _| true,
            |_| 0,
        );
        let enemy_target = self
            .target
            .filter(|id| candidates.iter().any(|c| c.id == *id))
            .or_else(|| candidates.first().map(|c| c.id));
        let target = if self.healer_owner.is_some()
            && self.unit.modifiers.crystal_groups.is_empty()
        {
            self.target
                .filter(|target| {
                    crate::attack::healer_unit_heal_valid(
                        &self.unit,
                        id,
                        self.ctx.owner,
                        *target,
                        view,
                    )
                })
                .or_else(|| {
                    crate::attack::select_healer_unit_ally(&self.unit, id, self.ctx.owner, view)
                })
                .or(enemy_target)
        } else {
            enemy_target
        };
        let cfg = view.config();
        let (attack, fired) = advance_timing_configured(
            self.attack.clone(),
            target,
            self.unit.effective().block_attack,
            effective_attack_rate(
                self.unit.base.attack_speed,
                self.unit.effective().attack_speed_multiplier,
            ),
            view.dt,
            self.attack_timing,
        );
        let mut normal_attack_striker_phase = self.normal_attack_striker_phase;
        let mut out = Outcome::default();
        if let Some(buff) = self.inherited_swell {
            out.spawn.push(buff.into_state(id));
        }
        out.spawn.extend(
            self.inherited_control_immune_carrots
                .iter()
                .cloned()
                .map(|ctx| super::control_immune_carrot::ControlImmuneCarrot::inherited(ctx, id)),
        );
        if let Some(delta) = teleport {
            out.spawn
                .push(Box::new(crate::movement::RelativeInstantMove {
                    target: id,
                    delta,
                }));
        }
        if let Some(target) = fired {
            if let Some(position) = view.get(target).and_then(|s| s.position()) {
                normal_attack_striker_phase = normal_attack_striker_phase.map(|phase| phase.saturating_add(1));
                if self.healer_owner.is_some()
                    && crate::attack::healer_unit_heal_valid(
                        &self.unit,
                        id,
                        self.ctx.owner,
                        target,
                        view,
                    )
                {
                    let owner_commits = self
                        .healer_owner
                        .and_then(|owner| view.get(owner))
                        .and_then(|s| s.as_any().downcast_ref::<crate::battle::PlayerState>())
                        .map_or(0, |p| p.attack.healer_commits);
                    let p = &cfg.healer;
                    let layers =
                        (owner_commits.saturating_add(1) / p.attacks_per_layer).min(p.max_layers);
                    let unit = view.get(target).and_then(|s| s.unit()).unwrap();
                    let factor = if unit.kind == UnitKind::Player {
                        1.
                    } else {
                        p.summon_multiplier + p.bonus_per_layer * layers as f64
                    };
                    out.spawn.push(Box::new(super::healer::HealShot {
                        position: self.unit.dynamic.position,
                        target,
                        source: id,
                        team: self.unit.team,
                        amount: (self.unit.base.attack_damage * p.heal_multiplier * factor).round(),
                        speed: cfg.test_projectile_speed,
                        remaining: cfg.player_projectile_lifetime,
                    }));
                } else if normal_attack_striker_phase.is_some_and(|phase| phase % 2 == 0) {
                    let p = &cfg.normal_attack_striker;
                    out.spawn.push(Box::new(super::normal_attack_striker::Shot {
                        position: self.unit.dynamic.position,
                        target,
                        source: id,
                        team: self.unit.team,
                        damage: self.unit.base.attack_damage,
                        speed: p.first_speed,
                        bounce_speed: p.bounce_speed,
                        bounce_range: p.bounce_range,
                        remaining: cfg.player_projectile_lifetime,
                        bounced: false,
                        seed: cfg.battle_seed.unwrap_or(0) ^ id.0 ^ view.tick(),
                    }));
                } else {
                    out.spawn.push(Box::new(
                        crate::projectile::Projectile::tracking_with_damage(
                            cfg,
                            self.unit.dynamic.position,
                            position,
                            target,
                            self.unit.team,
                            Some(id),
                            cfg.player_projectile_lifetime,
                            Grade(2),
                            self.unit.base.attack_damage,
                            cfg.player_projectile_unit_radius,
                        ),
                    ));
                }
                out.spawn.push(Box::new(AttackCost {
                    source: id,
                    amount: self.ctx.values["self_cost"],
                    healer_owner: self.healer_owner,
                }));
            }
        }
        out.own_update = Some(Box::new(CloneUpdate {
            attack,
            target,
            position,
            facing,
            motion,
            normal_attack_striker_phase,
        }));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<CloneUpdate>() {
            self.attack = v.attack;
            self.target = v.target;
            self.unit.dynamic.position = v.position;
            self.unit.dynamic.facing = v.facing;
            self.motion = v.motion;
            self.normal_attack_striker_phase = v.normal_attack_striker_phase;
            self.inherited_swell = None;
            self.inherited_control_immune_carrots.clear();
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct AttackCost {
    source: StateId,
    amount: f64,
    healer_owner: Option<StateId>,
}
impl State for AttackCost {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        let mut out = Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.source,
                operation: Modification::HealthCost {
                    amount: self.amount,
                },
            }],
            ..Outcome::default()
        };
        if let Some(owner) = self.healer_owner {
            out.operations.push(TargetOperation {
                target: owner,
                operation: Modification::HealerAttackCommitted,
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
