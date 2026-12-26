//! Candidate body-collision and placement mathematics.
use crate::{
    battle::Height,
    geometry::{moving_circles_first_contact, Point},
};
use serde::Deserialize;

/// Independent capabilities: stationary ordinary units can still be pushed.
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub radius: f64,
    pub placement_radius: Option<f64>,
    pub separates: bool,
    pub accepts_displacement: bool,
    /// Classification, separate from movement and effect permissions.
    pub special_stationary: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// Unique, stable identity for this battle (never reused).
    pub id: u64,
    pub position: Point,
    pub desired: Point,
    pub radius: f64,
    pub layer: Height,
    pub separates: bool,
    pub accepts_displacement: bool,
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Parameters {
    pub separation_speed: f64,
    pub moving_share: f64,
    pub unit_radius: f64,
    pub wizard_radius: f64,
    pub spell_copier_radius: f64,
    pub resource_painter_radius: f64,
    pub wizard_placement_radius: f64,
}
impl Default for Parameters {
    fn default() -> Self {
        Self {
            separation_speed: 1.0,
            moving_share: 0.5,
            unit_radius: 5.0,
            wizard_radius: 5.0,
            spell_copier_radius: 5.0,
            resource_painter_radius: 5.0,
            wizard_placement_radius: 5.0,
        }
    }
}
/// All velocities are computed from the same input snapshot; caller commits together.
pub fn velocities(bodies: &[Body], dt: f64, params: Parameters) -> Vec<Point> {
    let zero = Point { x: 0., y: 0. };
    let mut separation = vec![zero; bodies.len()];
    let mut dynamic = vec![zero; bodies.len()];
    let mut neighbors = vec![0usize; bodies.len()];
    let mut order: Vec<_> = (0..bodies.len()).collect();
    order.sort_by_key(|&index| bodies[index].id);
    for (index, &i) in order.iter().enumerate() {
        for &j in &order[index + 1..] {
            let (a, b) = (bodies[i], bodies[j]);
            if a.layer != b.layer {
                continue;
            }
            let delta = a.position - b.position;
            let distance = delta.length();
            let normal = delta.normalized().unwrap_or_else(|| {
                let angle = ((a.id.wrapping_mul(0x9e3779b97f4a7c15)
                    ^ b.id.wrapping_mul(0xbf58476d1ce4e5b9))
                    % 65536) as f64
                    * std::f64::consts::TAU
                    / 65536.;
                Point {
                    x: angle.cos(),
                    y: angle.sin(),
                }
            });
            let sum = a.radius + b.radius;
            if distance < sum && a.separates && b.separates {
                let speed = params
                    .separation_speed
                    .min((sum - distance) / (2. * dt.max(f64::EPSILON)));
                separation[i] = separation[i] + normal * speed;
                separation[j] = separation[j] - normal * speed;
            }
            let rel = a.desired - b.desired;
            let Some(contact) = moving_circles_first_contact(
                a.position,
                a.desired * dt,
                b.position,
                b.desired * dt,
                sum,
            ) else {
                continue;
            };
            let _contact = contact; // Detection is swept; the correction uses the shared start normal.
            let moving_a = a.desired.length_squared() > 0.;
            let moving_b = b.desired.length_squared() > 0.;
            let (wa, wb) = match (
                a.accepts_displacement,
                b.accepts_displacement,
                moving_a,
                moving_b,
            ) {
                (false, false, _, _) => (0., 0.),
                (false, true, _, _) => (0., 1.),
                (true, false, _, _) => (1., 0.),
                (true, true, true, false) => (params.moving_share, 1. - params.moving_share),
                (true, true, false, true) => (1. - params.moving_share, params.moving_share),
                _ => (0.5, 0.5),
            };
            let correction = normal * (-rel.dot(normal).min(0.));
            dynamic[i] = dynamic[i] + correction * wa;
            dynamic[j] = dynamic[j] - correction * wb;
            neighbors[i] += 1;
            neighbors[j] += 1;
        }
    }
    bodies
        .iter()
        .enumerate()
        .map(|(i, body)| {
            if !body.accepts_displacement {
                // Natural separation eligibility is independent of accepting dynamic pushes.
                return body.desired + separation[i];
            }
            body.desired
                + separation[i]
                + if neighbors[i] == 0 {
                    zero
                } else {
                    dynamic[i] * (1. / neighbors[i] as f64)
                }
        })
        .collect()
}
/// Placement uses the existing unit's optional occupancy radius, independent of layer.
pub fn placement_allowed(
    candidate: Point,
    candidate_radius: f64,
    occupied: &[(Point, f64)],
) -> bool {
    candidate.x.is_finite()
        && candidate.y.is_finite()
        && candidate_radius.is_finite()
        && candidate_radius >= 0.
        && occupied.iter().all(|(position, radius)| {
            radius.is_finite()
                && *radius >= 0.
                && candidate.distance(*position) >= radius + candidate_radius
        })
}

/// Returns a one-shot landing displacement for an eligible body on the same layer.
/// The caller is responsible for selecting eligible bodies and clipping battlefield bounds.
pub fn landing_position(
    origin: Point,
    placement_radius: f64,
    spawn_layer: Height,
    body: Body,
) -> Point {
    if body.layer != spawn_layer
        || !body.accepts_displacement
        || ![
            origin.x,
            origin.y,
            body.position.x,
            body.position.y,
            body.radius,
            placement_radius,
        ]
        .iter()
        .all(|v| v.is_finite())
        || body.radius < 0.
        || placement_radius < 0.
    {
        return body.position;
    }
    let delta = body.position - origin;
    let target = placement_radius + body.radius;
    if delta.length() >= target {
        return body.position;
    }
    origin + delta.normalized().unwrap_or(Point { x: 1., y: 0. }) * target
}

#[cfg(test)]
#[path = "collision/tests/tests.rs"]
mod tests;
