//! Shared descriptions of automatic cast targeting; no card effect is executed here.
use crate::battle::{BattleView, StateId, Team};
use crate::geometry::{Point, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    PositionIndependent,
    Source,
    Forward,
    Backward,
    NearestEnemy,
    LowestEnemyHealthRatio,
    LowestAllyHealthRatio,
    NearestFriendlySummonOrSelf,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Selection {
    PositionIndependent,
    Position(Point),
    Unit(StateId, Point),
}

/// Reads a single immutable grade snapshot. Equal scores are resolved by StateId;
/// this is a deterministic engineering rule, not a claim about the original game.
pub fn resolve(
    view: &BattleView<'_>,
    source: StateId,
    team: Team,
    strategy: Strategy,
    definition: &crate::player::CardDefinition,
) -> Option<Selection> {
    use Strategy::*;
    let origin = view.get(source)?.unit()?.dynamic.position;
    let selection = match strategy {
        PositionIndependent => Some(Selection::PositionIndependent),
        Source => Some(Selection::Position(origin)),
        NearestEnemy | LowestEnemyHealthRatio => {
            let eligible = |_, height| {
                definition.parameters.get("auto_target_ground_only") != Some(&1.)
                    || height == crate::battle::Height::Ground
            };
            let mut candidates = if definition.effect_id == "animal_eater" {
                crate::targeting::ranked_combat_targets(
                    view,
                    origin,
                    team,
                    f64::MAX,
                    eligible,
                    |_| 0,
                )
            } else {
                crate::targeting::ranked_enemies(view, origin, team, f64::MAX, eligible, |_| 0)
            };
            candidates.sort_by(|a, b| {
                let value = |id: StateId| {
                    view.get(id)
                        .and_then(|s| s.combat_target())
                        .map(|u| {
                            if strategy == NearestEnemy {
                                origin.distance(u.dynamic.position)
                            } else {
                                u.dynamic.health / u.base.max_health
                            }
                        })
                        .or_else(|| {
                            (strategy == NearestEnemy)
                                .then(|| view.get(id)?.position().map(|p| origin.distance(p)))
                                .flatten()
                        })
                        .unwrap_or(f64::INFINITY)
                };
                value(a.id).total_cmp(&value(b.id)).then(a.id.cmp(&b.id))
            });
            let target = candidates
                .first()
                .and_then(|c| view.get(c.id))
                .and_then(|s| s.position());
            if target.is_none()
                && definition.parameters.get("auto_target_requires_enemy") == Some(&1.)
            {
                return None;
            }
            let bounds = view.battlefield_bounds();
            Some(Selection::Position(target.unwrap_or(Point {
                x: (bounds.min.x + bounds.max.x) / 2.,
                y: (bounds.min.y + bounds.max.y) / 2.,
            })))
        }
        LowestAllyHealthRatio => {
            let source_unit = view.get(source)?.unit()?;
            view.iter()
                .filter_map(|(id, state)| {
                    let u = state.unit()?;
                    let distance =
                        origin.distance(u.dynamic.position) - source_unit.hit_radius - u.hit_radius;
                    (u.team == team
                        && !state.is_dead()
                        && u.dynamic.health > 0.
                        && u.base.max_health > 0.
                        && definition
                            .friendly_target_range
                            .is_none_or(|r| distance <= r))
                    .then_some((id, u.dynamic.position, u.dynamic.health / u.base.max_health))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)))
                .map(|(id, p, _)| Selection::Unit(id, p))
        }
        NearestFriendlySummonOrSelf => {
            let candidate = view
                .iter()
                .filter_map(|(id, state)| {
                    let u = state.unit()?;
                    let summon = u.kind == crate::battle::UnitKind::Animal
                        || (u.kind == crate::battle::UnitKind::Structure
                            && state
                                .effect_context()
                                .and_then(|context| {
                                    view.config().card_definitions.get(&context.kind)
                                })
                                .is_some_and(|card| card.category == "summon"));
                    (u.team == team
                        && summon
                        && !state.is_dead()
                        && state.can_be_auto_target()
                        && u.dynamic.health > 0.)
                        .then_some((id, u.dynamic.position, origin.distance(u.dynamic.position)))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
            Some(Selection::Position(candidate.map_or(origin, |(_, p, _)| p)))
        }
        Forward | Backward => {
            let target = directional(
                origin,
                team,
                strategy == Forward,
                view.battlefield_bounds(),
                definition.max_cast_distance.or(definition.target_range),
                definition.current_half_only,
            )?;
            let radius = crate::cards::companion_spawn_radius(definition, view.config().collision);
            let Some(radius) = radius else {
                return Some(Selection::Position(legalize(
                    origin,
                    target,
                    view.battlefield_bounds(),
                    definition,
                )));
            };
            let occupied: Vec<_> = view
                .iter()
                .filter_map(|(_, state)| {
                    crate::battle::placement_occupant(state, view.config().collision)
                })
                .collect();
            farthest_open_on_ray(origin, target, radius, &occupied).map(Selection::Position)
        }
    }?;
    Some(match selection {
        Selection::PositionIndependent => Selection::PositionIndependent,
        Selection::Position(p) => {
            Selection::Position(legalize(origin, p, view.battlefield_bounds(), definition))
        }
        Selection::Unit(id, p) => Selection::Unit(
            id,
            legalize(origin, p, view.battlefield_bounds(), definition),
        ),
    })
}

fn legalize(
    origin: Point,
    target: Point,
    mut bounds: Rect,
    definition: &crate::player::CardDefinition,
) -> Point {
    if definition.current_half_only {
        let middle = (bounds.min.x + bounds.max.x) / 2.;
        if origin.x <= middle {
            bounds.max.x = middle;
        } else {
            bounds.min.x = middle;
        }
    }
    match definition.target_range.or(definition.max_cast_distance) {
        Some(range) => crate::geometry::constrain_cast(origin, target, range, bounds),
        None => bounds.clamp(target),
    }
}

/// Walk backwards from the furthest point over forbidden circle intersections.
/// This is a placement query only: it does not alter collision or unit motion.
fn farthest_open_on_ray(
    origin: Point,
    target: Point,
    radius: f64,
    occupied: &[(Point, f64)],
) -> Option<Point> {
    let sign = (target.x - origin.x).signum();
    if sign == 0. {
        return crate::collision::placement_allowed(target, radius, occupied).then_some(target);
    }
    let mut x = target.x;
    for _ in 0..=occupied.len() {
        let mut next = x;
        for &(center, other) in occupied {
            let combined = radius + other;
            let dy = (target.y - center.y).abs();
            if dy >= combined {
                continue;
            }
            let span = (combined * combined - dy * dy).sqrt();
            if x > center.x - span && x < center.x + span {
                let edge = if sign > 0. {
                    center.x - span - 1e-8
                } else {
                    center.x + span + 1e-8
                };
                if sign > 0. {
                    next = next.min(edge);
                } else {
                    next = next.max(edge);
                }
            }
        }
        if (next - x).abs() < 1e-12 {
            break;
        }
        x = next;
    }
    if (x - origin.x) * sign < 0. {
        return None;
    }
    let result = Point { x, y: target.y };
    crate::collision::placement_allowed(result, radius, occupied).then_some(result)
}

/// The caller supplies the effective identity after resolving dynamic instances such as flashback.
pub fn player_strategy(effect: &str) -> Option<Strategy> {
    use Strategy::*;
    Some(match effect {
        "randomized_book"
        | "random_lightning"
        | "circling_birds"
        | "card_stealer"
        | "speed_increasing_spell"
        | "empty_mind" => PositionIndependent,
        "big_shield" | "small_shield" | "hiding_fog" => Source,
        "spell_copier" | "flying_broomstick" | "troll" | "six_spiders" => Forward,
        "resource_painter" | "centaur_archer" => Backward,
        "biting_cat" | "explosive_firework" | "bouncing_aoe" | "forced_puller" => NearestEnemy,
        "disarming" | "exploding_sand" | "bouncing_dart" => LowestEnemyHealthRatio,
        "area_heal" | "healing_drip" => LowestAllyHealthRatio,
        _ => return None,
    })
}

/// Explicit policy is attached to the effective definition, not the shared effect.
pub fn definition_strategy(definition: &crate::player::CardDefinition) -> Option<Strategy> {
    use Strategy::*;
    match definition.auto_target.as_deref() {
        None => player_strategy(&definition.effect_id),
        Some("position_independent") => Some(PositionIndependent),
        Some("source") => Some(Source),
        Some("forward") => Some(Forward),
        Some("backward") => Some(Backward),
        Some("nearest_enemy") => Some(NearestEnemy),
        Some("lowest_enemy_health_ratio") => Some(LowestEnemyHealthRatio),
        Some("lowest_ally_health_ratio") => Some(LowestAllyHealthRatio),
        Some("nearest_friendly_summon_or_self") => Some(NearestFriendlySummonOrSelf),
        Some(_) => None,
    }
}

/// Player-selectable definitions require an automatic policy. Flashback resolves
/// its effective definition dynamically; unqualified internal effects are exempt.
pub fn valid_definition(definition: &crate::player::CardDefinition) -> bool {
    if !crate::cards::supports(&definition.effect_id) {
        return false;
    }
    if definition.auto_target.is_some() && definition_strategy(definition).is_none() {
        return false;
    }
    if definition.quality.is_none() {
        return true;
    }
    if definition.kind == "spell_copy" {
        return definition.effect_id == "virtual";
    }
    definition_strategy(definition).is_some()
}

#[cfg(test)]
#[path = "auto_target/tests/registration_tests.rs"]
mod registration_tests;

/// Finds the furthest world position along the team's longitudinal axis.
pub fn directional(
    origin: Point,
    team: Team,
    forward: bool,
    bounds: Rect,
    range: Option<f64>,
    half_only: bool,
) -> Option<Point> {
    if !origin.x.is_finite()
        || !origin.y.is_finite()
        || range.is_some_and(|r| !r.is_finite() || r < 0.)
    {
        return None;
    }
    let mut bounds = bounds;
    if half_only {
        let middle = (bounds.min.x + bounds.max.x) / 2.;
        // Existing placement rules use the caster's current half, which need not
        // match its team after a companion crosses the midline.
        if origin.x <= middle {
            bounds.max.x = middle;
        } else {
            bounds.min.x = middle;
        }
    }
    let sign = if (team == Team::A) == forward {
        1.
    } else {
        -1.
    };
    let boundary = if sign > 0. {
        bounds.max.x
    } else {
        bounds.min.x
    };
    let x = match range {
        Some(r) if sign > 0. => boundary.min(origin.x + r),
        Some(r) => boundary.max(origin.x - r),
        None => boundary,
    };
    Some(bounds.clamp(Point { x, y: origin.y }))
}

#[cfg(test)]
#[path = "auto_target/tests/tests.rs"]
mod tests;
