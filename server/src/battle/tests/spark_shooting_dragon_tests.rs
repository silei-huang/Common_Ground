use super::*;
use std::any::Any;
fn setup() -> Battle {
    let mut c = BattleConfig::default();
    c.player_attack_range = 0.;
    c.player_max_health = 100000.;
    c.mana_initial = 40.;
    c.mana_max = 40.;
    let mut b = Battle::new(c);
    for (id, x) in [(1, 80.), (2, 160.)] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x, y: 80. };
        p.target = p.unit.dynamic.position;
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    for card in &mut p.data.deck {
        card.kind = "spark_shooting_dragon".into();
        card.level = 18;
        card.cost = 5.;
    }
    b
}
fn cast(b: &mut Battle, x: f64, y: f64) {
    let id = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x, y },
        }],
        1. / 60.,
    );
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
}
fn dragons(b: &Battle) -> Vec<StateId> {
    b.active
        .iter()
        .filter_map(|(&id, s)| {
            s.effect_context()
                .is_some_and(|c| c.effect_id == "spark_shooting_dragon")
                .then_some((id, s))
        })
        .filter_map(|(id, s)| s.unit().map(|_| id))
        .collect()
}
struct Hit {
    source: StateId,
    target: StateId,
    amount: f64,
}
impl State for Hit {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::Damage {
                    amount: self.amount,
                    source: Some(self.source),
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
#[test]
fn chinese_dragon_reacts_five_times_without_recursion_and_assaults() {
    let mut b = setup();
    cast(&mut b, 75., 100.);
    assert_eq!(dragons(&b).len(), 1);
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    for _ in 0..5 {
        b.enqueue(Box::new(Hit {
            source: StateId(1),
            target: StateId(2),
            amount: 1.,
        }));
        for _ in 0..128 {
            b.advance(vec![], 1. / 60.);
        }
    }
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        dragons(&b).is_empty(),
        "assault must remove the dragon after impact"
    );
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        5. + 5. * 116. + 348.
    );
}
#[test]
fn chinese_dragon_owner_limit_and_slot_migration_preserve_entity() {
    let mut b = setup();
    cast(&mut b, 75., 100.);
    cast(&mut b, 60., 80.);
    let ids = dragons(&b);
    assert_eq!(ids.len(), 2);
    let mana = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .mana;
    cast(&mut b, 50., 80.);
    assert_eq!(dragons(&b).len(), 2);
    assert!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .mana
            >= mana,
        "third summon must be rejected before payment"
    );
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    let owner = b.active[&StateId(1)].unit().unwrap().dynamic.position;
    let second = b.active[&ids[1]].unit().unwrap().dynamic.position;
    assert!(
        (second.x - (owner.x - 20.)).abs() < 1.,
        "second slot: {second:?} owner {owner:?}"
    );
    b.active
        .get_mut(&ids[0])
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(dragons(&b), vec![ids[1]]);
    let second = b.active[&ids[1]].unit().unwrap().dynamic.position;
    assert!(
        (second.x - (owner.x - 5.)).abs() < 1. && (second.y - (owner.y + 20.)).abs() < 1.,
        "migration retains the same entity and moves to slot one: {second:?}"
    );
}
fn five_charges(b: &mut Battle) -> StateId {
    let id = dragons(b)[0];
    for i in 0..5 {
        b.enqueue(Box::new(Hit {
            source: StateId(1),
            target: StateId(2),
            amount: 1.,
        }));
        let ticks = if i == 4 { 6 } else { 128 };
        for _ in 0..ticks {
            b.advance(vec![], 1. / 60.);
        }
    }
    assert_eq!(b.active[&id].unit_visual_name(), Some("小龙 5/5"));
    id
}
#[test]
fn chinese_dragon_death_before_takeoff_cancels_assault() {
    let mut b = setup();
    cast(&mut b, 75., 100.);
    let dragon = five_charges(&mut b);
    b.active
        .get_mut(&dragon)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    let mut assault = false;
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
        assault |= b.active.values().any(|s| {
            s.moving_visual()
                .is_some_and(|(_, _, v)| v == "chinese_dragon_assault")
        });
    }
    assert!(!assault);
}
#[test]
fn chinese_dragon_assault_survives_death_after_takeoff() {
    let mut b = setup();
    cast(&mut b, 75., 100.);
    let dragon = five_charges(&mut b);
    let mut airborne = false;
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
        if b.active.values().any(|s| {
            s.moving_visual()
                .is_some_and(|(_, _, v)| v == "chinese_dragon_assault")
        }) {
            airborne = true;
            break;
        }
    }
    assert!(airborne);
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.active
        .get_mut(&dragon)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    let mut impact = false;
    for _ in 0..150 {
        b.advance(vec![], 1. / 60.);
        impact|=b.events.iter().any(|e|matches!(e.event,crate::cards::CardEvent::DamageResolved{target:StateId(2),before,after,..} if (before-after-348.).abs()<1e-8));
    }
    assert!(
        impact,
        "committed assault must settle after the source dies"
    );
    assert!(b.active[&StateId(2)].unit().unwrap().dynamic.health <= before - 348.);
}
#[test]
fn chinese_dragon_reacts_to_committed_allied_projectile_after_source_dies() {
    let mut b = setup();
    b.config
        .card_definitions
        .get_mut("cost_reducing_snail")
        .unwrap()
        .parameters
        .insert("first_delay".into(), 0.1);
    {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "cost_reducing_snail".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 16.;
    }
    cast(&mut b, 70., 100.);
    cast(&mut b, 75., 100.);
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let mut snail = None;
    let mut shot = false;
    for _ in 0..45 {
        b.advance(vec![], 1. / 60.);
        snail = b.active.iter().find_map(|(&id, s)| {
            s.effect_context()
                .is_some_and(|c| c.effect_id == "cost_reducing_snail")
                .then_some(id)
        });
        if b.active
            .values()
            .any(|s| s.moving_visual().is_some_and(|(_, _, v)| v == "snail_shot"))
        {
            shot = true;
            break;
        }
    }
    assert!(shot);
    let snail = snail.unwrap();
    b.active
        .get_mut(&snail)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    for _ in 0..150 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        114. + 116.
    );
}
#[test]
fn chinese_dragon_duo_uses_level_table_and_reacts_to_teammate_damage() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 40.;
    cfg.mana_max = 40.;
    let loadout = PlayerLoadout {
        cards: [
            "spark_shooting_dragon",
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
        ]
        .into_iter()
        .map(|kind| LoadoutCard {
            kind: kind.into(),
            level: 18,
        })
        .collect(),
        companions: vec![LoadoutCard {
            kind: "resource_painter".into(),
            level: 18,
        }],
        echo: None,
    };
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        let i = p
            .data
            .deck
            .iter()
            .position(|c| c.kind == "spark_shooting_dragon")
            .unwrap();
        p.data.deck.swap(0, i);
    }
    cast(&mut b, 60., 70.);
    let id = dragons(&b)[0];
    assert_eq!(b.active[&id].unit().unwrap().base.max_health, 758.);
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.enqueue(Box::new(Hit {
        source: StateId(3),
        target: StateId(2),
        amount: 1.,
    }));
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        117.
    );
}
