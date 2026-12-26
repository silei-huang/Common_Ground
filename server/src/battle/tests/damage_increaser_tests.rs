use super::*;
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    cfg.mana_regen_interval = 1e12;
    cfg.test_companions = vec!["damage_increaser".into()];
    cfg.test_card_levels.insert("damage_increaser".into(), 18);
    let mut b = Battle::new(cfg);
    for (id, point) in [
        (1, Point { x: 20., y: 80. }),
        (2, Point { x: 120., y: 80. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = point;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    b
}
fn summon(b: &mut Battle) {
    let card_id = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .companions[0]
        .id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id,
            target: Point { x: 40., y: 80. },
        }],
        1. / 60.,
    );
}
fn actor(b: &Battle) -> StateId {
    *b.active
        .iter()
        .find(|(_, s)| {
            s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|c| c.effect_id == "damage_increaser" && c.owner == 1)
        })
        .expect("DamageIncreaser actor")
        .0
}
fn play(b: &mut Battle) {
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "test_instant".into();
    p.data.deck[0].cost = 0.;
    p.data.mana = 30.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 20., y: 80. },
        }],
        1. / 60.,
    );
    assert!(b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::PlayerCardAccepted(c,_) if c.instance_id==Some(card_id))));
}
struct Hit(StateId, f64);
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
                    source: Some(StateId(1)),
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
fn damage_increaser_entry_applies_own_vulnerability_and_cap() {
    let mut b = setup();
    summon(&mut b);
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let id = actor(&b);
    let u = b.active[&id].unit().unwrap();
    assert_eq!(u.base.max_health, 758.);
    assert_eq!(u.base.attack_damage, 50.);
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active[&StateId(2)]
        .unit()
        .unwrap()
        .modifiers
        .has_breakable_vulnerability_group("bouncing_control"));
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.enqueue(Box::new(Hit(StateId(2), 80.)));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        before - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        200.,
        "80 + min(1.5*80,133)"
    );
    play(&mut b);
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active[&StateId(2)]
        .unit()
        .unwrap()
        .modifiers
        .has_breakable_vulnerability_group("bouncing_control"));
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.enqueue(Box::new(Hit(StateId(2), 200.)));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        before - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        333.,
        "200 + capped 133"
    );
}
#[test]
fn damage_increaser_queued_casts_keep_two_second_release_interval_and_summon_multiple_statues() {
    let mut b = setup();
    summon(&mut b);
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    for _ in 0..18 {
        play(&mut b);
    }
    let mut seen = BTreeSet::new();
    let mut launch = Vec::new();
    let mut statues = BTreeSet::new();
    let mut late_enemy = None;
    let mut ninth_hit_late_enemy = false;
    for tick in 0_u32..2500 {
        b.advance(vec![], 1. / 60.);
        for (&id, state) in &b.active {
            if state
                .moving_visual()
                .is_some_and(|(_, _, name)| name == "damage_increaser_bolt")
                && seen.insert(id)
            {
                launch.push(tick);
            }
            if state.unit().is_some()
                && state
                    .effect_context()
                    .is_some_and(|c| c.effect_id == "damage_increaser_statue")
            {
                statues.insert(id);
            }
        }
        if launch.len() >= 8 && late_enemy.is_none() {
            late_enemy = Some(b.insert_initial(Box::new(Dummy(Unit {
                base: BaseAttributes {
                    max_health: 1e6,
                    move_speed: 0.,
                    attack_speed: 1.,
                    attack_damage: 0.,
                    attack_range: 0.,
                },
                dynamic: UnitDynamic {
                    position: Point { x: 155., y: 120. },
                    facing: 0.,
                    health: 1e6,
                },
                modifiers: Modifiers::default(),
                team: Team::B,
                kind: UnitKind::Animal,
                height: Height::Ground,
                hit_radius: 5.,
            }))));
        }
        if !statues.is_empty() {
            if let Some(enemy) = late_enemy
                .and_then(|id| b.active.get(&id))
                .and_then(|s| s.unit())
            {
                ninth_hit_late_enemy |= enemy
                    .modifiers
                    .has_breakable_vulnerability_group("bouncing_control");
            }
        }
    }
    assert!(
        launch.len() >= 16,
        "all ordinary queued casts must launch: {launch:?}"
    );
    for pair in launch.windows(2).take(7) {
        assert!(
            (pair[1] - pair[0]).abs_diff(120) <= 2,
            "two-second release interval: {launch:?}"
        );
    }
    assert_eq!(
        statues.len(),
        2,
        "each ninth cast produces an independent statue"
    );
    assert!(
        ninth_hit_late_enemy,
        "ninth cast must transform all eligible enemies, not only summon a statue"
    );
    for id in statues {
        let u = b.active[&id].unit().unwrap();
        assert_eq!(u.base.max_health, 1073.);
        assert_eq!(u.base.attack_damage, 126.);
    }
}
#[test]
fn damage_increaser_statue_anchors_and_high_level_extrapolation() {
    let config = BattleConfig::default();
    let d = &config.card_definitions["damage_increaser"];
    for (level, hp, damage) in [
        (9, 583., 68.),
        (11, 668., 78.),
        (14, 819., 96.),
        (18, 1073., 126.),
    ] {
        let v = d.effect_level_values(level).unwrap();
        assert_eq!((v["statue_hp"], v["statue_damage"]), (hp, damage));
    }
    let v = d.effect_level_values(22).unwrap();
    assert_eq!(v["statue_hp"], (1314_f64 * 1.07).round());
    assert_eq!(v["statue_damage"], (154_f64 * 1.07).round());
}
#[test]
fn damage_increaser_entry_excludes_enemy_companions() {
    let mut b = setup();
    let dummy = b.insert_initial(Box::new(Dummy(Unit {
        base: BaseAttributes {
            max_health: 500.,
            move_speed: 0.,
            attack_speed: 1.,
            attack_damage: 0.,
            attack_range: 0.,
        },
        dynamic: UnitDynamic {
            position: Point { x: 130., y: 110. },
            facing: 0.,
            health: 500.,
        },
        modifiers: Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Companion,
        height: Height::Ground,
        hit_radius: 5.,
    })));
    summon(&mut b);
    for _ in 0..65 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active[&StateId(2)]
        .unit()
        .unwrap()
        .modifiers
        .has_breakable_vulnerability_group("bouncing_control"));
    assert!(!b.active[&dummy]
        .unit()
        .unwrap()
        .modifiers
        .has_breakable_vulnerability_group("bouncing_control"));
}
#[test]
fn damage_increaser_action_lock_stops_motion_and_no_target_does_not_count() {
    let mut b = setup();
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(998), 0, Modifier::Invisible, false);
    summon(&mut b);
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let id = actor(&b);
    for _ in 0..9 {
        play(&mut b);
    }
    let mut initial = None;
    let mut locked_ticks = 0;
    for _ in 0..500 {
        b.advance(vec![], 1. / 60.);
        if b.active.values().any(|s| s.action_lock_owner() == Some(id)) {
            let pos = b.active[&id].unit().unwrap().dynamic.position;
            if let Some(previous) = initial {
                assert_eq!(pos, previous);
            } else {
                initial = Some(pos);
            }
            locked_ticks += 1;
        } else {
            initial = None;
        }
    }
    assert!(locked_ticks >= 30);
    assert!(!b.active.values().any(|s| s
        .effect_context()
        .is_some_and(|c| c.effect_id == "damage_increaser_statue")));
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(998));
    play(&mut b);
    let mut saw_bolt = false;
    for _ in 0..130 {
        b.advance(vec![], 1. / 60.);
        saw_bolt |= b.active.values().any(|s| {
            s.moving_visual()
                .is_some_and(|(_, _, name)| name == "damage_increaser_bolt")
        });
    }
    assert!(
        saw_bolt,
        "failed no-target attempts must not advance the statue counter"
    );
}
