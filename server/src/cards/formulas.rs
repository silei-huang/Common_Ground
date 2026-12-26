//! Integer formulas shared by card effects. No level growth is inferred elsewhere.
/// Apply rounding at each level, using an integer rational multiplier.
pub fn recursive_growth(
    base_level: u32,
    base: u64,
    level: u32,
    numerator: u64,
    denominator: u64,
) -> Option<u64> {
    if level < base_level || denominator == 0 {
        return None;
    }
    let mut damage = u128::from(base);
    let n = u128::from(numerator);
    let d = u128::from(denominator);
    let round = |x: u128| x.checked_mul(n)?.checked_add(d / 2).map(|v| v / d);
    let mut remaining = u128::from(level - base_level);
    while remaining > 0 {
        let next = round(damage)?;
        if next == damage {
            break;
        }
        if next > u128::from(u64::MAX) {
            return None;
        }
        // The rounded increment is monotone in x. Batch exactly the consecutive
        // levels over which that integer increment stays unchanged.
        if n > d {
            let delta = next - damage;
            let limit = delta
                .checked_add(1)?
                .checked_mul(d)?
                .checked_sub(1 + d / 2)?
                / (n - d);
            let steps = ((limit - damage) / delta + 1).min(remaining);
            damage = damage.checked_add(delta.checked_mul(steps)?)?;
            if damage > u128::from(u64::MAX) {
                return None;
            }
            remaining -= steps;
        } else {
            let delta = damage - next;
            let mut low = 0u128;
            let mut high = damage;
            while low < high {
                let mid = low + (high - low) / 2;
                if mid - round(mid)? >= delta {
                    high = mid;
                } else {
                    low = mid + 1;
                }
            }
            let steps = ((damage - low) / delta + 1).min(remaining);
            damage = damage.checked_sub(delta.checked_mul(steps)?)?;
            remaining -= steps;
        }
    }
    u64::try_from(damage).ok()
}
/// Shared spell-copy level formula; additions use a wider integer to avoid overflow.
pub fn copied_level(original: u32, copy: u32, copy_bonus: u32, original_bonus: u32) -> Option<u32> {
    let total = u64::from(original) + u64::from(copy) + u64::from(copy_bonus);
    u32::try_from((total + 1) / 2 + u64::from(original_bonus)).ok()
}
#[cfg(test)]
#[path = "formulas/tests/tests.rs"]
mod tests;

/// Inputs available to a future per-cast cost modifier. Original cost is definition data.
pub struct CopyCostContext<'a> {
    pub played_kind: &'a str,
    pub effect_kind: &'a str,
    pub original_base_cost: f64,
}
/// The modifier applies only after the copy surcharge, never to the earlier paid cost.
pub fn copied_cost(
    context: &CopyCostContext<'_>,
    surcharge: f64,
    adjust: impl FnOnce(&CopyCostContext<'_>, f64) -> f64,
) -> Option<f64> {
    if !context.original_base_cost.is_finite()
        || context.original_base_cost < 0.0
        || !surcharge.is_finite()
        || surcharge < 0.0
    {
        return None;
    }
    let value = adjust(context, context.original_base_cost + surcharge);
    (value.is_finite() && value >= 0.0).then_some(value)
}
#[cfg(test)]
#[path = "formulas/tests/cost_tests.rs"]
mod cost_tests;
