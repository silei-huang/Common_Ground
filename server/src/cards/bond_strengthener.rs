//! Per-owner BondStrengthener link and independently expiring target contributions.
use crate::attributes::Modifier;
use crate::battle::{
    AreaVisual, BattleView, Grade, Modification, Outcome, State, StateId, TargetOperation, UnitKind,
};
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
};

#[derive(Clone)]
struct Record {
    layers: u8,
    decay: f64,
    permanent: bool,
    wizard: bool,
}
#[derive(Clone, Default)]
struct Progress {
    linked: Option<StateId>,
    elapsed: f64,
    records: BTreeMap<StateId, Record>,
}
pub struct BondStrengthener {
    owner: StateId,
    progress: Progress,
}
impl BondStrengthener {
    pub fn new(owner: StateId) -> Self {
        Self {
            owner,
            progress: Progress::default(),
        }
    }
}
fn target_values(
    p: &Progress,
    target: StateId,
    rate: f64,
    cfg: &crate::battle::BondStrengthenerEchoConfig,
) -> [Option<f64>; 3] {
    let Some(r) = p.records.get(&target) else {
        return [None, None, None];
    };
    let full = r.permanent || (r.wizard && r.layers == 3 && p.linked == Some(target));
    [
        if r.layers > 0 {
            Some(1. + rate * r.layers as f64)
        } else {
            None
        },
        if full {
            Some(if r.wizard {
                cfg.wizard_attack_speed
            } else {
                cfg.summon_attack_speed
            })
        } else {
            None
        },
        if full { Some(cfg.move_speed) } else { None },
    ]
}
fn owner_full(p: &Progress) -> bool {
    p.linked
        .and_then(|id| p.records.get(&id))
        .is_some_and(|r| r.wizard && r.layers == 3)
}
fn change(
    out: &mut Outcome,
    target: StateId,
    id: u32,
    old: Option<f64>,
    new: Option<f64>,
    make: impl Fn(f64) -> Modifier,
) {
    if old == new {
        return;
    }
    out.operations.push(TargetOperation {
        target,
        operation: match new {
            Some(value) => Modification::Register {
                id,
                value: make(value),
                control: false,
            },
            None => Modification::RemoveModifier { id },
        },
    });
}
impl State for BondStrengthener {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn area_visual(&self, view: &BattleView<'_>) -> Option<AreaVisual> {
        let target = self.progress.linked?;
        let owner = view.get(self.owner)?.unit()?;
        let linked = view.get(target)?.unit()?;
        // Public visuals must not disclose invisible allied positions to opponents.
        if owner.effective().invisible || linked.effective().invisible {
            return None;
        }
        let a = owner.dynamic.position;
        let b = linked.dynamic.position;
        Some(AreaVisual {
            half_angle: None,
            center: a,
            source: Some(b),
            radius: view.config().bond_strengthener.disconnect_center,
            progress: self
                .progress
                .records
                .get(&target)
                .map_or(0., |r| r.layers as f64 / 3.),
            visual: "bond_strengthener_link",
            health: None,
            max_health: None,
        })
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let cfg = &view.config().bond_strengthener;
        let rate = if view.config().is_duo() {
            cfg.duo_damage_per_level
        } else {
            cfg.solo_damage_per_level
        };
        let owner = view
            .get(self.owner)
            .filter(|s| !s.is_dead())
            .and_then(|s| s.unit())
            .filter(|u| u.dynamic.health > 0.);
        let mut next = self.progress.clone();
        next.records.retain(|target, _| {
            view.get(*target)
                .is_some_and(|s| !s.is_dead() && s.unit().is_some_and(|u| u.dynamic.health > 0.))
        });
        let mut broken = None;
        if let Some(target) = next.linked {
            let valid = owner
                .zip(view.get(target).and_then(|s| s.unit()))
                .is_some_and(|(a, b)| {
                    b.dynamic.health > 0.
                        && a.team == b.team
                        && a.dynamic.position.distance(b.dynamic.position)
                            <= cfg.disconnect_center + 1e-9
                });
            if !valid {
                if let Some(r) = next.records.get_mut(&target) {
                    if r.wizard {
                        next.records.remove(&target);
                    } else {
                        r.decay = cfg.decay_interval;
                    }
                }
                next.linked = None;
                next.elapsed = 0.;
                broken = Some(target);
            }
        }
        for (&target, r) in &mut next.records {
            if Some(target) != next.linked && !r.permanent && Some(target) != broken {
                r.decay -= view.dt;
                while r.decay <= 1e-9 && r.layers > 0 {
                    r.layers -= 1;
                    r.decay += cfg.decay_interval;
                }
            }
        }
        next.records
            .retain(|target, r| r.layers > 0 || r.permanent || Some(*target) == next.linked);
        if let Some(target) = next.linked {
            next.elapsed += view.dt;
            if next.elapsed + 1e-9 >= cfg.level_interval {
                next.elapsed -= cfg.level_interval;
                if let Some(r) = next.records.get_mut(&target) {
                    r.layers = (r.layers + 1).min(3);
                    if r.layers == 3 && !r.wizard {
                        r.permanent = true;
                        next.linked = None;
                        next.elapsed = 0.;
                    }
                }
            }
        } else if let Some(source) = owner {
            let mut choices: Vec<_> = view
                .iter()
                .filter_map(|(id, s)| {
                    let u = s.unit()?;
                    let distance = source.dynamic.position.distance(u.dynamic.position);
                    (id != self.owner
                        && u.team == source.team
                        && !s.is_dead()
                        && u.dynamic.health > 0.
                        && u.kind != UnitKind::Structure
                        && !next.records.get(&id).is_some_and(|r| r.permanent)
                        && distance - source.hit_radius - u.hit_radius <= cfg.connect_edge + 1e-9)
                        .then_some((id, distance))
                })
                .collect();
            choices.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            if let Some((target, _)) = choices.first().copied() {
                let wizard = view
                    .get(target)
                    .and_then(|s| s.unit())
                    .is_some_and(|u| matches!(u.kind, UnitKind::Player | UnitKind::Clone));
                next.records.entry(target).or_insert(Record {
                    layers: 0,
                    decay: cfg.decay_interval,
                    permanent: false,
                    wizard,
                });
                next.linked = Some(target);
                next.elapsed = 0.;
            }
        }
        let mut out = Outcome::default();
        let targets: BTreeSet<_> = self
            .progress
            .records
            .keys()
            .chain(next.records.keys())
            .copied()
            .collect();
        for target in targets {
            let a = target_values(&self.progress, target, rate, cfg);
            let b = target_values(&next, target, rate, cfg);
            change(&mut out, target, 0, a[0], b[0], Modifier::DamageDealt);
            change(&mut out, target, 1, a[1], b[1], Modifier::AttackSpeed);
            change(&mut out, target, 2, a[2], b[2], Modifier::MoveSpeed);
        }
        let a = owner_full(&self.progress);
        let b = owner_full(&next);
        change(
            &mut out,
            self.owner,
            3,
            a.then_some(cfg.wizard_attack_speed),
            b.then_some(cfg.wizard_attack_speed),
            Modifier::AttackSpeed,
        );
        change(
            &mut out,
            self.owner,
            4,
            a.then_some(cfg.move_speed),
            b.then_some(cfg.move_speed),
            Modifier::MoveSpeed,
        );
        if owner.is_none() && next.records.is_empty() {
            out.finish = true;
        } else {
            out.own_update = Some(Box::new(next));
        }
        out
    }
    fn apply_update(&mut self, u: Box<dyn Any + Send>) {
        if let Ok(p) = u.downcast::<Progress>() {
            self.progress = *p;
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
