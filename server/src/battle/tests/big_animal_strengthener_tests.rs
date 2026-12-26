use super::*;
struct Hit(StateId, f64);
impl State for Hit {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.0,
                operation: Modification::Damage {
                    amount: self.1,
                    source: Some(StateId(2)),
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
fn battle() -> (Battle, StateId) {
    let mut cfg = BattleConfig::default();
    cfg.battle_seed = Some(42);
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    cfg.card_definitions
        .get_mut("troll")
        .unwrap()
        .levels
        .get_mut(&13)
        .unwrap()
        .insert("max_hp".into(), 794.);
    let loadout = PlayerLoadout {
        cards: [
            "troll",
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "speed_increasing_spell",
        ]
        .iter()
        .map(|k| LoadoutCard {
            kind: (*k).into(),
            level: 13,
        })
        .collect(),
        companions: vec![],
        echo: Some("big_animal_strengthener".into()),
    };
    let mut b = Battle::with_loadouts(cfg, [loadout.clone(), loadout]).unwrap();
    let player = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let chosen = player.data.big_animal_strengthener_card.unwrap();
    let index = player
        .data
        .deck
        .iter()
        .position(|c| c.id == chosen)
        .unwrap();
    assert_eq!(player.data.deck[index].kind, "troll");
    player.data.deck.swap(0, index);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: chosen,
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..8 {
        b.advance(vec![], 1. / 60.);
    }
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some() && s.effect_context().is_some_and(|c| c.kind == "troll"))
        .unwrap()
        .0;
    assert_eq!(b.active[&id].unit().unwrap().base.max_health, 794.);
    assert_eq!(
        b.active[&id]
            .unit()
            .unwrap()
            .effective()
            .attack_speed_multiplier,
        1.5
    );
    (b, id)
}
fn damage(b: &mut Battle, id: StateId, amount: f64) {
    b.enqueue(Box::new(Hit(id, amount)));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
}
fn wait_health(b: &mut Battle, id: StateId, target: f64) {
    for _ in 0..40 {
        if b.active[&id].unit().unwrap().dynamic.health == target {
            return;
        }
        b.advance(vec![], 1. / 60.);
    }
    panic!(
        "expected {target}, got {}",
        b.active[&id].unit().unwrap().dynamic.health
    );
}
#[test]
fn big_animal_strengthener_real_summon_three_independent_heal_cycles() {
    let (mut b, id) = battle();
    for expected in [
        [384., 440., 496., 552., 608.],
        [198., 254., 310., 366., 422.],
        [12., 68., 124., 180., 236.],
    ] {
        damage(&mut b, id, 410.);
        assert_eq!(b.active[&id].unit().unwrap().dynamic.health, expected[0]);
        for hp in &expected[1..] {
            wait_health(&mut b, id, *hp);
            b.advance(vec![], 1. / 60.);
        }
    }
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 600.;
    damage(&mut b, id, 400.);
    for _ in 0..150 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&id].unit().unwrap().dynamic.health, 200.);
}
#[test]
fn big_animal_strengthener_original_multi_summon_grants_each_unit_separately() {
    let mut cfg = BattleConfig::default();
    cfg.battle_seed = Some(50);
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.card_definitions
        .get_mut("six_spiders")
        .unwrap()
        .base_cost = 8.;
    let loadout = PlayerLoadout {
        cards: [
            "six_spiders",
            "troll",
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "flying_broomstick",
            "speed_increasing_spell",
        ]
        .iter()
        .map(|k| LoadoutCard {
            kind: (*k).into(),
            level: 13,
        })
        .collect(),
        companions: vec![],
        echo: Some("big_animal_strengthener".into()),
    };
    let mut b = Battle::with_loadouts(cfg, [loadout.clone(), loadout]).unwrap();
    let player = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let chosen = player.data.big_animal_strengthener_card.unwrap();
    let index = player
        .data
        .deck
        .iter()
        .position(|c| c.id == chosen)
        .unwrap();
    assert_eq!(player.data.deck[index].kind, "six_spiders");
    player.data.deck.swap(0, index);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: chosen,
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    let spiders: Vec<_> = b
        .active
        .iter()
        .filter_map(|(id, s)| {
            s.unit()
                .filter(|_| {
                    s.effect_context()
                        .is_some_and(|c| c.kind == "six_spiders" && c.owner == 1)
                })
                .map(|u| (*id, u.effective().attack_speed_multiplier))
        })
        .collect();
    assert_eq!(spiders.len(), 6);
    assert!(spiders.iter().all(|(_, speed)| *speed == 1.5));
    assert_eq!(
        b.active
            .values()
            .filter(|s| s
                .as_any()
                .is::<crate::cards::big_animal_strengthener::BigAnimalStrengthenerBuff>())
            .count(),
        6
    );
}
#[test]
fn big_animal_strengthener_shield_absorption_and_healing_reduction_use_normal_settlement() {
    let (mut b, id) = battle();
    let unit = b.active.get_mut(&id).unwrap().unit_mut().unwrap();
    unit.modifiers.grant_shield(StateId(998), 500.);
    unit.modifiers
        .register(StateId(999), 0, Modifier::HealingTaken(0.5), false);
    damage(&mut b, id, 410.);
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&id].unit().unwrap().dynamic.health, 794.);
    damage(&mut b, id, 500.);
    assert_eq!(b.active[&id].unit().unwrap().dynamic.health, 384.);
    for hp in [412., 440., 468., 496.] {
        wait_health(&mut b, id, hp);
        b.advance(vec![], 1. / 60.);
    }
}
#[test]
fn big_animal_strengthener_two_players_have_independent_selections_and_heal_state() {
    let (mut b, first) = battle();
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let card = p.data.big_animal_strengthener_card.unwrap();
    let slot = p.data.deck.iter().position(|c| c.id == card).unwrap();
    p.data.deck.swap(0, slot);
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: card,
            target: Point { x: 110., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..8 {
        b.advance(vec![], 1. / 60.);
    }
    let second = *b
        .active
        .iter()
        .find(|(id, s)| {
            **id != first
                && s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|c| c.kind == "troll" && c.owner == 2)
        })
        .unwrap()
        .0;
    assert_eq!(
        b.active[&second]
            .unit()
            .unwrap()
            .effective()
            .attack_speed_multiplier,
        1.5
    );
    damage(&mut b, first, 410.);
    damage(&mut b, second, 100.);
    wait_health(&mut b, first, 440.);
    assert_eq!(b.active[&second].unit().unwrap().dynamic.health, 694.);
}
#[test]
fn big_animal_strengthener_does_not_grant_same_kind_different_instance_and_stops_at_death() {
    let (mut b, first) = battle();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.mana = 10.;
    p.data.deck[0].kind = "troll".into();
    p.data.deck[0].level = 13;
    p.data.deck[0].cost = 5.;
    let other = p.data.deck[0].id;
    assert_ne!(p.data.big_animal_strengthener_card, Some(other));
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: other,
            target: Point { x: 55., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..8 {
        b.advance(vec![], 1. / 60.);
    }
    let second = *b
        .active
        .iter()
        .find(|(id, s)| {
            **id != first
                && s.unit().is_some()
                && s.effect_context().is_some_and(|c| c.kind == "troll")
        })
        .unwrap()
        .0;
    assert_eq!(
        b.active[&second]
            .unit()
            .unwrap()
            .effective()
            .attack_speed_multiplier,
        1.
    );
    damage(&mut b, first, 410.);
    damage(&mut b, first, 500.);
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active.contains_key(&first));
    assert!(!b.active.values().any(|s| s
        .as_any()
        .downcast_ref::<crate::cards::big_animal_strengthener::BigAnimalStrengthenerBuff>()
        .is_some_and(|h| h.targets(first))));
    assert_eq!(b.active[&second].unit().unwrap().dynamic.health, 794.);
}
#[test]
fn big_animal_strengthener_heal_refresh_replaces_pending_ticks() {
    let (mut b, id) = battle();
    damage(&mut b, id, 400.);
    wait_health(&mut b, id, 450.);
    damage(&mut b, id, 400.);
    assert_eq!(b.active[&id].unit().unwrap().dynamic.health, 50.);
    for hp in [106., 162., 218., 274.] {
        wait_health(&mut b, id, hp);
        b.advance(vec![], 1. / 60.);
    }
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&id].unit().unwrap().dynamic.health, 274.);
}
