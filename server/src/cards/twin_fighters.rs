//! A paired summon with independent attacks and an owned survivor recovery.
use super::{CardEvent, CastContext};
use crate::attributes::Modifier;
use crate::battle::{
    BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, Unit, UNIT_GRADE,
};
use crate::geometry::Point;
use std::{any::Any, collections::BTreeMap};

pub fn valid(p: &BTreeMap<String, f64>) -> bool {
    super::troll::valid(p)
        && [
            "formation_offset",
            "projectile_speed",
            "intercept_radius",
            "recovery_delay",
            "recovery_duration",
        ]
        .iter()
        .all(|k| p.get(*k).is_some_and(|v| v.is_finite() && *v > 0.))
}
pub struct Pair(CastContext);
impl Pair {
    pub fn new(ctx: CastContext) -> Option<Self> {
        (valid(&ctx.values) && super::troll::values(&ctx.values)).then_some(Self(ctx))
    }
}
impl State for Pair {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.0)
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let origin = self.0.origin.unwrap_or(self.0.target);
        let d = (self.0.target - origin).normalized().unwrap_or(Point {
            x: self.0.facing.cos(),
            y: self.0.facing.sin(),
        });
        let n = Point { x: -d.y, y: d.x } * self.0.values["formation_offset"];
        let mut out = Outcome {
            finish: true,
            ..Outcome::default()
        };
        for offset in [n, n * -1.] {
            let mut ctx = self.0.clone();
            ctx.target = view.battlefield_bounds().clamp(ctx.target + offset);
            if let Some(inner) = super::troll::Troll::new(ctx.clone()) {
                out.spawn.push(Box::new(Brother {
                    inner,
                    ctx,
                    pair: id,
                    phase: Phase::Normal,
                }));
            }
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
#[derive(Clone, Copy)]
enum Phase {
    Normal,
    Waiting(f64),
    Recovering(f64),
    Enraged,
}
struct Brother {
    inner: super::troll::Troll,
    ctx: CastContext,
    pair: StateId,
    phase: Phase,
}
type Update = (Phase, Option<Box<dyn Any + Send>>);
impl State for Brother {
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn unit(&self) -> Option<&Unit> {
        self.inner.unit()
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        self.inner.unit_mut()
    }
    fn combat_target(&self) -> Option<&Unit> {
        if matches!(self.phase, Phase::Recovering(_)) {
            None
        } else {
            self.inner.unit()
        }
    }
    fn can_be_auto_target(&self) -> bool {
        !matches!(self.phase, Phase::Recovering(_))
    }
    fn tracking_target_available(&self) -> bool {
        !matches!(self.phase, Phase::Recovering(_))
    }
    fn incoming_damage_multiplier(&self, _: bool) -> f64 {
        if matches!(self.phase, Phase::Recovering(_)) {
            0.
        } else {
            1.
        }
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
        false
    }
    fn unit_visual_name(&self) -> Option<&'static str> {
        if matches!(self.phase, Phase::Recovering(_)) {
            None
        } else {
            self.inner.unit_visual_name().map(|_| "双子")
        }
    }
    fn collision_profile(
        &self,
        p: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        if matches!(self.phase, Phase::Recovering(_)) {
            None
        } else {
            self.inner.collision_profile(p)
        }
    }
    fn permits_skill_displacement(&self) -> bool {
        !matches!(self.phase, Phase::Recovering(_))
    }
    fn autonomous_displacement(&self, id: StateId, view: &BattleView<'_>) -> Point {
        if matches!(self.phase, Phase::Recovering(_)) {
            Point { x: 0., y: 0. }
        } else {
            self.inner.autonomous_displacement(id, view)
        }
    }
    fn collision_committed_update(&self, u: Box<dyn Any + Send>) -> Box<dyn Any + Send> {
        match u.downcast::<Update>() {
            Ok(v) => {
                let (phase, inner) = *v;
                Box::new((
                    phase,
                    inner.map(|u| self.inner.collision_committed_update(u)),
                ))
            }
            Err(u) => u,
        }
    }
    fn step(&self, id: StateId, view: &BattleView<'_>) -> Outcome {
        let mut phase = self.phase;
        if matches!(phase,Phase::Normal) && view.events().any(|e|matches!(e,CardEvent::OwnedSummonDied{parent,unit} if *parent==self.pair && *unit!=id)) {
            phase=Phase::Waiting(self.ctx.values["recovery_delay"]);
        }
        if let Phase::Waiting(left) = phase {
            if !self.inner.unit().unwrap().modifiers.has_any_control() {
                let left = left - view.dt;
                if left <= 1e-9 {
                    return Outcome {
                        own_update: Some(Box::new((
                            Phase::Recovering(self.ctx.values["recovery_duration"]),
                            None::<Box<dyn Any + Send>>,
                        ))),
                        spawn: vec![Box::new(HealMissing { id })],
                        ..Outcome::default()
                    };
                }
                phase = Phase::Waiting(left);
            }
        }
        if let Phase::Recovering(left) = phase {
            let left = left - view.dt;
            let phase = if left <= 1e-9 {
                Phase::Enraged
            } else {
                Phase::Recovering(left)
            };
            return Outcome {
                own_update: Some(Box::new((phase, None::<Box<dyn Any + Send>>))),
                ..Outcome::default()
            };
        }
        let mut out = self.inner.step(id, view);
        out.own_update = Some(Box::new((phase, out.own_update.take())));
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(v) = u.downcast::<Update>() {
            let (phase, inner) = *v;
            if let Some(inner) = inner {
                self.inner.apply_update(inner);
            }
            if let Some(unit) = self.inner.unit_mut() {
                if matches!(phase, Phase::Recovering(_)) {
                    unit.modifiers
                        .register(StateId(0), 91, Modifier::DamageTaken(0.), false);
                } else {
                    unit.modifiers.remove(StateId(0), 91);
                }
                if matches!(phase, Phase::Enraged) {
                    unit.modifiers
                        .register(StateId(0), 92, Modifier::AttackSpeed(2.), false);
                }
            }
            self.phase = phase;
        }
    }
    fn death_outcome(&self, id: StateId) -> Outcome {
        Outcome {
            finish: true,
            events: vec![CardEvent::OwnedSummonDied {
                parent: self.pair,
                unit: id,
            }],
            ..Outcome::default()
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct HealMissing {
    id: StateId,
}
impl State for HealMissing {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let operations = view
            .get(self.id)
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.)
            .map(|u| {
                vec![TargetOperation {
                    target: self.id,
                    operation: Modification::Heal {
                        amount: (u.base.max_health - u.dynamic.health).max(0.),
                        source: Some(self.id),
                    },
                }]
            })
            .unwrap_or_default();
        Outcome {
            finish: true,
            operations,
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
