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
fn dummy(b: &mut Battle, team: Team, kind: UnitKind, position: Point) -> StateId {
    b.insert_initial(Box::new(Dummy(Unit {
        base: BaseAttributes {
            max_health: 100.,
            move_speed: 0.,
            attack_speed: 1.,
            attack_damage: 0.,
            attack_range: 0.,
        },
        dynamic: UnitDynamic {
            position,
            facing: 0.,
            health: 100.,
        },
        modifiers: Modifiers::default(),
        team,
        kind,
        height: Height::Ground,
        hit_radius: 5.,
    })))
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
            level: 16,
        })
        .collect(),
        companions: ["resource_painter", "spell_copier", "ball_striker"]
            .into_iter()
            .map(|kind| LoadoutCard {
                kind: kind.into(),
                level: 16,
            })
            .collect(),
        echo: echo.map(str::to_owned),
    }
}
fn setup() -> Battle {
    setup_seed(42)
}
fn setup_seed(seed: u64) -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    cfg.battle_seed = Some(seed);
    let mut b = Battle::with_loadouts(cfg, [loadout(Some("dark_caster_commander")), loadout(None)])
        .unwrap();
    for (id, pos) in [
        (1, Point { x: 100., y: 80. }),
        (2, Point { x: 190., y: 150. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = pos;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b
}
fn ticks(b: &mut Battle, n: usize) {
    for _ in 0..n {
        b.advance(vec![], 1. / 60.);
    }
}
struct Hits {
    source: StateId,
    target: StateId,
    count: usize,
}
impl State for Hits {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: (0..self.count)
                .map(|_| TargetOperation {
                    target: self.target,
                    operation: Modification::Damage {
                        amount: 1.,
                        source: Some(self.source),
                    },
                })
                .collect(),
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
fn hit(b: &mut Battle, n: usize) {
    b.enqueue(Box::new(Hits {
        source: StateId(1),
        target: StateId(2),
        count: n,
    }));
    ticks(b, 3);
}
fn value(b: &Battle) -> f64 {
    b.snapshot()
        .for_player(1)
        .private
        .unwrap()
        .dark_caster_commander_corruption
        .unwrap()
}
fn eaters(b: &Battle) -> Vec<StateId> {
    b.active
        .iter()
        .filter_map(|(&id, s)| {
            (s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|c| c.effect_id == "dark_caster" && c.owner == 1))
            .then_some(id)
        })
        .collect()
}
#[test]
fn dark_caster_commander_damage_events_trigger_batch_and_forbid_charge_during_decay() {
    let mut b = setup();
    hit(&mut b, 30);
    assert_eq!(value(&b), 120.);
    assert!(eaters(&b).is_empty());
    hit(&mut b, 1);
    assert!(value(&b) > 123.);
    let peak = value(&b);
    hit(&mut b, 10);
    assert!(value(&b) < peak, "decay must not be recharged");
    ticks(&mut b, 65);
    let ids = eaters(&b);
    assert_eq!(ids.len(), 1);
    let u = b.active[&ids[0]].unit().unwrap();
    assert_eq!((u.base.max_health, u.base.attack_damage), (359., 55.));
    let center = Point { x: 100., y: 80. };
    let r = u.dynamic.position.distance(center);
    assert!((39.9..=65.1).contains(&r), "unclipped ring: {r}");
    ticks(&mut b, 540);
    assert!(value(&b) < 2.);
}
#[test]
fn dark_caster_commander_spawn_randomness_uses_battle_seed() {
    let sample = |seed| {
        let mut b = setup_seed(seed);
        hit(&mut b, 31);
        ticks(&mut b, 65);
        b.active[&eaters(&b)[0]].unit().unwrap().dynamic.position
    };
    assert_eq!(sample(42), sample(42));
    assert_ne!(sample(42), sample(43));
}
#[test]
fn dark_caster_commander_batches_one_two_three_and_wait_at_capacity() {
    let mut b = setup();
    for expected in [1, 3, 6] {
        hit(&mut b, 31);
        ticks(&mut b, 350);
        assert_eq!(eaters(&b).len(), expected);
        ticks(&mut b, 260);
    }
    hit(&mut b, 31);
    ticks(&mut b, 10);
    assert_eq!(eaters(&b).len(), 6);
    assert_eq!(value(&b), 124., "six live eaters keep the full charge");
    let ids = eaters(&b);
    for id in ids.into_iter().take(2) {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .health = 0.;
    }
    ticks(&mut b, 310);
    assert_eq!(
        eaters(&b).len(),
        7,
        "existing four admit whole three-unit batch"
    );
}
#[test]
fn dark_caster_commander_eater_channels_shared_linked_damage_and_restarts_after_cooldown() {
    let mut b = setup();
    hit(&mut b, 31);
    ticks(&mut b, 65);
    let id = eaters(&b)[0];
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 100., y: 80. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 80. };
    let mut channels = BTreeSet::new();
    let mut hits = BTreeSet::new();
    for _ in 0..1900 {
        b.advance(vec![], 1. / 60.);
        for (&state_id, s) in &b.active {
            if s.effect_context()
                .is_some_and(|c| c.effect_id == "linked_damage" && c.source == id)
            {
                channels.insert(state_id);
            }
        }
        for event in &b.events {
            if matches!(&event.event,crate::cards::CardEvent::DamageResolved{source:Some(source),target:StateId(2),before,after,..} if *source==id && (before-after-22.).abs()<1e-9)
            {
                hits.insert(event.tick);
            }
        }
    }
    assert!(
        channels.len() >= 2,
        "independent channel must restart after cooldown"
    );
    assert!(!hits.is_empty(), "level 16 first wizard pulse is 22");
}
#[test]
fn dark_caster_commander_eater_selects_highest_hp_not_nearest() {
    let mut b = setup();
    hit(&mut b, 31);
    ticks(&mut b, 65);
    let eater = eaters(&b)[0];
    b.active
        .get_mut(&eater)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 100., y: 80. };
    let player = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    player.dynamic.position = Point { x: 115., y: 80. };
    player.dynamic.health = 40.;
    let farther = dummy(&mut b, Team::B, UnitKind::Animal, Point { x: 155., y: 80. });
    ticks(&mut b, 70);
    assert!(
        b.active.values().any(|s| s
            .effect_context()
            .is_some_and(|c| c.effect_id == "linked_damage"
                && c.source == eater
                && c.target_unit == Some(farther))),
        "the farther enemy with 100 HP must win over the 40 HP nearby wizard"
    );
}
#[test]
fn dark_caster_commander_interrupt_starts_cooldown_and_does_not_restart_immediately() {
    let mut b = setup();
    hit(&mut b, 31);
    ticks(&mut b, 65);
    let eater = eaters(&b)[0];
    b.active
        .get_mut(&eater)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 100., y: 80. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 80. };
    ticks(&mut b, 70);
    let active = |b: &Battle| {
        b.active.values().any(|s| {
            s.effect_context()
                .is_some_and(|c| c.effect_id == "linked_damage" && c.source == eater)
        })
    };
    assert!(active(&b));
    b.active
        .get_mut(&eater)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(997), 1, Modifier::BlockCast, true);
    ticks(&mut b, 4);
    assert!(!active(&b), "control must interrupt the channel");
    b.active
        .get_mut(&eater)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(997));
    ticks(&mut b, 600);
    assert!(
        !active(&b),
        "interruption must still start the 20-second cooldown"
    );
    ticks(&mut b, 650);
    assert!(
        active(&b),
        "a living eater may resume after its own cooldown"
    );
}
#[test]
fn dark_caster_commander_eater_basic_attack_uses_shared_speed_lifecycle() {
    for speed in [1., 1.4] {
        let mut b = setup();
        hit(&mut b, 31);
        ticks(&mut b, 65);
        let eater = eaters(&b)[0];
        let unit = b.active.get_mut(&eater).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x: 100., y: 80. };
        unit.modifiers
            .register(StateId(996), 0, Modifier::BlockCast, false);
        unit.modifiers
            .register(StateId(996), 1, Modifier::BlockMove, false);
        unit.modifiers
            .register(StateId(996), 2, Modifier::AttackSpeed(speed), false);
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 150., y: 80. };
        let mut hits = BTreeSet::new();
        for _ in 0..450 {
            b.advance(vec![], 1. / 60.);
            for event in &b.events {
                if matches!(&event.event, crate::cards::CardEvent::DamageResolved { source: Some(source), target: StateId(2), before, after, .. } if *source == eater && (before-after-55.).abs()<1e-9)
                {
                    hits.insert(event.tick);
                }
            }
        }
        let hits: Vec<_> = hits.into_iter().collect();
        assert!(hits.len() >= 2, "speed={speed}: {hits:?}");
        let expected = (0.1 + 2.1 / speed) * 60.;
        assert!(
            ((hits[1] - hits[0]) as f64 - expected).abs() <= 2.,
            "speed={speed}: {hits:?}"
        );
    }
}
#[test]
fn dark_caster_commander_counts_shielded_enemy_hits_but_not_friendly_hits() {
    let mut b = setup();
    let animal = dummy(&mut b, Team::B, UnitKind::Animal, Point { x: 150., y: 80. });
    let clone = dummy(&mut b, Team::B, UnitKind::Clone, Point { x: 150., y: 110. });
    let ally = dummy(&mut b, Team::A, UnitKind::Animal, Point { x: 70., y: 80. });
    for target in [animal, clone, ally] {
        b.enqueue(Box::new(Hits {
            source: StateId(1),
            target,
            count: 1,
        }));
    }
    ticks(&mut b, 3);
    assert_eq!(
        value(&b),
        5.,
        "one animal and one clone, friendly damage ignored"
    );
    b.active
        .get_mut(&animal)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .grant_shield(StateId(998), 100.);
    b.enqueue(Box::new(Hits {
        source: StateId(1),
        target: animal,
        count: 1,
    }));
    ticks(&mut b, 3);
    assert_eq!(
        value(&b),
        6.,
        "a hit absorbed by the target's own shield still counts"
    );
}
#[test]
fn dark_caster_commander_two_owners_count_independently_in_the_same_tick() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.player_max_health = 100_000.;
    let mut b = Battle::with_loadouts(
        cfg,
        [
            loadout(Some("dark_caster_commander")),
            loadout(Some("dark_caster_commander")),
        ],
    )
    .unwrap();
    b.enqueue(Box::new(Hits {
        source: StateId(1),
        target: StateId(2),
        count: 10,
    }));
    b.enqueue(Box::new(Hits {
        source: StateId(2),
        target: StateId(1),
        count: 4,
    }));
    ticks(&mut b, 3);
    let snapshot = b.snapshot();
    assert_eq!(
        snapshot.for_player(1).private.unwrap().dark_caster_commander_corruption,
        Some(40.)
    );
    assert_eq!(
        snapshot.for_player(2).private.unwrap().dark_caster_commander_corruption,
        Some(16.)
    );
}
#[test]
fn dark_caster_commander_attribution_survives_projectile_source_removal() {
    let mut b = setup();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let idx = p.data.deck.iter().position(|c| c.kind == "troll").unwrap();
    p.data.deck.swap(0, idx);
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target: Point { x: 100., y: 80. },
        }],
        1. / 60.,
    );
    ticks(&mut b, 4);
    let summon = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|c| c.kind == "troll" && c.owner == 1)
        })
        .unwrap()
        .0;
    let start = b.active[&summon].unit().unwrap().dynamic.position;
    let end = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    let shot = crate::projectile::Projectile::tracking_with_damage(
        &b.config,
        start,
        end,
        StateId(2),
        Team::A,
        Some(summon),
        5.,
        Grade(2),
        5.,
        0.,
    );
    b.enqueue(Box::new(shot));
    b.active.remove(&summon);
    ticks(&mut b, 100);
    assert_eq!(
        value(&b),
        4.,
        "in-flight damage retains the original owning player"
    );
}
