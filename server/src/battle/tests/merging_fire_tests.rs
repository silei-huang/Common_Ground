use super::*;
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100000.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 20.), (2, 90.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    for (i, l) in [18, 19, 18, 18].into_iter().enumerate() {
        p.data.deck[i].kind = "merging_fire".into();
        p.data.deck[i].level = l;
        p.data.deck[i].cost = 4.;
    }
    b
}
fn cast(b: &mut Battle, id: u64, x: f64) {
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x, y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
}
fn cost(b: &Battle, id: u64) -> f64 {
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    let card = p.data.deck.iter().find(|c| c.id == id).unwrap();
    p.data.resolve_card(card, &b.config).unwrap().cost
}
fn hand(b: &Battle) -> Vec<u64> {
    b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck
        .iter()
        .take(4)
        .map(|c| c.id)
        .collect()
}
#[test]
fn ancient_fire_burns_fuses_once_at_midpoint_and_keeps_presence_discount() {
    let mut b = setup();
    let ids = hand(&b);
    assert_eq!(cost(&b, ids[1]), 4.);
    cast(&mut b, ids[0], 70.);
    assert_eq!(cost(&b, ids[1]), 3.);
    cast(&mut b, ids[1], 110.);
    assert_eq!(cost(&b, ids[2]), 3.);
    let mut min_cost: f64 = 3.;
    let mut blast_seen = false;
    for _ in 0..130 {
        b.advance(vec![], 1. / 60.);
        min_cost = min_cost.min(cost(&b, ids[2]));
        blast_seen |= b.events.iter().any(|e| matches!(e.event, crate::cards::CardEvent::DamageResolved { target: StateId(2), before, after, .. } if (before - after - 180.).abs() < 1e-8));
    }
    assert_eq!(
        min_cost, 3.,
        "fusion must not interrupt the presence discount"
    );
    let areas = b.snapshot().area_visuals;
    let fires: Vec<_> = areas
        .iter()
        .filter(|a| a.visual.starts_with("ancient_fire_"))
        .collect();
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0].visual, "ancient_fire_2");
    assert!((fires[0].center.x - 90.).abs() < 1e-8);
    let impacts: Vec<_> = b
        .visual_effects
        .iter()
        .filter(|(_, v)| v.kind == "ancient_fire_impact")
        .collect();
    assert_eq!(impacts.len(), 1);
    assert_eq!(impacts[0].1.width, 40.);
    assert!(blast_seen, "round-half-up level 19 must use 180 blast");
}
#[test]
fn ancient_fire_three_bodies_resolve_two_binary_fusions() {
    let mut b = setup();
    let ids = hand(&b);
    cast(&mut b, ids[0], 55.);
    cast(&mut b, ids[1], 85.);
    cast(&mut b, ids[2], 125.);
    for _ in 0..220 {
        b.advance(vec![], 1. / 60.);
    }
    let areas = b.snapshot().area_visuals;
    let fires: Vec<_> = areas
        .iter()
        .filter(|a| a.visual.starts_with("ancient_fire_"))
        .collect();
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0].visual, "ancient_fire_3");
    assert_eq!(
        b.visual_effects
            .iter()
            .filter(|(_, v)| v.kind == "ancient_fire_impact")
            .count(),
        2
    );
}
#[test]
fn ancient_fire_two_high_stages_do_not_fuse() {
    let mut b = setup();
    let ids = hand(&b);
    for (id, x) in ids.into_iter().zip([45., 65., 130., 150.]) {
        cast(&mut b, id, x);
    }
    for _ in 0..200 {
        b.advance(vec![], 1. / 60.);
    }
    let areas = b.snapshot().area_visuals;
    let fires: Vec<_> = areas
        .iter()
        .filter(|a| a.visual.starts_with("ancient_fire_"))
        .collect();
    assert_eq!(fires.len(), 2);
    assert!(fires.iter().all(|a| a.visual == "ancient_fire_2"));
    assert_eq!(
        b.visual_effects
            .iter()
            .filter(|(_, v)| v.kind == "ancient_fire_impact")
            .count(),
        2
    );
}
#[test]
fn ancient_fire_fourth_stage_still_fuses_with_stage_one() {
    let mut b = setup();
    {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        for c in &mut p.data.deck {
            c.kind = "merging_fire".into();
            c.level = 18;
            c.cost = 4.;
        }
    }
    for _ in 0..5 {
        let id = hand(&b)[0];
        cast(&mut b, id, 70.);
        for _ in 0..105 {
            b.advance(vec![], 1. / 60.);
        }
    }
    let areas = b.snapshot().area_visuals;
    let fires: Vec<_> = areas
        .iter()
        .filter(|a| a.visual.starts_with("ancient_fire_"))
        .collect();
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0].visual, "ancient_fire_4");
    assert_eq!(
        b.visual_effects
            .iter()
            .filter(|(_, v)| v.kind == "ancient_fire_impact")
            .count(),
        4
    );
}
#[test]
fn ancient_fire_presence_discount_stacks_with_red_echo_without_stacking_per_fire() {
    let mut b = setup();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .red_synergy = true;
    let ids = hand(&b);
    let baseline = cost(&b, ids[0]);
    assert!(baseline < 4.);
    cast(&mut b, ids[0], 50.);
    assert_eq!(cost(&b, ids[1]), (baseline - 1.).max(1.));
    cast(&mut b, ids[1], 100.);
    assert_eq!(cost(&b, ids[2]), (baseline - 1.).max(1.));
}
