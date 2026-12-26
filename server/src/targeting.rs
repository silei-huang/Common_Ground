//! Read-only target selection. Callers supply eligibility and priority policy.
use crate::battle::{BattleView, Height, StateId, Team, UnitKind};
use crate::geometry::Point;

/// Sorting is based on target edge distance; StateId resolves exact ties.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub id: StateId,
    pub kind: UnitKind,
    pub height: Height,
    pub edge_distance: f64,
}

/// Select the nearest eligible unit to a world-space aim point whose hit circle
/// intersects the selection circle. Eligibility remains a caller policy.
pub fn nearest_unit_in_circle(
    view: &BattleView<'_>,
    center: Point,
    radius: f64,
    eligible: impl Fn(StateId, &dyn crate::battle::State, &crate::battle::Unit) -> bool,
) -> Option<StateId> {
    if !radius.is_finite() || radius < 0. || !center.x.is_finite() || !center.y.is_finite() {
        return None;
    }
    view.iter()
        .filter_map(|(id, state)| {
            let unit = state.unit()?;
            let distance = unit.dynamic.position.distance(center);
            (distance.is_finite()
                && distance <= unit.hit_radius + radius
                && eligible(id, state, unit))
            .then_some((id, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
        .map(|(id, _)| id)
}

pub fn ranked_enemies(
    view: &BattleView<'_>,
    origin: Point,
    team: Team,
    range: f64,
    eligible: impl Fn(UnitKind, Height) -> bool,
    priority: impl Fn(UnitKind) -> u8,
) -> Vec<Candidate> {
    ranked_enemies_impl(view, origin, team, range, eligible, priority, false)
}

/// Summons may also attack independently damageable bodies without Unit HP.
/// Keep this opt-in until every other caller handles such targets end to end.
pub(crate) fn ranked_combat_targets(
    view: &BattleView<'_>,
    origin: Point,
    team: Team,
    range: f64,
    eligible: impl Fn(UnitKind, Height) -> bool,
    priority: impl Fn(UnitKind) -> u8,
) -> Vec<Candidate> {
    ranked_enemies_impl(view, origin, team, range, eligible, priority, true)
}

fn ranked_enemies_impl(
    view: &BattleView<'_>,
    origin: Point,
    team: Team,
    range: f64,
    eligible: impl Fn(UnitKind, Height) -> bool,
    priority: impl Fn(UnitKind) -> u8,
    include_auxiliary: bool,
) -> Vec<Candidate> {
    if !range.is_finite() || range < 0.0 || !origin.x.is_finite() || !origin.y.is_finite() {
        return Vec::new();
    }
    let mut found: Vec<_> = view
        .iter()
        .filter_map(|(id, state)| {
            let (target_team, position, radius, kind, height, alive, invisible) =
                if let Some(unit) = state.combat_target() {
                    (
                        unit.team,
                        unit.dynamic.position,
                        unit.hit_radius,
                        unit.kind,
                        unit.height,
                        unit.dynamic.health > 0.,
                        unit.effective().invisible,
                    )
                } else if include_auxiliary {
                    let target = state.auxiliary_target()?;
                    (
                        target.team,
                        target.position,
                        target.radius,
                        target.kind,
                        target.height,
                        true,
                        false,
                    )
                } else {
                    return None;
                };
            if target_team == team
                || state.is_dead()
                || !alive
                || !state.can_be_auto_target()
                || view.protected_from(id, team, origin)
                || invisible
                || !eligible(kind, height)
            {
                return None;
            }
            let edge_distance = (origin.distance(position) - radius).max(0.0);
            (edge_distance.is_finite() && edge_distance <= range).then_some(Candidate {
                id,
                kind,
                height,
                edge_distance,
            })
        })
        .collect();
    sort_candidates(&mut found, priority);
    found
}

/// Area damage may hit invisible units; caller supplies additional legality rules.
pub(crate) fn nearest_forced_target(
    modifiers: &crate::attributes::Modifiers,
    view: &BattleView<'_>,
    origin: Point,
) -> Option<StateId> {
    modifiers
        .forced_attack_targets()
        .filter_map(|id| {
            let state = view.get(id)?;
            let unit = state.unit()?;
            (!state.is_dead() && unit.dynamic.health > 0.)
                .then_some((id, origin.distance(unit.dynamic.position)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
        .map(|v| v.0)
}

pub fn enemies_in_circle(
    view: &BattleView<'_>,
    center: Point,
    team: Team,
    radius: f64,
    source: Option<Point>,
    eligible: impl Fn(UnitKind, Height) -> bool,
) -> Vec<StateId> {
    if !radius.is_finite() || radius < 0.0 || !center.x.is_finite() || !center.y.is_finite() {
        return Vec::new();
    }
    view.iter()
        .filter_map(|(id, state)| {
            let (target_team, position, hit_radius, kind, height, alive) =
                if let Some(unit) = state.combat_target() {
                    (
                        unit.team,
                        unit.dynamic.position,
                        unit.hit_radius,
                        unit.kind,
                        unit.height,
                        unit.dynamic.health > 0.,
                    )
                } else {
                    let body = state.auxiliary_target()?;
                    (
                        body.team,
                        body.position,
                        body.radius,
                        body.kind,
                        body.height,
                        true,
                    )
                };
            (target_team != team
                && !state.is_dead()
                && alive
                && source.is_none_or(|origin| !view.protected_from(id, team, origin))
                && eligible(kind, height)
                && crate::geometry::circles_intersect(center, radius, position, hit_radius))
            .then_some(id)
        })
        .collect()
}

fn sort_candidates(found: &mut [Candidate], priority: impl Fn(UnitKind) -> u8) {
    found.sort_by(|a, b| {
        priority(a.kind)
            .cmp(&priority(b.kind))
            .then_with(|| a.edge_distance.total_cmp(&b.edge_distance))
            .then(a.id.cmp(&b.id))
    });
}

#[cfg(test)]
#[path = "targeting/tests/tests.rs"]
mod tests;
