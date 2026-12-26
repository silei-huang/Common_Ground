use super::*;
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.test_companions = vec!["three_fighters".into()];
    cfg.test_card_levels.insert("three_fighters".into(), 18);
    let mut b = Battle::new(cfg);
    for (id, point) in [
        (1, Point { x: 20., y: 80. }),
        (2, Point { x: 160., y: 130. }),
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
fn cast(b: &mut Battle, target: Point) {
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
            target,
        }],
        1. / 60.,
    );
}
fn members(b: &Battle) -> Vec<StateId> {
    b.active
        .iter()
        .filter_map(|(&id, s)| s.shared_health_group().map(|_| id))
        .collect()
}
struct Operations(Vec<TargetOperation>);
impl State for Operations {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        let operations = self
            .0
            .iter()
            .map(|op| TargetOperation {
                target: op.target,
                operation: match op.operation {
                    Modification::Damage { amount, source } => {
                        Modification::Damage { amount, source }
                    }
                    Modification::Heal { amount, source } => Modification::Heal { amount, source },
                    _ => unreachable!(),
                },
            })
            .collect();
        Outcome {
            finish: true,
            operations,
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
fn three_fighters_formation_and_shared_health_commit_each_hit() {
    let mut b = setup();
    cast(&mut b, Point { x: 60., y: 80. });
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let ids = members(&b);
    assert_eq!(ids.len(), 3);
    let mut positions: Vec<_> = ids
        .iter()
        .map(|id| b.active[id].unit().unwrap().dynamic.position)
        .collect();
    positions.sort_by(|a, b| a.y.total_cmp(&b.y));
    assert!(positions.contains(&Point { x: 60., y: 80. }));
    assert!(positions.contains(&Point { x: 75., y: 65. }));
    assert!(positions.contains(&Point { x: 75., y: 95. }));
    assert!(ids
        .iter()
        .all(|id| b.active[id].unit().unwrap().dynamic.health == 2828.));
    b.enqueue(Box::new(Operations(vec![
        TargetOperation {
            target: ids[0],
            operation: Modification::Damage {
                amount: 100.,
                source: None,
            },
        },
        TargetOperation {
            target: ids[1],
            operation: Modification::Damage {
                amount: 200.,
                source: None,
            },
        },
        TargetOperation {
            target: ids[2],
            operation: Modification::Heal {
                amount: 50.,
                source: None,
            },
        },
    ])));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(ids
        .iter()
        .all(|id| b.active[id].unit().unwrap().dynamic.health == 2578.));
    b.enqueue(Box::new(Operations(vec![TargetOperation {
        target: ids[1],
        operation: Modification::Damage {
            amount: 3000.,
            source: None,
        },
    }])));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(
        ids.iter().all(|id| !b.active.contains_key(id)),
        "shared death removes all members"
    );
}
#[test]
fn three_fighters_opponent_half_is_clipped_to_own_boundary() {
    let mut b = setup();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 90., y: 80. };
    cast(&mut b, Point { x: 140., y: 80. });
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let ids = members(&b);
    assert_eq!(ids.len(), 3);
    let leader = ids
        .iter()
        .find(|id| b.active[id].effect_context().unwrap().effect_id == "three_fighters_leader")
        .unwrap();
    assert_eq!(
        b.active[leader].unit().unwrap().dynamic.position.x,
        b.config.width / 2.
    );
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .companions
            .len(),
        0
    );
}
#[test]
fn three_fighters_member_attack_configuration_is_independent() {
    let mut b = setup();
    cast(&mut b, Point { x: 60., y: 80. });
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let ids = members(&b);
    assert_eq!(ids.len(), 3);
    let leader = ids
        .iter()
        .find(|id| b.active[id].effect_context().unwrap().effect_id == "three_fighters_leader")
        .unwrap();
    let u = b.active[leader].unit().unwrap();
    assert_eq!(u.base.move_speed, 10.);
    assert_eq!(u.base.attack_range, 40.);
    assert_eq!(u.base.attack_damage, 75.);
    for id in ids.iter().filter(|id| **id != *leader) {
        let u = b.active[id].unit().unwrap();
        assert_eq!(u.base.move_speed, 25.);
        assert_eq!(u.base.attack_range, 10.);
        assert_eq!(u.hit_radius, 8.);
    }
}
#[test]
fn three_fighters_actual_projectiles_preserve_attack_period_and_interception() {
    for speed in [1., 1.4] {
        let mut b = setup();
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 90., y: 80. };
        cast(&mut b, Point { x: 60., y: 80. });
        for _ in 0..4 {
            b.advance(vec![], 1. / 60.);
        }
        let ids = members(&b);
        for id in &ids {
            let u = b.active.get_mut(id).unwrap().unit_mut().unwrap();
            u.modifiers
                .register(StateId(998), 0, Modifier::BlockMove, false);
            u.modifiers
                .register(StateId(998), 1, Modifier::AttackSpeed(speed), false);
        }
        let mut seen = BTreeSet::new();
        let mut times: BTreeMap<StateId, Vec<u64>> = BTreeMap::new();
        for tick in 0..450 {
            b.advance(vec![], 1. / 60.);
            for (&id, s) in &b.active {
                let Some(shot) = s.as_any().downcast_ref::<crate::projectile::Projectile>() else {
                    continue;
                };
                let Some(source) = shot.source.filter(|id| ids.contains(id)) else {
                    continue;
                };
                if !seen.insert(id) {
                    continue;
                }
                assert!(matches!(
                    shot.movement,
                    crate::projectile::Movement::Tracking(StateId(2))
                ));
                let leader =
                    b.active[&source].effect_context().unwrap().effect_id == "three_fighters_leader";
                assert_eq!(
                    shot.interception,
                    if leader {
                        crate::projectile::Interception::NormalAttack
                    } else {
                        crate::projectile::Interception::None
                    }
                );
                times.entry(source).or_default().push(tick);
            }
        }
        for id in ids {
            let shots = times.get(&id).expect("each member attacks");
            assert!(shots.len() >= 2);
            let fixed = if b.active[&id].effect_context().unwrap().effect_id == "three_fighters_leader" {
                0.1
            } else {
                0.2
            };
            let expected = (fixed + 1.9 / speed) * 60.;
            assert!(
                ((shots[1] - shots[0]) as f64 - expected).abs() <= 2.,
                "speed={speed}, shot ticks={shots:?}"
            );
        }
    }
}
#[test]
fn three_fighters_real_output_trio_activates_red_echo() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    let loadout = PlayerLoadout {
        cards: [
            "disarming",
            "small_shield",
            "troll",
            "spell_copy",
            "circling_birds",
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
        companions: ["three_fighters", "ball_striker", "twin_fighters"]
            .into_iter()
            .map(|kind| LoadoutCard {
                kind: kind.into(),
                level: 18,
            })
            .collect(),
        echo: Some("three_colored".into()),
    };
    let mut b = Battle::with_loadouts(cfg, [loadout.clone(), loadout]).unwrap();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    assert!(p.data.red_synergy);
    p.data.companion_elapsed = p.data.companion_duration;
    let target = Point {
        x: p.unit.dynamic.position.x + 10.,
        y: p.unit.dynamic.position.y,
    };
    cast(&mut b, target);
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(p.data.red_pending);
    assert_eq!(p.data.companion_duration, 46.);
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(members(&b).len(), 3);
}
#[test]
fn three_fighters_two_owners_have_independent_pools() {
    let mut b = setup();
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let card2 = p.data.companions[0].id;
    let card1 = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .companions[0]
        .id;
    b.advance_inputs(
        vec![
            Input::Companion {
                player: 1,
                card_id: card1,
                target: Point { x: 60., y: 80. },
            },
            Input::Companion {
                player: 2,
                card_id: card2,
                target: Point { x: 130., y: 130. },
            },
        ],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let own: Vec<_> = members(&b)
        .into_iter()
        .filter(|id| b.active[id].effect_context().unwrap().owner == 1)
        .collect();
    let other: Vec<_> = members(&b)
        .into_iter()
        .filter(|id| b.active[id].effect_context().unwrap().owner == 2)
        .collect();
    assert_eq!((own.len(), other.len()), (3, 3));
    b.enqueue(Box::new(Operations(vec![TargetOperation {
        target: own[1],
        operation: Modification::Damage {
            amount: 100.,
            source: None,
        },
    }])));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(own
        .iter()
        .all(|id| b.active[id].unit().unwrap().dynamic.health == 2728.));
    assert!(other
        .iter()
        .all(|id| b.active[id].unit().unwrap().dynamic.health == 2828.));
}
#[test]
fn three_fighters_only_leader_targets_air() {
    let mut b = setup();
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.dynamic.position = Point { x: 90., y: 80. };
    enemy.height = Height::Air;
    cast(&mut b, Point { x: 60., y: 80. });
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    let ids = members(&b);
    let mut sources = BTreeSet::new();
    for _ in 0..260 {
        b.advance(vec![], 1. / 60.);
        for state in b.active.values() {
            if let Some(shot) = state
                .as_any()
                .downcast_ref::<crate::projectile::Projectile>()
            {
                if let Some(source) = shot.source.filter(|id| ids.contains(id)) {
                    sources.insert(source);
                }
            }
        }
    }
    assert_eq!(sources.len(), 1);
    assert_eq!(
        b.active[&sources.into_iter().next().unwrap()]
            .effect_context()
            .unwrap()
            .effect_id,
        "three_fighters_leader"
    );
}
