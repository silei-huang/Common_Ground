use super::*;
#[test]
fn growth_rounds_each_level() {
    let expected = [
        134, 143, 153, 164, 175, 187, 200, 214, 229, 245, 262, 280, 300, 321, 343, 367,
    ];
    for (i, v) in expected.into_iter().enumerate() {
        assert_eq!(recursive_growth(6, 134, 6 + i as u32, 107, 100), Some(v));
    }
    assert_eq!(recursive_growth(6, 134, 5, 107, 100), None);
    assert_eq!(recursive_growth(6, 134, 18, 107, 0), None);
}
#[test]
fn fixed_point_growth_finishes_for_large_valid_level() {
    assert_eq!(recursive_growth(1, 100, u32::MAX, 1, 1), Some(100));
    assert_eq!(recursive_growth(1, 0, u32::MAX, 107, 100), Some(0));
    assert_eq!(recursive_growth(1, 1, u32::MAX, 107, 100), Some(1));
}
#[test]
fn batched_growth_matches_level_by_level_and_handles_near_one() {
    for n in 0..=20u64 {
        for d in 1..=20u64 {
            for base in 0..=30u64 {
                let mut expected = base;
                for level in 1..=40 {
                    assert_eq!(recursive_growth(1, base, level, n, d), Some(expected));
                    expected = match expected.checked_mul(n).and_then(|v| v.checked_add(d / 2)) {
                        Some(v) => v / d,
                        None => break,
                    };
                }
            }
        }
    }
    assert!(recursive_growth(1, 2_147_483_648, u32::MAX, 4_294_967_296, 4_294_967_295).is_some());
}
#[test]
fn confirmed_bird_and_cat_formulas_reach_level_18_values() {
    assert_eq!(recursive_growth(1, 17, 18, 107, 100), Some(51));
    assert_eq!(recursive_growth(1, 100, 18, 107, 100), Some(317));
    assert_eq!(recursive_growth(1, 150, 18, 107, 100), Some(475));
}
#[test]
fn copy_level_applies_original_bonus_after_average() {
    assert_eq!(copied_level(18, 18, 0, 0), Some(18));
    assert_eq!(copied_level(17, 18, 0, 2), Some(20));
    assert_eq!(copied_level(18, 18, 1, 2), Some(21));
}
