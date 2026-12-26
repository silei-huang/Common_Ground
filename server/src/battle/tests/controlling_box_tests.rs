use super::*;
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    cfg.mana_regen_interval = 1e12;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 20.), (2, 120.)] {
        battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    battle
}
fn cast(b: &mut Battle, target: Point) {
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "controlling_box".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card_id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id,
            target,
        }],
        1. / 60.,
    );
}
fn gift(b: &Battle) -> Option<StateId> {
    b.active
        .iter()
        .find_map(|(&id, s)| (s.unit_visual_name() == Some("礼物盒")).then_some(id))
}
struct DamageBox(StateId);
impl State for DamageBox {
    fn grade(&self) -> Grade {
        Grade(3)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.0,
                operation: Modification::Damage {
                    amount: 1000.,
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
#[test]
fn gift_box_ground_timeout_has_real_travel_and_area_damage() {
    let mut b = setup();
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b, Point { x: 80., y: 80. });
    for _ in 0..20 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(gift(&b).is_none(), "box is still travelling at 90 units/s");
    for _ in 0..50 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&gift(&b).expect("landed box")]
            .unit()
            .unwrap()
            .dynamic
            .health,
        389.
    );
    // Enter only after pickup has been excluded, immediately before natural explosion.
    for _ in 0..450 {
        b.advance(vec![], 1. / 60.);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 100., y: 80. };
    // Control immunity makes this a blast target without picking up the box.
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::ControlImmune, false);
    for _ in 0..45 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(gift(&b).is_none());
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        before - 376.
    );
}
#[test]
fn gift_box_destroying_box_releases_only_its_control_and_stops_pull() {
    let mut b = setup();
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b, Point { x: 120., y: 80. });
    for _ in 0..100 {
        b.advance(vec![], 1. / 60.);
    }
    let id = gift(&b).expect("landed and attached gift");
    assert!(b.active[&StateId(2)].unit().unwrap().effective().block_cast);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, true);
    b.enqueue(Box::new(DamageBox(id)));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(gift(&b).is_none());
    let unit = b.active[&StateId(2)].unit().unwrap();
    assert!(!unit.effective().block_cast);
    assert!(unit.effective().block_attack, "unrelated control remains");
    let pos = unit.dynamic.position;
    for _ in 0..240 {
        b.advance(vec![], 1. / 60.);
    }
    let unit = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(unit.dynamic.position, pos, "dependent pull stops with box");
    assert_eq!(
        unit.dynamic.health, before,
        "destroyed box does not explode"
    );
}
#[test]
fn gift_box_unwraps_then_explodes_and_unlocks() {
    let mut b = setup();
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b, Point { x: 120., y: 80. });
    let mut saw_lock = false;
    for _ in 0..500 {
        b.advance(vec![], 1. / 60.);
        saw_lock |= b.active[&StateId(2)].unit().unwrap().effective().block_cast;
    }
    assert!(saw_lock);
    assert!(gift(&b).is_none());
    let unit = b.active[&StateId(2)].unit().unwrap();
    assert!(!unit.effective().block_cast);
    assert_eq!(unit.dynamic.health, before - 376.);
}
#[test]
fn gift_box_random_layer_counts_use_configured_unwrap_durations() {
    let mut observed = BTreeSet::new();
    for seed in 0..12 {
        let mut b = setup();
        b.config.battle_seed = Some(seed);
        cast(&mut b, Point { x: 120., y: 80. });
        let mut start = None;
        let mut duration = None;
        for tick in 0..450 {
            b.advance(vec![], 1. / 60.);
            let locked = b.active[&StateId(2)].unit().unwrap().effective().block_cast;
            if locked && start.is_none() {
                start = Some(tick);
            }
            if !locked && start.is_some() {
                duration = Some((tick - start.unwrap()) as f64 / 60.);
                break;
            }
        }
        let actual = duration.expect("unwrap must finish");
        let expected = [2., 2.8, 3.6, 4.1]
            .into_iter()
            .find(|d| (actual - d).abs() < 0.04)
            .expect("duration must equal a configured 2–5 layer sum");
        observed.insert((expected * 10.) as u32);
    }
    assert!(
        observed.len() >= 2,
        "different battle seeds must exercise different layer counts"
    );
}
#[test]
fn gift_box_duo_picks_only_nearest_enemy_wizard() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let loadout = PlayerLoadout {
        cards: [
            "controlling_box",
            "disarming",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ]
        .into_iter()
        .map(|kind| LoadoutCard {
            kind: kind.into(),
            level: 18,
        })
        .collect(),
        companions: vec![],
        echo: None,
    };
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, point) in [
        (1, Point { x: 20., y: 80. }),
        (2, Point { x: 120., y: 80. }),
        (3, Point { x: 20., y: 160. }),
        (4, Point { x: 120., y: 96. }),
    ] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = point;
    }
    cast(&mut b, Point { x: 120., y: 80. });
    for _ in 0..85 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active[&StateId(2)].unit().unwrap().effective().block_cast);
    assert!(!b.active[&StateId(4)].unit().unwrap().effective().block_cast);
}
#[test]
fn gift_box_auto_cast_and_level_values_use_authoritative_definition() {
    let mut b = setup();
    let definition = &b.config.card_definitions["controlling_box"];
    assert_eq!(definition.effect_level_values(16).unwrap()["max_hp"], 340.);
    assert_eq!(definition.effect_level_values(16).unwrap()["damage"], 328.);
    assert_eq!(definition.effect_level_values(18).unwrap()["max_hp"], 389.);
    assert_eq!(definition.effect_level_values(18).unwrap()["damage"], 376.);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "controlling_box".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::AutoCard {
            player: 1,
            card_id: id,
        }],
        1. / 60.,
    );
    assert!(b.events.iter().any(|e| matches!(&e.event, crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "controlling_box" && c.target == Point { x:120., y:80. })));
    for _ in 0..100 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(gift(&b).is_some());
    assert!(b.active[&StateId(2)].unit().unwrap().effective().block_cast);
}
