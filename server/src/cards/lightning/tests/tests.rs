use super::*;
#[test]
fn seed_is_repeatable_unbiased_and_may_repeat_target() {
    let (mut a, mut b) = (17, 17);
    let mut counts = [0; 3];
    let mut previous = None;
    let mut repeat = false;
    for _ in 0..12000 {
        let i = sample(&mut a, 3);
        assert_eq!(i, sample(&mut b, 3));
        counts[i] += 1;
        if previous == Some(i) {
            repeat = true
        }
        previous = Some(i);
    }
    assert!(repeat);
    assert!(counts.iter().all(|&n| (3700..4300).contains(&n)));
}
#[test]
fn authoritative_level_table_is_exact() {
    let cfg = crate::battle::BattleConfig::default();
    let d = &cfg.card_definitions["random_lightning"];
    let rows = [
        [27, 30, 32, 35, 38, 40],
        [29, 32, 35, 38, 41, 44],
        [31, 34, 37, 40, 43, 46],
        [33, 36, 40, 43, 46, 50],
        [35, 38, 42, 46, 49, 52],
        [38, 42, 46, 49, 53, 57],
        [41, 45, 49, 53, 57, 62],
        [44, 48, 53, 57, 62, 66],
        [47, 52, 56, 61, 66, 70],
        [50, 55, 60, 65, 70, 75],
        [54, 59, 65, 70, 76, 81],
        [58, 64, 70, 75, 81, 87],
        [62, 68, 74, 81, 87, 93],
    ];
    for (index, row) in rows.iter().enumerate() {
        let values = &d.levels[&(9 + index as u32)];
        for (tier, &value) in row.iter().enumerate() {
            assert_eq!(values[&format!("damage{tier}")], value as f64);
        }
    }
}
