use super::*;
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
fn loadout(echo: Option<&str>) -> PlayerLoadout {
    PlayerLoadout {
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
        .into_iter()
        .map(|kind| LoadoutCard {
            kind: kind.into(),
            level: 18,
        })
        .collect(),
        companions: vec![],
        echo: echo.map(str::to_owned),
    }
}
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    let p = &mut cfg.card_definitions.get_mut("troll").unwrap().parameters;
    p.insert("spawn_windup".into(), 0.);
    p.insert("visible_delay".into(), 0.);
    let mut b =
        Battle::with_loadouts(cfg, [loadout(Some("bond_strengthener")), loadout(None)]).unwrap();
    for (id, point) in [
        (1, Point { x: 20., y: 80. }),
        (2, Point { x: 160., y: 130. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = point;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b
}
fn troll(b: &mut Battle) -> StateId {
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p.data.deck.iter().position(|c| c.kind == "troll").unwrap();
    p.data.deck.swap(0, i);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 50., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let id = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|c| c.kind == "troll" && c.owner == 1)
        })
        .unwrap()
        .0;
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(998), 0, Modifier::BlockMove, false);
    id
}
fn ticks(b: &mut Battle, n: usize) {
    for _ in 0..n {
        b.advance(vec![], 1. / 60.);
    }
}
struct SourceHit {
    source: StateId,
    target: StateId,
}
impl State for SourceHit {
    fn damage_source(&self) -> Option<StateId> {
        Some(self.source)
    }
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.target,
                operation: Modification::Damage {
                    amount: 23.,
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
fn bond_strengthener_damage_layers_match_actual_23_25_27_29_settlement() {
    let mut b = setup();
    let id = troll(&mut b);
    for expected in [23., 25., 27., 29.] {
        if expected != 23. {
            ticks(&mut b, 90);
        }
        let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
        b.enqueue(Box::new(SourceHit {
            source: id,
            target: StateId(2),
        }));
        ticks(&mut b, 2);
        let after = b.active[&StateId(2)].unit().unwrap().dynamic.health;
        assert_eq!(before - after, expected);
    }
}
#[test]
fn bond_strengthener_delayed_non_projectile_damage_retains_source_bonus_after_removal() {
    let mut b = setup();
    let source = troll(&mut b);
    ticks(&mut b, 275);
    assert!(
        (b.active[&source]
            .unit()
            .unwrap()
            .effective()
            .damage_dealt_multiplier
            - 1.27)
            .abs()
            < 1e-9
    );
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.enqueue(Box::new(SourceHit {
        source,
        target: StateId(2),
    }));
    b.active
        .get_mut(&source)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(997), 0, Modifier::DamageDealt(1.1), false);
    b.finish(source);
    ticks(&mut b, 3);
    assert_eq!(
        before - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        32.
    );
}
#[test]
fn bond_strengthener_player_clone_uses_wizard_link_branch() {
    let mut b = setup();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "player_clone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 0.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 35., y: 80. },
        }],
        1. / 60.,
    );
    ticks(&mut b, 5);
    let clone = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.unit().is_some_and(|u| u.kind == UnitKind::Clone)
                && s.effect_context().is_some_and(|c| c.owner == 1)
        })
        .expect("real clone")
        .0;
    b.active
        .get_mut(&clone)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(997), 0, Modifier::BlockAttack, false);
    ticks(&mut b, 275);
    let a = b.active[&StateId(1)].unit().unwrap().effective();
    let c = b.active[&clone].unit().unwrap().effective();
    assert!((a.attack_speed_multiplier - 1.4).abs() < 1e-9);
    assert!((c.attack_speed_multiplier - 1.4).abs() < 1e-9);
    assert!((c.damage_dealt_multiplier - 1.27).abs() < 1e-9);
    b.active
        .get_mut(&clone)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 80. };
    ticks(&mut b, 3);
    assert_eq!(
        b.active[&StateId(1)]
            .unit()
            .unwrap()
            .effective()
            .attack_speed_multiplier,
        1.
    );
    assert_eq!(
        b.active[&clone]
            .unit()
            .unwrap()
            .effective()
            .damage_dealt_multiplier,
        1.
    );
}
#[test]
fn bond_strengthener_summon_layers_full_and_projectile_survives_source() {
    let mut b = setup();
    let id = troll(&mut b);
    ticks(&mut b, 90);
    assert!(
        (b.active[&id]
            .unit()
            .unwrap()
            .effective()
            .damage_dealt_multiplier
            - 1.09)
            .abs()
            < 1e-9
    );
    ticks(&mut b, 180);
    let effect = b.active[&id].unit().unwrap().effective();
    assert!((effect.damage_dealt_multiplier - 1.27).abs() < 1e-9);
    assert!((effect.attack_speed_multiplier - 1.8).abs() < 1e-9);
    assert!((effect.move_speed_multiplier - 1.2).abs() < 1e-9);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 180., y: 20. };
    ticks(&mut b, 120);
    assert!(
        (b.active[&id]
            .unit()
            .unwrap()
            .effective()
            .damage_dealt_multiplier
            - 1.27)
            .abs()
            < 1e-9,
        "full summon remains buffed after disconnect"
    );
    let start = b.active[&id].unit().unwrap().dynamic.position;
    let target = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let shot = crate::projectile::Projectile::tracking_with_damage(
        &b.config,
        start,
        target,
        StateId(2),
        Team::A,
        Some(id),
        5.,
        Grade(2),
        100.,
        0.,
    );
    b.enqueue(Box::new(shot));
    b.active.remove(&id);
    ticks(&mut b, 90);
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        before - 127.,
        "already fired shot retains its source buff"
    );
}
#[test]
fn bond_strengthener_unfinished_summon_decays_then_relinks_with_remaining_layers() {
    let mut b = setup();
    let id = troll(&mut b);
    ticks(&mut b, 95);
    assert!(
        (b.active[&id]
            .unit()
            .unwrap()
            .effective()
            .damage_dealt_multiplier
            - 1.09)
            .abs()
            < 1e-9
    );
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 145., y: 80. };
    ticks(&mut b, 55);
    assert!(
        (b.active[&id]
            .unit()
            .unwrap()
            .effective()
            .damage_dealt_multiplier
            - 1.09)
            .abs()
            < 1e-9
    );
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 20., y: 80. };
    ticks(&mut b, 95);
    assert!(
        (b.active[&id]
            .unit()
            .unwrap()
            .effective()
            .damage_dealt_multiplier
            - 1.18)
            .abs()
            < 1e-9,
        "relink preserves layer and restarts interval"
    );
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 145., y: 80. };
    ticks(&mut b, 95);
    assert!(
        (b.active[&id]
            .unit()
            .unwrap()
            .effective()
            .damage_dealt_multiplier
            - 1.09)
            .abs()
            < 1e-9
    );
    ticks(&mut b, 90);
    assert!(
        (b.active[&id]
            .unit()
            .unwrap()
            .effective()
            .damage_dealt_multiplier
            - 1.)
            .abs()
            < 1e-9
    );
}
#[test]
fn bond_strengthener_duo_wizard_link_boosts_both_then_removes_on_break() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    let mut b = Battle::with_duo_loadouts(
        cfg,
        [
            loadout(Some("bond_strengthener")),
            loadout(None),
            loadout(None),
            loadout(None),
        ],
    )
    .unwrap();
    for (id, p) in [
        (1, Point { x: 20., y: 80. }),
        (2, Point { x: 200., y: 20. }),
        (3, Point { x: 50., y: 80. }),
        (4, Point { x: 200., y: 150. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = p;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    ticks(&mut b, 185);
    assert!(
        (b.active[&StateId(3)]
            .unit()
            .unwrap()
            .effective()
            .damage_dealt_multiplier
            - 1.12)
            .abs()
            < 1e-9
    );
    ticks(&mut b, 90);
    let a = b.active[&StateId(1)].unit().unwrap().effective();
    let other = b.active[&StateId(3)].unit().unwrap().effective();
    assert!((other.damage_dealt_multiplier - 1.18).abs() < 1e-9);
    assert_eq!(a.damage_dealt_multiplier, 1.);
    assert!((a.attack_speed_multiplier - 1.4).abs() < 1e-9);
    assert!((other.attack_speed_multiplier - 1.4).abs() < 1e-9);
    b.active
        .get_mut(&StateId(3))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 130., y: 80. };
    ticks(&mut b, 3);
    for id in [1, 3] {
        let e = b.active[&StateId(id)].unit().unwrap().effective();
        assert_eq!(e.damage_dealt_multiplier, 1.);
        assert_eq!(e.attack_speed_multiplier, 1.);
        assert_eq!(e.move_speed_multiplier, 1.);
    }
}
#[test]
fn bond_strengthener_two_sources_follow_existing_modifier_aggregation() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    let mut b = Battle::with_duo_loadouts(
        cfg,
        [
            loadout(Some("bond_strengthener")),
            loadout(None),
            loadout(Some("bond_strengthener")),
            loadout(None),
        ],
    )
    .unwrap();
    for (id, point) in [
        (1, Point { x: 20., y: 80. }),
        (2, Point { x: 200., y: 20. }),
        (3, Point { x: 50., y: 80. }),
        (4, Point { x: 200., y: 150. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = point;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let target = b.insert_initial(Box::new(Dummy(Unit {
        base: BaseAttributes {
            max_health: 1000.,
            move_speed: 0.,
            attack_speed: 1.,
            attack_damage: 1.,
            attack_range: 0.,
        },
        dynamic: UnitDynamic {
            position: Point { x: 35., y: 80. },
            facing: 0.,
            health: 1000.,
        },
        modifiers: Modifiers::default(),
        team: Team::A,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    })));
    ticks(&mut b, 280);
    let effect = b.active[&target].unit().unwrap().effective();
    assert!((effect.damage_dealt_multiplier - 1.36).abs() < 1e-9);
    assert!((effect.attack_speed_multiplier - 2.6).abs() < 1e-9);
    assert!((effect.move_speed_multiplier - 1.44).abs() < 1e-9);
}
