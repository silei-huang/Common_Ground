//! Two-dimensional battle geometry. Distances and angles use f64 logical units.
use serde::{Deserialize, Serialize};
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
impl Add for Point {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self {
            x: self.x + b.x,
            y: self.y + b.y,
        }
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self {
            x: self.x - b.x,
            y: self.y - b.y,
        }
    }
}
impl Mul<f64> for Point {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self {
            x: self.x * k,
            y: self.y * k,
        }
    }
}
impl Point {
    pub fn dot(self, b: Self) -> f64 {
        self.x * b.x + self.y * b.y
    }
    pub fn length_squared(self) -> f64 {
        self.dot(self)
    }
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn normalized(self) -> Option<Self> {
        let len = self.length();
        if len > 0.0 && len.is_finite() {
            Some(self * (1.0 / len))
        } else {
            None
        }
    }
    pub fn distance_squared(self, b: Self) -> f64 {
        (self - b).length_squared()
    }
    pub fn distance(self, b: Self) -> f64 {
        (self - b).length()
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}
impl Rect {
    pub fn clamp(self, p: Point) -> Point {
        Point {
            x: p.x.clamp(self.min.x, self.max.x),
            y: p.y.clamp(self.min.y, self.max.y),
        }
    }
}
/// Radially limit a point, then constrain it to the battlefield. The origin is
/// inside the rectangle, so rectangular clipping cannot increase its distance.
pub fn constrain_cast(origin: Point, target: Point, radius: f64, bounds: Rect) -> Point {
    let delta = target - origin;
    let distance = delta.length();
    let result = if distance <= radius {
        target
    } else {
        let scale = delta.x.abs().max(delta.y.abs());
        if scale == 0.0 {
            origin
        } else {
            let x = delta.x / scale;
            let y = delta.y / scale;
            let norm = x.hypot(y);
            origin
                + Point {
                    x: x / norm,
                    y: y / norm,
                } * radius
        }
    };
    bounds.clamp(result)
}

/// Clip a displacement at the first boundary without changing its direction.
pub fn clip_displacement(origin: Point, target: Point, bounds: Rect) -> Point {
    let delta = target - origin;
    let mut limit: f64 = 1.;
    for (start, movement, min, max) in [
        (origin.x, delta.x, bounds.min.x, bounds.max.x),
        (origin.y, delta.y, bounds.min.y, bounds.max.y),
    ] {
        if movement > 0. {
            limit = limit.min((max - start) / movement);
        } else if movement < 0. {
            limit = limit.min((min - start) / movement);
        }
    }
    bounds.clamp(origin + delta * limit.clamp(0., 1.))
}
pub fn circles_intersect(a: Point, ra: f64, b: Point, rb: f64) -> bool {
    a.distance(b) <= ra + rb
}
pub fn rect_circle_intersect(rect: Rect, c: Point, r: f64) -> bool {
    rect.clamp(c).distance(c) <= r
}
/// `half` is half-width/height, `angle` is radians counterclockwise from +x.
pub fn oriented_rect_circle_intersect(
    center: Point,
    half: Point,
    angle: f64,
    c: Point,
    r: f64,
) -> bool {
    let delta = c - center;
    let (sin, cos) = angle.sin_cos();
    let local = Point {
        x: delta.x * cos + delta.y * sin,
        y: -delta.x * sin + delta.y * cos,
    };
    rect_circle_intersect(
        Rect {
            min: Point {
                x: -half.x,
                y: -half.y,
            },
            max: half,
        },
        local,
        r,
    )
}
pub fn segment_circle_intersect(a: Point, b: Point, c: Point, r: f64) -> bool {
    let d = b - a;
    let denominator = d.length_squared();
    let t = if denominator == 0.0 {
        0.0
    } else {
        ((c - a).dot(d) / denominator).clamp(0.0, 1.0)
    };
    (a + d * t).distance(c) <= r
}
/// Width describes the full path width; endpoints are rounded (a capsule).
pub fn swept_path_circle_intersect(a: Point, b: Point, width: f64, c: Point, r: f64) -> bool {
    segment_circle_intersect(a, b, c, r + width / 2.0)
}

/// Entry of a circle into a forward strip. Direction may have arbitrary nonzero length.
pub fn forward_strip_entry(
    origin: Point,
    direction: Point,
    half_width: f64,
    center: Point,
    radius: f64,
) -> Option<f64> {
    if ![
        origin.x,
        origin.y,
        direction.x,
        direction.y,
        half_width,
        center.x,
        center.y,
        radius,
    ]
    .iter()
    .all(|v| v.is_finite())
        || half_width < 0.0
        || radius < 0.0
    {
        return None;
    }
    let d = direction.normalized()?;
    let offset = center - origin;
    let t = offset.dot(d);
    let h = (d.x * offset.y - d.y * offset.x).abs();
    let q = (h - half_width).max(0.0);
    if q > radius {
        return None;
    }
    let extent = (radius * radius - q * q).max(0.0).sqrt();
    if t + extent < 0.0 {
        return None;
    }
    Some((t - extent).max(0.0))
}

/// Earliest normalized contact time for two circles moving linearly on [0, 1].
pub fn moving_circles_first_contact(
    a: Point,
    da: Point,
    b: Point,
    db: Point,
    radius: f64,
) -> Option<f64> {
    if !radius.is_finite()
        || radius < 0.0
        || ![a.x, a.y, da.x, da.y, b.x, b.y, db.x, db.y]
            .iter()
            .all(|v| v.is_finite())
    {
        return None;
    }
    let offset = a - b;
    let velocity = da - db;
    let c = offset.length_squared() - radius * radius;
    if c <= 0.0 {
        return Some(0.0);
    }
    let aa = velocity.length_squared();
    if aa == 0.0 {
        return None;
    }
    let bb = 2.0 * offset.dot(velocity);
    let discriminant = bb * bb - 4.0 * aa * c;
    if discriminant < 0.0 {
        return None;
    }
    let t = (-bb - discriminant.sqrt()) / (2.0 * aa);
    if (0.0..=1.0).contains(&t) {
        Some(t)
    } else {
        None
    }
}

/// First contact with a stationary circle while the moving radius grows
/// linearly over this segment. Returned time is normalized to [0, 1].
pub fn growing_circle_first_contact(
    start: Point,
    delta: Point,
    center: Point,
    radius: f64,
    growth: f64,
) -> Option<f64> {
    if ![
        start.x, start.y, delta.x, delta.y, center.x, center.y, radius, growth,
    ]
    .iter()
    .all(|v| v.is_finite())
        || radius < 0.
        || growth < 0.
    {
        return None;
    }
    let offset = start - center;
    let c = offset.length_squared() - radius * radius;
    if c <= 0. {
        return Some(0.);
    }
    let a = delta.length_squared() - growth * growth;
    let b = 2. * (offset.dot(delta) - radius * growth);
    if a.abs() <= 1e-12 {
        let t = if b < 0. {
            -c / b
        } else {
            return None;
        };
        return (0. ..=1.).contains(&t).then_some(t);
    }
    let disc = b * b - 4. * a * c;
    if disc < 0. {
        return None;
    }
    let root = disc.sqrt();
    let mut roots = [(-b - root) / (2. * a), (-b + root) / (2. * a)];
    roots.sort_by(f64::total_cmp);
    roots.into_iter().find(|t| (0. ..=1.).contains(t))
}

#[cfg(test)]
#[path = "geometry/tests/tests.rs"]
mod tests;
