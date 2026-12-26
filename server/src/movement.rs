//! Public forced movement State; all position changes are committed through Outcome.
use crate::battle::{BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation};
use crate::geometry::Point;
use std::any::Any;

/// A requested instantaneous movement uses the same delayed, graded commit as
/// other effects; it never mutates or restarts an active casting State.
pub struct InstantMove {
    pub target: StateId,
    pub destination: Point,
}
/// A virtual movement is based on the unit's position at activation and never
/// triggers the player's movement-card or afterimage lifecycle.
pub struct RelativeInstantMove {
    pub target: StateId,
    pub delta: Point,
}
impl State for RelativeInstantMove {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let Some(unit) = view.get(self.target).and_then(|s| s.unit()) else {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        };
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::InstantDisplacement {
                    to: unit.dynamic.position + self.delta,
                    own_half: false,
                    propagate_owner_move: false,
                },
            }],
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
impl State for InstantMove {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut out = Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::InstantDisplacement {
                    to: self.destination,
                    own_half: true,
                    propagate_owner_move: true,
                },
            }],
            ..Outcome::default()
        };
        if let Some(player) = view
            .get(self.target)
            .and_then(|s| s.as_any().downcast_ref::<crate::battle::PlayerState>())
        {
            let cfg = &view.config().teleporter;
            let echo = player.data.echo.as_deref() == Some("teleporter");
            let partner = player.data.apparition_providers.iter().any(|id| {
                view.get(*id).is_some_and(|state| {
                    !state.is_dead() && state.unit().is_some_and(|u| u.dynamic.health > 0.)
                })
            });
            if (echo || partner)
                && player.unit.dynamic.health > 0.
                && player.unit.dynamic.position.distance(self.destination) > 1e-12
            {
                if echo {
                    out.operations.push(TargetOperation {
                        target: self.target,
                        operation: Modification::BeginApparitionBonus,
                    });
                }
                let damage = if partner {
                    (player.unit.base.attack_damage * cfg.partner_retaliation_multiplier).round()
                        * if echo { 2. } else { 1. }
                } else {
                    (player.unit.base.attack_damage * cfg.retaliation_multiplier).round()
                };
                out.spawn
                    .push(Box::new(crate::cards::afterimage::Afterimage::new(
                        player.unit.dynamic.position,
                        player.unit.team,
                        self.target,
                        damage,
                        cfg.afterimage_radius,
                        cfg.retaliation_speed,
                        cfg.afterimage_lifetime,
                    )));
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForceBounds {
    Battlefield,
    OwnHalf,
}

#[derive(Clone, Copy)]
struct MovementRegion {
    parent: StateId,
    center: Point,
    half: Point,
    angle: f64,
}

pub struct ForcedMove {
    target: StateId,
    from: Point,
    to: Point,
    elapsed: f64,
    duration: f64,
    bounds: ForceBounds,
    owner: usize,
    kind: &'static str,
    priority: i32,
    relative: bool,
    rebase: bool,
    /// Optional owning State, used to observe this specific motion's lifetime.
    parent: Option<StateId>,
    lifetime_guard: Option<StateId>,
    region: Option<MovementRegion>,
}
impl ForcedMove {
    pub fn new(target: StateId, from: Point, to: Point, duration: f64) -> Option<Self> {
        if ![from.x, from.y, to.x, to.y, duration]
            .iter()
            .all(|v| v.is_finite())
            || duration <= 0.0
        {
            return None;
        }
        Some(Self {
            target,
            from,
            to,
            elapsed: 0.,
            duration,
            bounds: ForceBounds::Battlefield,
            owner: 0,
            kind: "unspecified",
            priority: 0,
            relative: false,
            rebase: false,
            parent: None,
            lifetime_guard: None,
            region: None,
        })
    }
    pub fn with_source(mut self, owner: usize, kind: &'static str) -> Self {
        self.owner = owner;
        self.kind = kind;
        self
    }
    /// Explicit mechanism priority; current confirmed controls use the same level.
    #[allow(dead_code)]
    pub fn with_priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }
    pub(crate) fn target(&self) -> StateId {
        self.target
    }
    pub(crate) fn parent(&self) -> Option<StateId> {
        self.parent
    }
    pub(crate) fn region_owner(&self) -> Option<StateId> {
        self.region.map(|region| region.parent)
    }
    pub fn with_parent(mut self, parent: StateId) -> Self {
        self.parent = Some(parent);
        self
    }
    /// The movement ends when the owning control is no longer valid.
    pub(crate) fn while_alive(mut self, guard: StateId) -> Self {
        self.lifetime_guard = Some(guard);
        self
    }
    /// Limit a continuous control to its owning region and lifecycle.
    pub(crate) fn while_inside(
        mut self,
        parent: StateId,
        center: Point,
        half: Point,
        angle: f64,
    ) -> Self {
        self.region = Some(MovementRegion {
            parent,
            center,
            half,
            angle,
        });
        self
    }
    pub(crate) fn lift_progress(&self) -> Option<f64> {
        (self.kind == "exploding_sand").then_some((self.elapsed / self.duration).clamp(0., 1.))
    }
    pub(crate) fn newer_than(&self, other: &Self) -> bool {
        if self.priority != other.priority {
            return self.priority > other.priority;
        }
        let fresh = self.elapsed == 0.;
        let other_fresh = other.elapsed == 0.;
        if fresh != other_fresh {
            return fresh;
        }
        let key = (self.owner, self.kind);
        let other_key = (other.owner, other.kind);
        if key != other_key {
            return key < other_key;
        }
        [
            self.from.x,
            self.from.y,
            self.to.x,
            self.to.y,
            self.duration,
        ]
        .into_iter()
        .zip([
            other.from.x,
            other.from.y,
            other.to.x,
            other.to.y,
            other.duration,
        ])
        .find_map(|(a, b)| {
            let order = a.total_cmp(&b);
            (order != std::cmp::Ordering::Equal).then_some(order == std::cmp::Ordering::Less)
        })
        .unwrap_or(false)
    }
    pub fn within_own_half(mut self) -> Self {
        self.bounds = ForceBounds::OwnHalf;
        self
    }
    /// Keep the intended displacement when a newly activated control takes over.
    pub fn relative(mut self) -> Self {
        self.relative = true;
        self
    }
    pub fn rebase_from_current(mut self) -> Self {
        self.rebase = true;
        self
    }
}
impl State for ForcedMove {
    fn collision_override_target(&self, view: &BattleView<'_>) -> Option<StateId> {
        (!self.reject_pending(view)).then_some(self.target())
    }
    fn grade(&self) -> Grade {
        Grade(1)
    }
    fn reject_pending(&self, view: &BattleView<'_>) -> bool {
        if self.lifetime_guard.is_some_and(|id| {
            view.get(id)
                .is_none_or(|state| !state.permits_owned_forced_move(view))
        }) {
            return true;
        }
        if let Some(region) = self.region {
            if view.get(region.parent).is_none()
                || view
                    .get(self.target)
                    .and_then(|s| s.unit())
                    .is_none_or(|u| {
                        !crate::geometry::oriented_rect_circle_intersect(
                            region.center,
                            region.half,
                            region.angle,
                            u.dynamic.position,
                            u.hit_radius,
                        )
                    })
            {
                return true;
            }
        }
        view.get(self.target).is_none_or(|state| {
            state.is_dead()
                || !state.permits_skill_displacement()
                || state
                    .unit()
                    .is_none_or(|unit| unit.dynamic.health <= 0. || unit.effective().control_immune)
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        if self.reject_pending(view) {
            return Outcome {
                finish: true,
                ..Outcome::default()
            };
        }
        let Some(state) = view.get(self.target) else {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        };
        let Some(unit) = state.unit() else {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        };
        if state.is_dead()
            || !state.permits_skill_displacement()
            || unit.dynamic.health <= 0.
            || unit.effective().control_immune
        {
            return Outcome {
                finish: true,
                ..Default::default()
            };
        }
        let next = (self.elapsed + view.dt).min(self.duration);
        // A previous control can move the target between creation and activation.
        let from = if self.elapsed == 0. && (self.relative || self.rebase) {
            unit.dynamic.position
        } else {
            self.from
        };
        let to = if self.elapsed == 0. && self.relative {
            from + (self.to - self.from)
        } else {
            self.to
        };
        let completed = next >= self.duration - 1e-12;
        Outcome {
            own_update: Some(Box::new((next, from, to))),
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::ForcePosition {
                    from,
                    to,
                    progress: next / self.duration,
                    bounds: self.bounds,
                    stop_at_boundary: self.relative,
                },
            }],
            finish: completed,
            events: if completed {
                self.parent
                    .map(|parent| crate::cards::CardEvent::ForcedMovementCompleted {
                        parent,
                        target: self.target,
                    })
                    .into_iter()
                    .collect()
            } else {
                Vec::new()
            },
            ..Default::default()
        }
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if let Ok(value) = update.downcast::<(f64, Point, Point)>() {
            (self.elapsed, self.from, self.to) = *value;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
