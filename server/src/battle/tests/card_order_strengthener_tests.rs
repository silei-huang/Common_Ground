use super::*;
#[test]
fn card_order_strengthener_loadout_creates_owner_listener_and_private_sequence() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    let cards = [
        "strengthen_liquid",
        "disarming",
        "random_lightning",
        "exploding_sand",
        "randomized_book",
        "circling_birds",
        "freezing_zone",
        "crystal_ball",
    ];
    let loadout = |echo: Option<&str>| PlayerLoadout {
        cards: cards
            .iter()
            .map(|kind| LoadoutCard {
                kind: (*kind).into(),
                level: 18,
            })
            .collect(),
        companions: ["resource_painter", "spell_copier", "teleporting_companion"]
            .iter()
            .map(|kind| LoadoutCard {
                kind: (*kind).into(),
                level: 18,
            })
            .collect(),
        echo: echo.map(str::to_owned),
    };
    let mut b = Battle::with_loadouts(
        cfg,
        [loadout(Some("card_order_strengthener")), loadout(None)],
    )
    .unwrap();
    assert_eq!(
        b.snapshot()
            .for_player(1)
            .private
            .unwrap()
            .card_order_strengthener_sequence,
        Some(vec![])
    );
    assert_eq!(
        b.snapshot()
            .for_player(2)
            .private
            .unwrap()
            .card_order_strengthener_sequence,
        None
    );
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let index = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "strengthen_liquid")
        .unwrap();
    p.data.deck.swap(0, index);
    let card_id = p.data.deck[0].id;
    let target = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target,
        }],
        1. / 60.,
    );
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.snapshot()
            .for_player(1)
            .private
            .unwrap()
            .card_order_strengthener_sequence,
        Some(vec![2])
    );
    let opponent = serde_json::to_value(b.snapshot().for_player(2)).unwrap();
    assert!(opponent["private"].get("card_order_strengthener_sequence").is_none());
}
struct TriggerDamage {
    target: StateId,
    source: StateId,
    amount: f64,
}
impl State for TriggerDamage {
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
struct Dummy(Unit);
impl State for Dummy {
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn unit(&self) -> Option<&Unit> {
        Some(&self.0)
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        Some(&mut self.0)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome::default()
    }
    fn apply_update(&mut self, _: Box<dyn Any + Send>) {}
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
fn enemy(b: &mut Battle, position: Point) -> StateId {
    b.insert_initial(Box::new(Dummy(Unit {
        base: BaseAttributes {
            max_health: 1000.,
            move_speed: 0.,
            attack_speed: 1.,
            attack_damage: 0.,
            attack_range: 0.,
        },
        dynamic: UnitDynamic {
            position,
            facing: 0.,
            health: 1000.,
        },
        modifiers: Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    })))
}
#[test]
fn actual_paid_casts_drive_ascending_melody_without_recursive_counting() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = [
        "strengthen_liquid",
        "disarming",
        "random_lightning",
        "exploding_sand",
        "randomized_book",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let mut b = Battle::new(cfg);
    let listener = b.insert_initial(Box::new(
        crate::cards::card_order_strengthener::CardOrderStrengthener::new(1, StateId(1), 42),
    ));
    let mut notes = BTreeSet::new();
    let mut false_spell_effect = false;
    for kind in ["strengthen_liquid", "disarming", "random_lightning"] {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.mana = 10.;
        let index = p
            .data
            .deck
            .iter()
            .position(|card| card.kind == kind)
            .unwrap();
        p.data.deck.swap(0, index);
        let id = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 150., y: 80. },
            }],
            1. / 60.,
        );
        assert!(b.events.iter().any(|event|matches!(&event.event,crate::cards::CardEvent::PlayerCardAccepted(c,_) if c.kind==kind)),"{kind} must be accepted");
        for _ in 0..90 {
            b.advance(vec![], 1. / 60.);
            false_spell_effect |= b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.kind=="random_lightning" && c.invocation==crate::cards::Invocation::Effect));
            for (&id, state) in &b.active {
                if state
                    .moving_visual()
                    .is_some_and(|(_, _, kind)| kind == "card_order_strengthener_note")
                {
                    notes.insert(id);
                }
            }
        }
    }
    for _ in 0..300 {
        b.advance(vec![], 1. / 60.);
        false_spell_effect |= b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.kind=="random_lightning" && c.invocation==crate::cards::Invocation::Effect));
        for (&id, state) in &b.active {
            if state
                .moving_visual()
                .is_some_and(|(_, _, kind)| kind == "card_order_strengthener_note")
            {
                notes.insert(id);
            }
        }
    }
    let state = b.active[&listener]
        .as_any()
        .downcast_ref::<crate::cards::card_order_strengthener::CardOrderStrengthener>()
        .unwrap();
    assert_eq!(state.sequence(), &[6]);
    assert_eq!(state.unsupported(), 0);
    assert_eq!(notes.len(), 6);
    assert!(
        !false_spell_effect,
        "individual notes are not repeated executions of the triggering spell"
    );
}
#[test]
fn actual_paid_casts_trigger_fixed_mana_melody() {
    let mut cfg = BattleConfig::default();
    cfg.card_order_strengthener.mana_amount = 3.;
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = [
        "freezing_zone",
        "random_lightning",
        "strengthen_liquid",
        "exploding_sand",
        "randomized_book",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for kind in ["freezing_zone", "random_lightning", "strengthen_liquid"] {
        cfg.test_card_levels.insert(kind.into(), 18);
    }
    let mut b = Battle::new(cfg);
    let listener = b.insert_initial(Box::new(
        crate::cards::card_order_strengthener::CardOrderStrengthener::new(1, StateId(1), 42),
    ));
    for kind in ["freezing_zone", "random_lightning", "strengthen_liquid"] {
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.mana = 10.;
        let index = p
            .data
            .deck
            .iter()
            .position(|card| card.kind == kind)
            .unwrap();
        p.data.deck.swap(0, index);
        let id = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 150., y: 80. },
            }],
            1. / 60.,
        );
        assert!(b.events.iter().any(|event|matches!(&event.event,crate::cards::CardEvent::PlayerCardAccepted(c,_) if c.kind==kind)), "{kind} was rejected: {:?}", b.active[&StateId(1)].as_any().downcast_ref::<PlayerState>().unwrap().data.cast_rejection_counts);
        if kind != "strengthen_liquid" {
            for _ in 0..90 {
                b.advance(vec![], 1. / 60.);
            }
        }
    }
    for _ in 0..62 {
        b.advance(vec![], 1. / 60.);
    }
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(p.data.mana, 10., "first pulse restores the two paid mana");
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .mana = 4.;
    for _ in 0..61 {
        b.advance(vec![], 1. / 60.);
    }
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(
        (p.data.mana - 7.).abs() < 1e-6,
        "second pulse uses the independently configured amount"
    );
    assert_eq!(
        b.active[&listener]
            .as_any()
            .downcast_ref::<crate::cards::card_order_strengthener::CardOrderStrengthener>()
            .unwrap()
            .sequence(),
        &[2]
    );
}
#[test]
fn actual_descending_sequence_copies_sand_without_cost_or_extra_play() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = [
        "random_lightning",
        "freezing_zone",
        "exploding_sand",
        "randomized_book",
        "strengthen_liquid",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for kind in ["random_lightning", "freezing_zone", "exploding_sand"] {
        cfg.test_card_levels.insert(kind.into(), 18);
    }
    let expected = (cfg.card_definitions["exploding_sand"].levels[&18]["damage"] * 0.76).round();
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let listener = b.insert_initial(Box::new(
        crate::cards::card_order_strengthener::CardOrderStrengthener::new(1, source, 42),
    ));
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
    for kind in ["random_lightning", "freezing_zone", "exploding_sand"] {
        let p = b
            .active
            .get_mut(&source)
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.mana = 10.;
        let index = p
            .data
            .deck
            .iter()
            .position(|card| card.kind == kind)
            .unwrap();
        p.data.deck.swap(0, index);
        let card_id = p.data.deck[0].id;
        let target = if kind == "exploding_sand" {
            Point { x: 10., y: 80. }
        } else {
            Point { x: 80., y: 80. }
        };
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id,
                target,
            }],
            1. / 60.,
        );
        assert!(b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::PlayerCardAccepted(c,_) if c.kind==kind)),"{kind} was not accepted");
        if kind != "exploding_sand" {
            for _ in 0..90 {
                b.advance(vec![], 1. / 60.);
            }
        }
    }
    let mut shadows = BTreeSet::new();
    let mut hits = BTreeSet::new();
    let mut extra_plays = 0;
    let last_real_cast_tick = b.tick;
    for _ in 0..150 {
        b.advance(vec![], 1. / 60.);
        for (&id, s) in &b.active {
            if s.effect_context().is_some_and(|c| {
                c.kind == "exploding_sand" && c.invocation == crate::cards::Invocation::Effect
            }) {
                shadows.insert(id);
            }
        }
        for e in &b.events {
            if e.tick > last_real_cast_tick
                && matches!(&e.event,crate::cards::CardEvent::PlayerCardAccepted(c,_) if c.owner==1)
            {
                extra_plays += 1;
            }
            if let crate::cards::CardEvent::DamageResolved {
                emitter,
                source: Some(id),
                target: StateId(2),
                before,
                after,
                ..
            } = &e.event
            {
                if *id == source && (before - after - expected).abs() < 1e-9 {
                    hits.insert(*emitter);
                }
            }
        }
    }
    assert!(!shadows.is_empty(), "shadow sand must execute");
    assert_eq!(hits.len(), 1);
    assert_eq!(extra_plays, 0);
    assert_eq!(
        b.active[&listener]
            .as_any()
            .downcast_ref::<crate::cards::card_order_strengthener::CardOrderStrengthener>()
            .unwrap()
            .sequence(),
        &[2]
    );
    let mana = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .mana;
    assert!((mana - 8.).abs() < 1e-6, "shadow must not spend extra mana");
}
fn context(source: StateId, origin: Point) -> crate::cards::CastContext {
    crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "disarming".into(),
        played_kind: "disarming".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "disarming".into(),
        values: BTreeMap::new(),
        level: 18,
        source,
        owner: 1,
        team: Team::A,
        target: origin,
        origin: Some(origin),
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime()
}
#[test]
fn mana_zone_uses_fixed_position_discrete_pulses_and_clamps_resources() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 0.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 0.;
    let mut battle = Battle::new(cfg);
    let player = StateId(1);
    let position = battle.active[&player].unit().unwrap().dynamic.position;
    battle.enqueue(Box::new(
        crate::cards::card_order_strengthener::ManaZone::new(player, position, 25., 1., 2.),
    ));
    for _ in 0..61 {
        battle.advance(vec![], 1. / 60.);
    }
    let mana = |b: &Battle| {
        b.active[&player]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .mana
    };
    assert!((mana(&battle) - 2.).abs() < 1e-6);
    battle
        .active
        .get_mut(&player)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position
        .x += 40.;
    for _ in 0..61 {
        battle.advance(vec![], 1. / 60.);
    }
    assert!(
        (mana(&battle) - 2.).abs() < 1e-6,
        "second pulse must not follow the player"
    );

    let position = battle.active[&player].unit().unwrap().dynamic.position;
    battle
        .active
        .get_mut(&player)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .mana = 9.;
    battle.enqueue(Box::new(
        crate::cards::card_order_strengthener::ManaZone::new(player, position, 25., 1., 2.),
    ));
    for _ in 0..61 {
        battle.advance(vec![], 1. / 60.);
    }
    assert_eq!(mana(&battle), 10.);
}
#[test]
fn mana_zone_allows_reentry_before_the_second_pulse() {
    let mut cfg = BattleConfig::default();
    cfg.mana_initial = 0.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_attack_range = 0.;
    let mut b = Battle::new(cfg);
    let player = StateId(1);
    let center = b.active[&player].unit().unwrap().dynamic.position;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::ManaZone::new(player, center, 25., 1., 2.),
    ));
    b.active
        .get_mut(&player)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position
        .x += 40.;
    for _ in 0..61 {
        b.advance(vec![], 1. / 60.);
    }
    let mana = |b: &Battle| {
        b.active[&player]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .mana
    };
    assert!(mana(&b).abs() < 1e-6);
    b.active
        .get_mut(&player)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = center;
    for _ in 0..61 {
        b.advance(vec![], 1. / 60.);
    }
    assert!((mana(&b) - 2.).abs() < 1e-6);
    let other = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .mana;
    assert!(other.abs() < 1e-6, "the fixed area only restores its owner");
}
#[test]
fn card_order_strengthener_note_tracks_and_defeats_enemy_afterimage_once() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 5000.;
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let origin = b.active[&source].unit().unwrap().dynamic.position;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::Invisible, false);
    let ghost = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        origin + Point { x: 45., y: 0. },
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        3.5,
    )));
    b.enqueue(Box::new(crate::cards::card_order_strengthener::Notes::new(
        context(source, origin),
        origin,
        43.,
        1,
        0.1,
        0.4,
        80.,
        42,
    )));
    let mut defeats = 0;
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
        defeats += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(e.event, crate::cards::CardEvent::AuxiliaryTargetDefeated { target, .. } if target == ghost)).count();
    }
    assert_eq!(defeats, 1);
    assert_eq!(b.active[&source].unit().unwrap().dynamic.health, 4946.);
}
#[test]
fn card_order_strengthener_note_retargets_when_afterimage_disappears_in_flight() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let origin = b.active[&source].unit().unwrap().dynamic.position;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::Invisible, false);
    let ghost = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        origin + Point { x: 45., y: 0. },
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        3.5,
    )));
    b.enqueue(Box::new(crate::cards::card_order_strengthener::Notes::new(
        context(source, origin),
        origin,
        43.,
        1,
        0.1,
        0.4,
        80.,
        42,
    )));
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active.contains_key(&ghost));
    assert!(b.active.values().any(|s| s
        .moving_visual()
        .is_some_and(|(_, _, visual)| visual == "card_order_strengthener_note")));
    b.active.remove(&ghost);
    let replacement = enemy(&mut b, origin + Point { x: 60., y: 10. });
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&replacement].unit().unwrap().dynamic.health, 957.);
}
#[test]
fn ascending_notes_are_independent_tracked_damage_not_basic_attacks() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    let mut battle = Battle::new(cfg);
    let source = StateId(1);
    let origin = battle.active[&source].unit().unwrap().dynamic.position;
    battle.enqueue(Box::new(crate::cards::card_order_strengthener::Notes::new(
        context(source, origin),
        origin,
        43.,
        6,
        0.1,
        0.4,
        80.,
        42,
    )));
    let mut hits = BTreeSet::new();
    for _ in 0..360 {
        battle.advance(vec![], 1. / 60.);
        for event in &battle.events {
            if let crate::cards::CardEvent::DamageResolved {
                emitter,
                source: Some(id),
                target: StateId(2),
                before,
                after,
                ..
            } = &event.event
            {
                if *id == source && (before - after - 43.).abs() < 1e-9 {
                    hits.insert(*emitter);
                }
            }
        }
    }
    assert_eq!(hits.len(), 6);
    assert_eq!(
        battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        100_000. - 6. * 43.
    );
}
#[test]
fn note_retargets_after_locked_target_disappears() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    let mut battle = Battle::new(cfg);
    let source = StateId(1);
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::Invisible, false);
    let origin = battle.active[&source].unit().unwrap().dynamic.position;
    let first = enemy(
        &mut battle,
        Point {
            x: origin.x + 45.,
            y: origin.y,
        },
    );
    battle.enqueue(Box::new(crate::cards::card_order_strengthener::Notes::new(
        context(source, origin),
        origin,
        43.,
        1,
        0.1,
        0.4,
        80.,
        42,
    )));
    for _ in 0..10 {
        battle.advance(vec![], 1. / 60.);
    }
    battle.active.remove(&first);
    let next = enemy(
        &mut battle,
        Point {
            x: origin.x + 60.,
            y: origin.y + 10.,
        },
    );
    for _ in 0..90 {
        battle.advance(vec![], 1. / 60.);
    }
    assert_eq!(battle.active[&next].unit().unwrap().dynamic.health, 957.);
}
#[test]
fn notes_choose_independent_targets_and_do_not_splash() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::Invisible, false);
    let origin = b.active[&source].unit().unwrap().dynamic.position;
    let left = enemy(
        &mut b,
        Point {
            x: origin.x + 55.,
            y: origin.y - 15.,
        },
    );
    let right = enemy(
        &mut b,
        Point {
            x: origin.x + 55.,
            y: origin.y + 15.,
        },
    );
    b.enqueue(Box::new(crate::cards::card_order_strengthener::Notes::new(
        context(source, origin),
        origin,
        43.,
        20,
        0.1,
        0.4,
        80.,
        42,
    )));
    for _ in 0..900 {
        b.advance(vec![], 1. / 60.);
    }
    let l = b.active[&left].unit().unwrap().dynamic.health;
    let r = b.active[&right].unit().unwrap().dynamic.health;
    assert!(
        l < 1000. && r < 1000.,
        "each target should receive individually selected notes"
    );
    assert_eq!(
        (1000. - l) + (1000. - r),
        20. * 43.,
        "each note hits one target exactly once"
    );
}
#[test]
fn shadow_book_uses_auto_target_and_effect_only_scaled_attributes() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = vec!["one_book".into(); 5];
    cfg.test_card_levels.insert("one_book".into(), 18);
    let mut battle = Battle::new(cfg);
    let player = StateId(1);
    let card = battle.active[&player]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    let origin = battle.active[&player].unit().unwrap().dynamic.position;
    let manual = Point {
        x: origin.x - 10.,
        y: origin.y,
    };
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: manual,
        }],
        1. / 60.,
    );
    let context = battle
        .events
        .iter()
        .find_map(|event| match &event.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "one_book" => {
                Some(c.clone())
            }
            _ => None,
        })
        .expect("ordinary book cast must be accepted");
    let mana = battle.active[&player]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .mana;
    battle.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(context, 0.3, 0.76).unwrap(),
    ));
    let mut original = None;
    let mut shadow = None;
    for _ in 0..180 {
        battle.advance(vec![], 1. / 60.);
        for state in battle.active.values() {
            let Some(ctx) = state.effect_context() else {
                continue;
            };
            let Some(unit) = state.unit() else {
                continue;
            };
            if ctx.effect_id != "one_book" {
                continue;
            }
            let item = (unit.base.max_health, unit.base.attack_damage, ctx.target);
            match ctx.invocation {
                crate::cards::Invocation::PlayerCard => original = Some(item),
                crate::cards::Invocation::Effect => shadow = Some(item),
                _ => {}
            }
        }
        if original.is_some() && shadow.is_some() {
            break;
        }
    }
    let original = original.expect("original book");
    let shadow = shadow.expect("shadow book");
    assert_eq!((original.0, original.1), (516., 23.));
    assert_eq!((shadow.0, shadow.1), (392., 17.));
    assert_ne!(
        original.2, shadow.2,
        "shadow must use auto-target instead of manual cast location"
    );
    assert!(
        (battle.active[&player]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .mana
            - mana)
            .abs()
            < 1e-6
    );
}
#[test]
fn shadow_sand_uses_auto_target_and_scales_actual_damage_once() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 10_000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = vec!["exploding_sand".into(); 5];
    cfg.test_card_levels.insert("exploding_sand".into(), 18);
    let expected = (cfg.card_definitions["exploding_sand"].levels[&18]["damage"] * 0.76).round();
    let mut b = Battle::new(cfg);
    let player = StateId(1);
    let origin = b.active[&player].unit().unwrap().dynamic.position;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point {
        x: origin.x + 20.,
        y: origin.y,
    };
    let card = b.active[&player]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point {
                x: origin.x - 20.,
                y: origin.y,
            },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "exploding_sand" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    b.active
        .get_mut(&player)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(995), 0, Modifier::BlockCast, true);
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        10_000. - expected
    );
}
#[test]
fn shadow_broom_moves_only_its_visual_path_and_preserves_the_player() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 10_000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["flying_broomstick".into(); 5];
    cfg.test_card_levels.insert("flying_broomstick".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 125., y: 42.5 };
    let origin = b.active[&source].unit().unwrap().dynamic.position;
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "flying_broomstick" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "flying_broomstick")
    });
    b.active.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "flying_broomstick")
    });
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    b.active
        .get_mut(&source)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(995), 0, Modifier::BlockCast, true);
    let mut moved = false;
    for _ in 0..240 {
        b.advance(vec![], 1. / 60.);
        let p = b.active[&source].unit().unwrap();
        assert_eq!(
            p.dynamic.position, origin,
            "independent flight must not move the player"
        );
        assert_eq!(p.height, Height::Ground);
        moved |= b.active.values().any(|s| {
            s.moving_visual()
                .is_some_and(|(p, _, v)| v == "broom_shadow" && p.distance(origin) > 1.)
        });
    }
    assert!(moved, "independent flight must expose its own trajectory");
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        10_000. - 96.
    );
}
#[test]
fn shadow_troll_scales_hp_and_attack_without_changing_speed_or_cycle() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["troll".into(); 5];
    cfg.test_card_levels.insert("troll".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "troll" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    let mut original = None;
    let mut shadow = None;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        for state in b.active.values() {
            let Some(ctx) = state.effect_context() else {
                continue;
            };
            let Some(unit) = state.unit() else {
                continue;
            };
            if ctx.effect_id != "troll" {
                continue;
            }
            let value = (
                unit.base.max_health,
                unit.base.attack_damage,
                unit.base.move_speed,
                ctx.values["attack_period"],
            );
            match ctx.invocation {
                crate::cards::Invocation::PlayerCard => original = Some(value),
                crate::cards::Invocation::Effect => shadow = Some(value),
                _ => {}
            }
        }
        if original.is_some() && shadow.is_some() {
            break;
        }
    }
    let o = original.unwrap();
    let s = shadow.unwrap();
    assert_eq!((o.0, o.1), (1014., 221.));
    assert_eq!((s.0, s.1), (771., 168.));
    assert_eq!((s.2, s.3), (o.2, o.3));
}
#[test]
fn shadow_crystal_adds_independent_scaled_group_without_extra_cast() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_attack_damage = 43.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = vec!["crystal_ball".into(); 5];
    cfg.test_card_levels.insert("crystal_ball".into(), 18);
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 80.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let source = StateId(1);
    b.active
        .get_mut(&source)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "crystal_ball" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76)
            .expect("crystal shadow must be supported"),
    ));
    let mut paid = 0;
    for _ in 0..55 {
        b.advance(vec![], 1. / 60.);
        paid += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(&e.event, crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "crystal_ball")).count();
    }
    let player = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(player.unit.modifiers.crystal_groups.len(), 2);
    assert!((player.data.mana - 6.).abs() < 1e-8);
    assert_eq!(paid, 0, "the shadow must not emit another paid-card event");
    let unit = b.active.get_mut(&source).unwrap().unit_mut().unwrap();
    unit.modifiers.remove_source(StateId(999));
    unit.base.attack_range = 80.;
    let mut damage = Vec::new();
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        for record in &b.events {
            if record.tick + 1 != b.tick {
                continue;
            }
            if let crate::cards::CardEvent::DamageResolved {
                source: Some(attacker),
                target: StateId(2),
                before,
                after,
                ..
            } = &record.event
            {
                if *attacker == source {
                    damage.push((before - after).round() as u32);
                }
            }
        }
        if damage.len() >= 6 {
            break;
        }
    }
    damage.sort_unstable();
    assert_eq!(
        damage,
        vec![65, 65, 65, 86, 86, 86],
        "the shadow multiplier applies after the normal crystal damage is rounded"
    );
    assert!(b.active[&source]
        .unit()
        .unwrap()
        .modifiers
        .crystal_groups
        .is_empty());
}
#[test]
fn shadow_flock_uses_independent_attached_birds_and_scaled_damage_columns() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = vec!["protective_bird".into(); 5];
    cfg.test_card_levels.insert("protective_bird".into(), 18);
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 90.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let source = StateId(1);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "protective_bird" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76)
            .expect("flock shadow must be supported"),
    ));
    for _ in 0..35 {
        b.advance(vec![], 1. / 60.);
    }
    let unit = b.active[&source].unit().unwrap();
    assert_eq!(
        unit.modifiers
            .bird_flocks
            .values()
            .map(|x| x.0)
            .collect::<Vec<_>>(),
        vec![6, 6]
    );
    assert!((unit.effective().move_speed_multiplier - 1.5).abs() < 1e-9);
    b.enqueue(Box::new(TriggerDamage {
        target: source,
        source: StateId(2),
        amount: 100.,
    }));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let unit = b.active[&source].unit().unwrap();
    assert_eq!(unit.dynamic.health, 99_950.);
    let mut remaining: Vec<_> = unit.modifiers.bird_flocks.values().map(|x| x.0).collect();
    remaining.sort_unstable();
    assert_eq!(
        remaining,
        [5, 6],
        "one hit consumes one bird from one flock"
    );
    let mut original = BTreeSet::new();
    let mut shadow = BTreeSet::new();
    let mut shots = BTreeMap::new();
    for _ in 0..570 {
        b.advance(vec![], 1. / 60.);
        for (&id, state) in &b.active {
            if state
                .moving_visual()
                .is_some_and(|(_, _, visual)| visual == "bird")
            {
                if let Some(context) = state
                    .effect_context()
                    .filter(|c| c.kind == "protective_bird")
                {
                    shots.insert(id, context.invocation.clone());
                }
            }
        }
        for e in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                emitter,
                target: StateId(2),
                before,
                after,
                ..
            } = &e.event
            {
                if let Some(invocation) = shots.get(emitter) {
                    match invocation {
                        crate::cards::Invocation::PlayerCard => {
                            original.insert((before - after).round() as u32);
                        }
                        crate::cards::Invocation::Effect => {
                            shadow.insert((before - after).round() as u32);
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    assert_eq!(original, BTreeSet::from([116, 139, 162]));
    assert_eq!(shadow, BTreeSet::from([88, 106, 123]));
    assert!(b.active[&source]
        .unit()
        .unwrap()
        .modifiers
        .bird_flocks
        .is_empty());
    assert!(
        (b.active[&source]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier
            - 1.)
            .abs()
            < 1e-9
    );
}
#[test]
fn shadow_apparition_does_not_replace_original_temporary_move() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = vec!["group_teleport".into(); 5];
    cfg.test_card_levels.insert("group_teleport".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let p = b
        .active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 40., y: 80. };
    p.unit.dynamic.health = 5000.;
    let (card, moves) = (p.data.deck[0].id, p.data.move_cards);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "group_teleport" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let player = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(
        player.data.temporary_apparition.is_some(),
        "the original cast's temporary card must remain active"
    );
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    let player = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(player.data.temporary_apparition.is_none());
    assert_eq!(player.unit.dynamic.position, Point { x: 100., y: 80. });
    assert_eq!(player.unit.dynamic.health, 5215.);
    assert!((player.data.mana - 8.).abs() < 1e-8);
    assert_eq!(player.data.move_cards, moves);
}
#[test]
fn shadow_apparition_transports_owner_under_control_without_granting_temporary_card() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let origin = Point { x: 40., y: 80. };
    let unit = b.active.get_mut(&source).unwrap().unit_mut().unwrap();
    unit.dynamic.position = origin;
    unit.dynamic.health = 5000.;
    unit.modifiers
        .register(StateId(999), 0, Modifier::BlockCast, true);
    let def = &b.config.card_definitions["group_teleport"];
    let mut ctx = context(source, origin);
    ctx.kind = "group_teleport".into();
    ctx.effect_id = "group_teleport".into();
    ctx.values = def.parameters.clone();
    ctx.values.extend(def.levels[&18].clone());
    let player = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    let (mana, moves) = (player.data.mana, player.data.move_cards);
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    let mut accepted = 0;
    for _ in 0..160 {
        b.advance(vec![], 1. / 60.);
        accepted += b
            .events
            .iter()
            .filter(|e| {
                e.tick + 1 == b.tick
                    && matches!(&e.event, crate::cards::CardEvent::PlayerCardAccepted(_, _))
            })
            .count();
    }
    let player = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(player.unit.dynamic.position, Point { x: 100., y: 80. });
    assert_eq!(player.unit.dynamic.health, 5093.);
    assert_eq!(player.unit.dynamic.facing, 0.);
    assert!((player.data.mana - mana).abs() < 1e-8);
    assert_eq!(player.data.move_cards, moves);
    assert!(player.data.temporary_apparition.is_none());
    assert_eq!(accepted, 0);
}
#[test]
fn shadow_apparition_uses_its_origin_without_granting_player_move_card() {
    struct Relocate(StateId, Point);
    impl State for Relocate {
        fn grade(&self) -> Grade {
            Grade(3)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: self.0,
                    operation: Modification::InstantDisplacement {
                        to: self.1,
                        own_half: true,
                        propagate_owner_move: false,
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
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let origin = Point { x: 40., y: 80. };
    b.active
        .get_mut(&source)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = origin;
    let base = b.active[&source].unit().unwrap().base;
    let ally = b.insert_initial(Box::new(Dummy(Unit {
        base,
        dynamic: UnitDynamic {
            position: Point { x: 45., y: 80. },
            facing: 0.,
            health: 1000.,
        },
        modifiers: Modifiers::default(),
        team: Team::A,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    })));
    let def = &b.config.card_definitions["group_teleport"];
    let mut ctx = context(source, origin);
    ctx.kind = "group_teleport".into();
    ctx.effect_id = "group_teleport".into();
    ctx.values = def.parameters.clone();
    ctx.values.extend(def.levels[&18].clone());
    let moves = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .move_cards;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76)
            .expect("apparition shadow must be supported"),
    ));
    let mut effect_context = None;
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
        effect_context = b.pending.values().find_map(|s| {
            s.effect_context()
                .filter(|c| c.kind == "group_teleport")
                .cloned()
        });
        if effect_context.is_some() {
            break;
        }
    }
    let effect = effect_context.expect("shadow must schedule the real apparition effect");
    let delta = effect.target - effect.origin.unwrap();
    assert!(delta.length() > 0.);
    let ally_at_cast = b.active[&ally].unit().unwrap().dynamic.position;
    b.enqueue(Box::new(Relocate(source, Point { x: 5., y: 80. })));
    for _ in 0..130 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&source].unit().unwrap().dynamic.position,
        Point { x: 5., y: 80. }
    );
    assert!(
        b.active[&ally]
            .unit()
            .unwrap()
            .dynamic
            .position
            .distance(ally_at_cast + delta)
            < 1e-6,
        "ally={:?}, origin={:?}, target={:?}, delta={delta:?}",
        b.active[&ally].unit().unwrap().dynamic.position,
        effect.origin,
        effect.target
    );
    assert_eq!(b.active[&ally].unit().unwrap().dynamic.health, 1093.);
    let player = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(player.data.move_cards, moves);
    assert!(player.data.temporary_apparition.is_none());
}
#[test]
fn actual_paid_descending_melody_can_summon_above_player_clone_cap() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = [
        "player_clone",
        "random_lightning",
        "freezing_zone",
        "player_clone",
        "exploding_sand",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for kind in ["player_clone", "random_lightning", "freezing_zone"] {
        cfg.test_card_levels.insert(kind.into(), 18);
    }
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let p = b
        .active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let index = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "player_clone")
        .unwrap();
    p.data.deck.swap(0, index);
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    let mut ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "player_clone" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    ctx.invocation = crate::cards::Invocation::Effect;
    b.enqueue(crate::cards::execute(ctx).unwrap());
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let listener = b.insert_initial(Box::new(
        crate::cards::card_order_strengthener::CardOrderStrengthener::new(1, source, 42),
    ));
    for kind in ["random_lightning", "freezing_zone", "player_clone"] {
        let p = b
            .active
            .get_mut(&source)
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.mana = 10.;
        let index = p.data.deck.iter().position(|c| c.kind == kind).unwrap();
        p.data.deck.swap(0, index);
        let card_id = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id,
                target: Point { x: 140., y: 80. },
            }],
            1. / 60.,
        );
        assert!(b.events.iter().any(|e| matches!(&e.event, crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == kind)), "{kind} must be accepted");
        for _ in 0..90 {
            b.advance(vec![], 1. / 60.);
        }
    }
    let clones = b
        .active
        .values()
        .filter(|s| {
            s.effect_context()
                .is_some_and(|c| c.kind == "player_clone" && c.owner == 1)
                && s.unit()
                    .is_some_and(|u| u.kind == UnitKind::Clone && u.dynamic.health > 0.)
        })
        .count();
    assert_eq!(
        clones, 4,
        "the third paid summon fills the cap and the descending shadow exceeds it"
    );
    let echo = b.active[&listener]
        .as_any()
        .downcast_ref::<crate::cards::card_order_strengthener::CardOrderStrengthener>()
        .unwrap();
    assert_eq!(echo.sequence(), &[4]);
    assert_eq!(echo.unsupported(), 0);
}
#[test]
fn shadow_summons_all_survive_regardless_of_insertion_order() {
    fn run(scales: [f64; 3]) -> Vec<i32> {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        cfg.test_deck = vec!["player_clone".into(); 5];
        cfg.test_card_levels.insert("player_clone".into(), 18);
        let mut b = Battle::new(cfg);
        let card = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .deck[0]
            .id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 60., y: 80. },
            }],
            1. / 60.,
        );
        let ctx = b
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "player_clone" => {
                    Some(c.clone())
                }
                _ => None,
            })
            .unwrap();
        for scale in scales {
            b.enqueue(Box::new(
                crate::cards::card_order_strengthener::Shadow::new(ctx.clone(), 0.3, scale)
                    .unwrap(),
            ));
        }
        for _ in 0..120 {
            b.advance(vec![], 1. / 60.);
        }
        let mut health: Vec<_> = b
            .active
            .values()
            .filter_map(|s| {
                let ctx = s.effect_context()?;
                let unit = s.unit()?;
                (ctx.kind == "player_clone"
                    && unit.kind == UnitKind::Clone
                    && unit.dynamic.health > 0.)
                    .then_some(unit.base.max_health as i32)
            })
            .collect();
        health.sort_unstable();
        health
    }
    let forward = run([0.5, 0.6, 0.76]);
    let reverse = run([0.76, 0.6, 0.5]);
    assert_eq!(forward, vec![285, 342, 433, 570]);
    assert_eq!(forward, reverse);
}
#[test]
fn shadow_control_immune_carrot_attaches_with_scaled_attacks_even_above_owner_cap() {
    let mut cfg = BattleConfig::default();
    cfg.player_max_health = 5000.;
    cfg.player_attack_range = 50.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["control_immune_carrot".into(); 5];
    cfg.test_card_levels
        .insert("control_immune_carrot".into(), 18);
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 70.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    let source = StateId(1);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _)
                if c.kind == "control_immune_carrot" =>
            {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    for _ in 0..3 {
        b.enqueue(Box::new(
            crate::cards::card_order_strengthener::Shadow::new(ctx.clone(), 0.3, 0.76)
                .expect("control_immune_carrot shadow must be supported"),
        ));
    }
    let mut damages = BTreeSet::new();
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        for record in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                emitter,
                target: StateId(2),
                before,
                after,
                ..
            } = &record.event
            {
                if b.active
                    .get(emitter)
                    .and_then(|s| s.effect_context())
                    .is_some_and(|c| c.kind == "control_immune_carrot")
                {
                    damages.insert((before - after).round() as i32);
                }
            }
        }
    }
    let count = b
        .active
        .values()
        .filter(|s| {
            s.effect_context()
                .is_some_and(|c| c.kind == "control_immune_carrot" && c.owner == 1)
        })
        .count();
    assert_eq!(
        count, 4,
        "all three shadows attach even though the ordinary owner cap is three"
    );
    assert_eq!(
        b.active[&source].unit().unwrap().base.max_health,
        5000. + 454. + 3. * 345.
    );
    assert_eq!(
        damages,
        BTreeSet::from([6, 8]),
        "only the shadow attacks use the damage multiplier"
    );
    let player = b
        .active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "player_clone".into();
    player.data.deck[0].level = 18;
    player.data.deck[0].cost = 4.;
    let clone_card = player.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: clone_card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..8 {
        b.advance(vec![], 1. / 60.);
    }
    let clone = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.unit()
                .is_some_and(|u| u.kind == UnitKind::Clone && u.team == Team::A)
        })
        .unwrap()
        .0;
    let clone_unit = b.active[&clone].unit().unwrap();
    assert_eq!(
        clone_unit.base.max_health, 570.,
        "clone must not inherit the attachments' max-health grants"
    );
    assert!(!clone_unit.effective().control_immune);
    let inherited = b
        .active
        .values()
        .filter(|s| {
            s.as_any()
                .downcast_ref::<crate::cards::control_immune_carrot::ControlImmuneCarrot>()
                .is_some_and(|attach| attach.attached_target() == clone)
        })
        .count();
    assert_eq!(
        inherited, 4,
        "all four independent attacks must be inherited"
    );
    let mut inherited_damage = BTreeSet::new();
    for _ in 0..160 {
        b.advance(vec![], 1. / 60.);
        for record in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                emitter,
                target: StateId(2),
                before,
                after,
                ..
            } = &record.event
            {
                if b.active.get(emitter).is_some_and(|s| {
                    s.as_any()
                        .downcast_ref::<crate::cards::control_immune_carrot::ControlImmuneCarrot>()
                        .is_some_and(|attach| attach.attached_target() == clone)
                }) {
                    inherited_damage.insert((before - after).round() as i32);
                }
            }
        }
    }
    assert_eq!(inherited_damage, BTreeSet::from([6, 8]));
}
#[test]
fn shadow_memory_bottle_is_scaled_and_cannot_restore_player_resources() {
    for existing in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 1.;
        cfg.mana_regen_interval = 1e12;
        cfg.move_regen_intervals = vec![1e12];
        let mut b = Battle::new(cfg);
        let def = &b.config.card_definitions["accelerating_bottle"];
        let mut values = def.parameters.clone();
        values.extend(def.levels[&18].clone());
        values.insert("__player_mana_before".into(), 9.);
        values.insert("__player_moves_before".into(), 20.);
        let ctx = crate::cards::CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: "accelerating_bottle".into(),
            played_kind: "accelerating_bottle".into(),
            instance_id: None,
            target_unit: None,
            effect_id: "accelerating_bottle".into(),
            values,
            level: 18,
            source: StateId(1),
            owner: 1,
            team: Team::A,
            target: Point { x: 60., y: 80. },
            origin: Some(Point { x: 50., y: 80. }),
            facing: 0.,
            invocation: crate::cards::Invocation::Effect,
            cost: 0.,
        }
        .separate_runtime();
        if existing {
            let mut original = ctx.clone();
            original.invocation = crate::cards::Invocation::PlayerCard;
            b.enqueue(crate::cards::execute(original).unwrap());
        }
        for _ in 0..2 {
            b.enqueue(Box::new(
                crate::cards::card_order_strengthener::Shadow::new(ctx.clone(), 0.3, 0.76).unwrap(),
            ));
        }
        for _ in 0..60 {
            b.advance(vec![], 1. / 60.);
        }
        let bottles: Vec<_> = b
            .active
            .values()
            .filter(|s| {
                s.effect_context()
                    .is_some_and(|c| c.kind == "accelerating_bottle")
                    && s.unit().is_some()
            })
            .collect();
        let mut hp: Vec<_> = bottles
            .iter()
            .map(|s| s.unit().unwrap().base.max_health as u32)
            .collect();
        hp.sort_unstable();
        assert_eq!(
            hp,
            if existing {
                vec![277, 277, 364]
            } else {
                vec![277, 277]
            }
        );
        if !existing {
            for _ in 0..650 {
                b.advance(vec![], 1. / 60.);
            }
            let p = b.active[&StateId(1)]
                .as_any()
                .downcast_ref::<PlayerState>()
                .unwrap();
            assert!((p.data.mana - 1.).abs() < 1e-8);
            assert_ne!(p.data.move_cards, 20);
        }
    }
}
#[test]
fn shadow_summons_keep_opposing_players_separate_above_cap() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["player_clone".into(); 5];
    cfg.test_card_levels.insert("player_clone".into(), 18);
    let mut b = Battle::new(cfg);
    let mut inputs = Vec::new();
    for (source, player) in [(StateId(1), 1), (StateId(2), 2)] {
        let card = b.active[&source]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .deck[0]
            .id;
        let target = b.active[&source].unit().unwrap().dynamic.position;
        inputs.push(Input::Cast {
            player,
            card_id: card,
            target,
        });
    }
    b.advance_inputs(inputs, 1. / 60.);
    let contexts: Vec<_> = b
        .events
        .iter()
        .filter_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "player_clone" => {
                Some(c.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(contexts.len(), 2);
    for ctx in contexts {
        for _ in 0..3 {
            b.enqueue(Box::new(
                crate::cards::card_order_strengthener::Shadow::new(ctx.clone(), 0.3, 0.76).unwrap(),
            ));
        }
    }
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    for owner in [1, 2] {
        let count = b
            .active
            .values()
            .filter(|s| {
                s.effect_context()
                    .is_some_and(|c| c.kind == "player_clone" && c.owner == owner)
                    && s.unit()
                        .is_some_and(|u| u.kind == UnitKind::Clone && u.dynamic.health > 0.)
            })
            .count();
        assert_eq!(count, 4, "owner {owner} must receive every shadow summon");
    }
}
#[test]
fn shadow_three_books_preserves_full_batches_above_threshold() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["three_books".into(); 5];
    cfg.test_card_levels.insert("three_books".into(), 18);
    cfg.card_definitions
        .get_mut("three_books")
        .unwrap()
        .parameters
        .insert("summon_team_limit".into(), 4.);
    let mut b = Battle::new(cfg);
    let card = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "three_books" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    for _ in 0..2 {
        b.enqueue(Box::new(
            crate::cards::card_order_strengthener::Shadow::new(ctx.clone(), 0.3, 0.76).unwrap(),
        ));
    }
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    let count = b
        .active
        .values()
        .filter(|s| {
            s.effect_context().is_some_and(|c| c.kind == "three_books")
                && s.unit().is_some_and(|u| u.dynamic.health > 0.)
        })
        .count();
    assert_eq!(
        count, 9,
        "both independent shadow batches must complete even above the threshold"
    );
}
#[test]
fn shadow_player_clone_concurrent_summons_exceed_owner_limit() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = vec!["player_clone".into(); 5];
    cfg.test_card_levels.insert("player_clone".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "player_clone" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    // Only the paid card checks the limit; the independent shadows do not.
    for _ in 0..3 {
        b.enqueue(Box::new(
            crate::cards::card_order_strengthener::Shadow::new(ctx.clone(), 0.3, 0.76).unwrap(),
        ));
    }
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    let count = b
        .active
        .values()
        .filter(|s| {
            s.effect_context().is_some_and(|c| c.kind == "player_clone")
                && s.unit()
                    .is_some_and(|u| u.kind == UnitKind::Clone && u.dynamic.health > 0.)
        })
        .count();
    assert_eq!(
        count, 4,
        "all concurrent shadow summons must execute even above the owner limit"
    );
    let p = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    let next_card = p.data.deck[0].id;
    let mana_before = p.data.mana;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: next_card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    let p = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(
        (p.data.mana - mana_before).abs() < 1e-8,
        "ordinary cards still obey their cap before payment"
    );
    assert!(
        p.data.deck.iter().take(4).any(|c| c.id == next_card),
        "a rejected ordinary card must not rotate"
    );
}
#[test]
fn shadow_player_clone_scales_clone_after_calculating_its_attack() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["player_clone".into(); 5];
    cfg.test_card_levels.insert("player_clone".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "player_clone" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    let mut original = None;
    let mut shadow = None;
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
        for s in b.active.values() {
            let Some(c) = s.effect_context() else {
                continue;
            };
            let Some(u) = s.unit() else {
                continue;
            };
            if c.kind != "player_clone" || u.kind != UnitKind::Clone {
                continue;
            }
            let item = (
                u.base.max_health,
                u.base.attack_damage,
                u.base.move_speed,
                c.values["self_cost"],
            );
            match c.invocation {
                crate::cards::Invocation::PlayerCard => original = Some(item),
                crate::cards::Invocation::Effect => shadow = Some(item),
                _ => {}
            }
        }
        if original.is_some() && shadow.is_some() {
            break;
        }
    }
    let o = original.unwrap();
    let s = shadow.unwrap();
    assert_eq!((o.0, o.1, o.3), (570., 22., 14.));
    assert_eq!((s.0, s.1, s.3), (433., 17., 11.));
    assert_eq!(s.2, o.2);
}
#[test]
fn shadow_firework_scales_each_damage_column_and_preserves_pulses() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 10_000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = vec!["explosive_firework".into(); 5];
    cfg.test_card_levels.insert("explosive_firework".into(), 18);
    let mut b = Battle::new(cfg);
    let player = StateId(1);
    let origin = b.active[&player].unit().unwrap().dynamic.position;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point {
        x: origin.x + 40.,
        y: origin.y,
    };
    let card = b.active[&player]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point {
                x: origin.x - 40.,
                y: origin.y,
            },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "explosive_firework" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for _ in 0..360 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        10_000. - 7. * 83. - 331.
    );
}
#[test]
fn shadow_linked_damage_scales_after_each_original_pulse_and_keeps_shared_stacks() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["linked_damage".into(); 5];
    cfg.test_card_levels.insert("linked_damage".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "linked_damage" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    // Isolate this independent copy; do not let the initial accepted cast
    // contribute its own pulses to the expected sequence.
    b.pending.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "linked_damage")
    });
    b.active.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "linked_damage")
    });
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    let mut pulses = BTreeMap::new();
    for tick in 0..400 {
        if tick == 60 {
            let unit = b.active.get_mut(&source).unwrap().unit_mut().unwrap();
            unit.modifiers
                .register(StateId(996), 0, Modifier::BlockCast, true);
            unit.dynamic.position = Point { x: 200., y: 80. };
        }
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            if let crate::cards::CardEvent::DamageResolved {
                source: Some(id),
                target: StateId(2),
                before,
                after,
                ..
            } = &e.event
            {
                if *id == source {
                    pulses.insert(e.tick, (before - after).round() as u32);
                }
            }
        }
    }
    assert_eq!(
        pulses.values().copied().collect::<Vec<_>>(),
        vec![19, 38, 57, 76, 76, 76, 76, 76]
    );
    assert_eq!(
        b.active[&StateId(2)]
            .unit()
            .unwrap()
            .modifiers
            .linked_damage_stacks(),
        1
    );
}
#[test]
fn shadow_snowball_scales_the_final_distance_band_damage() {
    fn fire(scale: f64) -> f64 {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 100_000.;
        cfg.mana_initial = 10.;
        cfg.test_deck = vec!["growing_snowball".into(); 5];
        cfg.test_card_levels.insert("growing_snowball".into(), 18);
        let mut b = Battle::new(cfg);
        let source = StateId(1);
        let card = b.active[&source]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .deck[0]
            .id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 150., y: 80. },
            }],
            1. / 60.,
        );
        let ctx = b
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _)
                    if c.kind == "growing_snowball" =>
                {
                    Some(c.clone())
                }
                _ => None,
            })
            .unwrap();
        b.pending.retain(|_, s| {
            !s.effect_context()
                .is_some_and(|c| c.kind == "growing_snowball")
        });
        b.active.retain(|_, s| {
            !s.effect_context()
                .is_some_and(|c| c.kind == "growing_snowball")
        });
        b.active
            .get_mut(&source)
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap()
            .data
            .casting = None;
        b.enqueue(Box::new(
            crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, scale).unwrap(),
        ));
        for _ in 0..180 {
            b.advance(vec![], 1. / 60.);
            if let Some(amount) = b.events.iter().find_map(|e| match &e.event {
                crate::cards::CardEvent::DamageResolved {
                    source: Some(id),
                    target: StateId(2),
                    before,
                    after,
                    ..
                } if *id == source => Some(before - after),
                _ => None,
            }) {
                return amount;
            }
        }
        panic!("shadow snowball never hit");
    }
    let original = fire(1.);
    let copied = fire(0.76);
    assert!(original > 104., "test must exercise a grown distance band");
    assert_eq!(copied, (original * 0.76).round());
}
#[test]
fn shadow_chain_blast_scales_after_shield_multiplier() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["bouncing_aoe".into(); 5];
    cfg.test_card_levels.insert("bouncing_aoe".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.dynamic.position = Point { x: 80., y: 80. };
    enemy.modifiers.grant_shield(StateId(777), 1000.);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "bouncing_aoe" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "bouncing_aoe"));
    b.active
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "bouncing_aoe"));
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for _ in 0..240 {
        b.advance(vec![], 1. / 60.);
    }
    let enemy = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(enemy.dynamic.health, 1000.);
    assert_eq!(enemy.modifiers.shield_total(), 833.);
}
#[test]
fn shadow_breakable_control_scales_only_the_final_extra_damage() {
    for (kind, damage) in [
        ("cast_reverser", 20.),
        ("cast_reverser", 82.),
        ("bouncing_control", 20.),
        ("bouncing_control", 82.),
    ] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 0.;
        cfg.player_max_health = 10_000.;
        cfg.mana_initial = 10.;
        cfg.test_deck = vec![kind.into(); 5];
        cfg.test_card_levels.insert(kind.into(), 18);
        let mut b = Battle::new(cfg);
        let source = StateId(1);
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 80., y: 80. };
        let card = b.active[&source]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .deck[0]
            .id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 80., y: 80. },
            }],
            1. / 60.,
        );
        let ctx = b
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == kind => {
                    Some(c.clone())
                }
                _ => None,
            })
            .unwrap();
        let cap = ctx.values["damage_cap"];
        let factor = ctx.values["bonus_multiplier"];
        b.pending
            .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == kind));
        b.active
            .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == kind));
        b.active
            .get_mut(&source)
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap()
            .data
            .casting = None;
        b.enqueue(Box::new(
            crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
        ));
        let mut active = false;
        for _ in 0..240 {
            b.advance(vec![], 1. / 60.);
            if b.active[&StateId(2)]
                .unit()
                .unwrap()
                .modifiers
                .has_breakable_vulnerability()
            {
                active = true;
                break;
            }
        }
        assert!(active, "{kind} shadow must apply the control");
        b.enqueue(Box::new(TriggerDamage {
            target: StateId(2),
            source,
            amount: damage,
        }));
        for _ in 0..4 {
            b.advance(vec![], 1. / 60.);
        }
        let expected = damage + ((damage * factor).min(cap) * 0.76).round();
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            10_000. - expected,
            "{kind}"
        );
        assert!(!b.active[&StateId(2)]
            .unit()
            .unwrap()
            .modifiers
            .has_breakable_vulnerability());
        if kind == "cast_reverser" {
            assert!(
                b.active[&StateId(2)]
                    .unit()
                    .unwrap()
                    .effective()
                    .reverse_targets
            );
        }
        b.enqueue(Box::new(TriggerDamage {
            target: StateId(2),
            source,
            amount: damage,
        }));
        for _ in 0..4 {
            b.advance(vec![], 1. / 60.);
        }
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            10_000. - expected - damage,
            "{kind} bonus is consumed only once"
        );
    }
}
#[test]
fn shadow_disarm_scales_each_final_target_damage() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 10_000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["disarming".into(); 5];
    cfg.test_card_levels.insert("disarming".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 100., y: 80. };
    let second = enemy(&mut b, Point { x: 120., y: 80. });
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "disarming" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "disarming"));
    b.active
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "disarming"));
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for _ in 0..100 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        10_000. - 228.
    );
    assert_eq!(
        b.active[&second].unit().unwrap().dynamic.health,
        1000. - 171.
    );
}
#[test]
fn shadow_cat_uses_its_own_origin_for_all_three_scaled_stages() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["biting_cat".into(); 5];
    cfg.test_card_levels.insert("biting_cat".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "biting_cat" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    let p = &ctx.values;
    let grow = |key: &str| {
        crate::cards::formulas::recursive_growth(
            p["base_level"] as u32,
            p[key] as u64,
            ctx.level,
            p["growth_numerator"] as u64,
            p["growth_denominator"] as u64,
        )
        .unwrap() as f64
    };
    let first = (grow("base_damage12") * 0.76).round();
    let third = ((grow("base_damage3") * (1. + 2. * p["bonus"])).round() * 0.76).round();
    b.pending
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "biting_cat"));
    b.active
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "biting_cat"));
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for tick in 0..600 {
        if tick == 60 {
            b.active
                .get_mut(&source)
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position = Point { x: 200., y: 80. };
        }
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        100_000. - 2. * first - third
    );
}
#[test]
fn shadow_birds_keep_count_and_scale_each_hit_after_level_growth() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["circling_birds".into(); 5];
    cfg.test_card_levels.insert("circling_birds".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 90., y: 80. };
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 90., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "circling_birds" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    let p = &ctx.values;
    let base = crate::cards::formulas::recursive_growth(
        p["base_level"] as u32,
        p["base_damage"] as u64,
        ctx.level,
        p["growth_numerator"] as u64,
        p["growth_denominator"] as u64,
    )
    .unwrap() as f64;
    let expected = (base * 0.76).round();
    b.pending.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "circling_birds")
    });
    b.active.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "circling_birds")
    });
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for _ in 0..1200 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        100_000. - 6. * expected
    );
}
#[test]
fn shadow_birds_follow_the_owner_when_player_moves() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["circling_birds".into(); 5];
    cfg.test_card_levels.insert("circling_birds".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 190., y: 150. };
    let origin = b.active[&source].unit().unwrap().dynamic.position;
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: origin,
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "circling_birds" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "circling_birds")
    });
    b.active.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "circling_birds")
    });
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for _ in 0..30 {
        b.advance(vec![], 1. / 60.);
    }
    b.active
        .get_mut(&source)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 180., y: 20. };
    for _ in 0..30 {
        b.advance(vec![], 1. / 60.);
    }
    let birds: Vec<_> = b
        .active
        .values()
        .filter_map(|s| {
            s.moving_visual()
                .and_then(|(p, _, v)| (v == "bird").then_some(p))
        })
        .collect();
    assert_eq!(birds.len(), 6);
    assert!(birds
        .iter()
        .all(|position| (position.distance(Point { x: 180., y: 20. }) - 18.).abs() < 1e-6));
}
#[test]
fn shadow_renew_scales_healing_and_does_not_count_as_original_use() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["speed_increasing_spell".into(); 5];
    cfg.test_card_levels
        .insert("speed_increasing_spell".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    b.active
        .get_mut(&source)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 500.;
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _)
                if c.kind == "speed_increasing_spell" =>
            {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "speed_increasing_spell")
    });
    b.active.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "speed_increasing_spell")
    });
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let p = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(
        p.unit.dynamic.health, 633.,
        "shadow healing uses the configured scale"
    );
    let used = p.data.deck.iter().find(|c| c.id == card).unwrap();
    assert_eq!(used.parameters["successful_uses"], 1.);
    assert_eq!(used.cost, 5.);
    assert!(p
        .data
        .deck
        .iter()
        .take(4)
        .all(|c| c.parameters.get("hand_discount") == Some(&1.)));
}
#[test]
fn shadow_spellbook_creates_owned_temporary_cards_and_an_enemy_gift() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = vec!["randomized_book".into(); 5];
    cfg.test_card_levels.insert("randomized_book".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "randomized_book" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "randomized_book")
    });
    b.active.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "randomized_book")
    });
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    let mana = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .mana;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for _ in 0..300 {
        b.advance(vec![], 1. / 60.);
    }
    let owner = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!((owner.data.mana - mana).abs() < 1e-6);
    assert!(owner
        .data
        .deck
        .iter()
        .take(4)
        .all(|c| c.flags.get("one_shot") == Some(&true)
            && c.flags.get("from_book") == Some(&true)
            && c.id > 0));
    let peer = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(peer
        .data
        .deck
        .get(4)
        .is_some_and(|c| c.flags.get("from_book") == Some(&true) && c.id > 0));
}
#[test]
fn shadow_mind_read_creates_one_owned_card_without_consuming_the_enemy_hand() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_deck = vec!["card_stealer".into(); 5];
    cfg.test_card_levels.insert("card_stealer".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let peer_before: Vec<_> = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck
        .iter()
        .take(4)
        .map(|c| c.id)
        .collect();
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "card_stealer" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "card_stealer"));
    b.active
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "card_stealer"));
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    let mana = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .mana;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let p = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    let copied = p.data.deck.get(4).unwrap();
    assert_eq!(copied.kind, "card_stealer");
    assert_eq!(copied.cost, 0.);
    assert_eq!(copied.level, 18);
    assert_eq!(copied.flags.get("from_mind_read"), Some(&true));
    assert!((p.data.mana - mana).abs() < 1e-6);
    let peer_after: Vec<_> = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck
        .iter()
        .take(4)
        .map(|c| c.id)
        .collect();
    assert_eq!(peer_before, peer_after);
}
#[test]
fn shadow_shield_scales_the_shield_value() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["small_shield".into(); 5];
    cfg.test_card_levels.insert("small_shield".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "small_shield" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "small_shield"));
    b.active
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "small_shield"));
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    let mut max: f64 = 0.;
    for _ in 0..45 {
        b.advance(vec![], 1. / 60.);
        max = max.max(b.active[&source].unit().unwrap().modifiers.shield_total());
    }
    assert_eq!(max, 314., "shield uses the configured shadow scale");
}
#[test]
fn shadow_dome_scales_shield_health_and_preserves_decay() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["big_shield".into(); 5];
    cfg.test_card_levels.insert("big_shield".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "big_shield" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "big_shield"));
    b.active
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "big_shield"));
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    let mut id = None;
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
        id = b.active.iter().find_map(|(&id, s)| {
            s.effect_context()
                .filter(|c| {
                    c.kind == "big_shield" && c.invocation == crate::cards::Invocation::Effect
                })
                .and_then(|_| s.barrier().map(|_| id))
        });
        if id.is_some() {
            break;
        }
    }
    let id = id.expect("copied dome must exist");
    assert_eq!(b.active[&id].barrier().unwrap().3, 844.);
    for _ in 0..121 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&id].barrier().unwrap().3, 675.);
}
#[test]
fn shadow_healing_channel_survives_origin_control_and_scales_healing() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 2000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["healing_drip".into(); 5];
    cfg.test_card_levels.insert("healing_drip".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    b.active
        .get_mut(&source)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 500.;
    let pos = b.active[&source].unit().unwrap().dynamic.position;
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: pos,
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "healing_drip" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "healing_drip"));
    b.active
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "healing_drip"));
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for tick in 0..540 {
        if tick == 60 {
            b.active
                .get_mut(&source)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(996), 0, Modifier::BlockCast, true);
        }
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&source].unit().unwrap().dynamic.health, 736.);
}
#[test]
fn shadow_healing_channel_uses_its_own_fixed_origin_after_player_moves() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 2000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["healing_drip".into(); 5];
    cfg.test_card_levels.insert("healing_drip".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let ally = enemy(&mut b, Point { x: 80., y: 80. });
    let u = b.active.get_mut(&ally).unwrap().unit_mut().unwrap();
    u.team = Team::A;
    u.dynamic.health = 100.;
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 80., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "healing_drip" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "healing_drip"));
    b.active
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "healing_drip"));
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    for tick in 0..540 {
        if tick == 60 {
            b.active
                .get_mut(&source)
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position = Point { x: 200., y: 80. };
        }
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&ally].unit().unwrap().dynamic.health, 572.);
}
#[test]
fn shadow_poison_scales_each_finished_tick_independently() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["slowing_poison".into(); 5];
    cfg.test_card_levels.insert("slowing_poison".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "slowing_poison" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    let spider_hp = (ctx.values["spider_hp"] * 0.76).round();
    let spider_damage = (ctx.values["spider_damage"] * 0.76).round();
    b.pending.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "slowing_poison")
    });
    b.active.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "slowing_poison")
    });
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    let mut hp = 100_000.;
    let mut hits = Vec::new();
    let mut child_values_checked = false;
    for _ in 0..900 {
        b.advance(vec![], 1. / 60.);
        for state in b.active.values() {
            if let Some(c) = state.effect_context().filter(|c| {
                c.kind == "slowing_poison" && c.invocation == crate::cards::Invocation::Effect
            }) {
                assert_eq!(c.values["spider_hp"], spider_hp);
                assert_eq!(c.values["spider_damage"], spider_damage);
                child_values_checked = true;
            }
        }
        let next = b.active[&StateId(2)].unit().unwrap().dynamic.health;
        if next < hp {
            hits.push(hp - next);
            hp = next;
        }
    }
    let original = [
        35., 39., 42., 46., 49., 53., 56., 60., 63., 67., 70., 74., 77., 81.,
    ];
    let expected: Vec<_> = original
        .into_iter()
        .map(|v: f64| (v * 0.76).round())
        .collect();
    assert_eq!(hits, expected);
    assert!(child_values_checked);
}
#[test]
fn shadow_poison_kills_spawn_scaled_spiders_and_scaled_death_poison() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["slowing_poison".into(); 5];
    cfg.test_card_levels.insert("slowing_poison".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 190., y: 150. };
    let center = Point { x: 140., y: 80. };
    let victim = enemy(&mut b, center);
    b.active
        .get_mut(&victim)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 20.;
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: center,
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "slowing_poison" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "slowing_poison")
    });
    b.active.retain(|_, s| {
        !s.effect_context()
            .is_some_and(|c| c.kind == "slowing_poison")
    });
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    let mut child = None;
    for _ in 0..240 {
        b.advance(vec![], 1. / 60.);
        child = b
            .active
            .iter()
            .find_map(|(&id, s)| (s.unit_visual_name() == Some("剧毒蜘蛛")).then_some(id));
        if child.is_some() {
            break;
        }
    }
    assert!(!b.active.contains_key(&victim));
    let child = child.expect("copy must generate first spider");
    let unit = b.active.get_mut(&child).unwrap().unit_mut().unwrap();
    assert_eq!((unit.base.max_health, unit.base.attack_damage), (192., 48.));
    unit.modifiers
        .register(StateId(998), 0, Modifier::BlockMove, false);
    unit.modifiers
        .register(StateId(998), 1, Modifier::BlockAttack, false);
    for _ in 0..800 {
        b.advance(vec![], 1. / 60.);
    }
    let position = b.active[&child].unit().unwrap().dynamic.position;
    let second = enemy(&mut b, position);
    b.active
        .get_mut(&second)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 20.;
    b.active
        .get_mut(&child)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    let mut grandchild = None;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        grandchild = b
            .active
            .iter()
            .find_map(|(&id, s)| (s.unit_visual_name() == Some("剧毒小蜘蛛")).then_some(id));
        if grandchild.is_some() {
            break;
        }
    }
    assert!(!b.active.contains_key(&second));
    let grandchild = grandchild.expect("scaled death poison must generate second spider");
    let unit = b.active[&grandchild].unit().unwrap();
    assert_eq!((unit.base.max_health, unit.base.attack_damage), (192., 48.));
}
#[test]
fn shadow_nest_keeps_eight_hatches_and_scales_its_offspring() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.mana_initial = 10.;
    cfg.test_deck = vec!["spider_maker".into(); 5];
    cfg.test_card_levels.insert("spider_maker".into(), 18);
    let mut b = Battle::new(cfg);
    let source = StateId(1);
    let card = b.active[&source]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 65., y: 80. },
        }],
        1. / 60.,
    );
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "spider_maker" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    b.pending
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "spider_maker"));
    b.active
        .retain(|_, s| !s.effect_context().is_some_and(|c| c.kind == "spider_maker"));
    b.active
        .get_mut(&source)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .casting = None;
    b.enqueue(Box::new(
        crate::cards::card_order_strengthener::Shadow::new(ctx, 0.3, 0.76).unwrap(),
    ));
    let mut nest = None;
    for _ in 0..100 {
        b.advance(vec![], 1. / 60.);
        nest = b.active.iter().find_map(|(&id, s)| {
            (s.unit().is_some()
                && s.effect_context().is_some_and(|c| {
                    c.kind == "spider_maker" && c.invocation == crate::cards::Invocation::Effect
                }))
            .then_some(id)
        });
        if nest.is_some() {
            break;
        }
    }
    let nest = nest.expect("copied nest");
    assert_eq!(b.active[&nest].unit().unwrap().base.max_health, 350.);
    let mut seen = BTreeSet::new();
    for index in 0..8 {
        let mut spider = None;
        for _ in 0..240 {
            b.advance(vec![], 1. / 60.);
            spider = b.active.iter().find_map(|(&id, s)| {
                (s.unit_visual_name() == Some("巢穴蜘蛛") && !seen.contains(&id)).then_some(id)
            });
            if spider.is_some() {
                break;
            }
        }
        let spider = spider.expect("each copied nest hatch must occur");
        seen.insert(spider);
        let u = b.active[&spider].unit().unwrap();
        assert_eq!((u.base.max_health, u.base.attack_damage), (192., 48.));
        if index < 7 {
            b.active
                .get_mut(&spider)
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .health = 0.;
        }
    }
    assert_eq!(seen.len(), 8);
}
