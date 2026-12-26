use super::*;
struct ClearTrack(StateId);
impl State for ClearTrack {
    fn grade(&self) -> Grade {
        Grade(3)
    }
    fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
        Outcome {
            finish: true,
            operations: vec![TargetOperation {
                target: self.0,
                operation: Modification::Clear,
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
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    cfg.mana_regen_interval = 1e12;
    cfg.card_definitions
        .get_mut("troll")
        .unwrap()
        .parameters
        .insert("spawn_windup".into(), 60.);
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 20.), (2, 120.)] {
        b.active
            .get_mut(&StateId(id))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x, y: 80. };
    }
    b
}
fn cast(b: &mut Battle, player: usize, kind: &str, target: Point) -> u64 {
    let p = b
        .active
        .get_mut(&StateId(player as u64))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = kind.into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = if kind == "multi_ice" { 6. } else { 5. };
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player,
            card_id: id,
            target,
        }],
        1. / 60.,
    );
    id
}
#[test]
fn snowball_first_contact_with_afterimage_triggers_blast() {
    let mut b = setup();
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 180., y: 80. };
    let ghost = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        Point { x: 80., y: 80. },
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        3.5,
    )));
    cast(&mut b, 1, "growing_snowball", Point { x: 180., y: 80. });
    let mut defeats = 0;
    let mut area_center = None;
    for _ in 0..160 {
        b.advance(vec![], 1. / 60.);
        defeats += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(e.event, crate::cards::CardEvent::AuxiliaryTargetDefeated { target, .. } if target == ghost)).count();
        if let Some(center) = b.active.values().find_map(|s| {
            let (position, _, visual) = s.moving_visual()?;
            (visual == "snowball_snowman").then_some(position)
        }) {
            area_center = Some(center);
        }
    }
    assert_eq!(defeats, 1);
    assert!(
        area_center.is_some_and(|center| center.x < 80.),
        "the snowball must explode at its first contact, not continue past the afterimage"
    );
}
#[test]
fn snowball_snowman_clear_removes_area_and_owned_slow() {
    let mut b = setup();
    cast(&mut b, 1, "growing_snowball", Point { x: 120., y: 80. });
    for _ in 0..240 {
        b.advance(vec![], 1. / 60.);
    }
    let snowman = StateId(
        b.snapshot()
            .projectiles
            .iter()
            .find(|p| p.visual == "snowball_snowman")
            .expect("snowman must exist")
            .id,
    );
    assert!(b
        .snapshot()
        .area_visuals
        .iter()
        .any(|a| a.visual == "snow_area"));
    assert!(
        (b.active[&StateId(2)]
            .unit()
            .unwrap()
            .effective()
            .move_speed_multiplier
            - 0.7)
            .abs()
            < 1e-9
    );
    b.enqueue(Box::new(ClearTrack(snowman)));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b
        .snapshot()
        .projectiles
        .iter()
        .any(|p| p.visual == "snowball_snowman"));
    assert!(!b
        .snapshot()
        .area_visuals
        .iter()
        .any(|a| a.visual == "snow_area"));
    assert!(
        (b.active[&StateId(2)]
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
fn multi_ice_does_not_consume_snowball_snowman() {
    let mut b = setup();
    cast(&mut b, 1, "growing_snowball", Point { x: 120., y: 80. });
    for _ in 0..240 {
        b.advance(vec![], 1. / 60.);
    }
    let snowman = b
        .snapshot()
        .projectiles
        .into_iter()
        .find(|p| p.visual == "snowball_snowman")
        .expect("snowball snowman")
        .id;
    cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    let mut maximum_tracks = 0;
    for _ in 0..70 {
        b.advance(vec![], 1. / 60.);
        maximum_tracks = maximum_tracks.max(
            b.snapshot()
                .area_visuals
                .iter()
                .filter(|a| a.visual == "multi_ice")
                .count(),
        );
    }
    assert_eq!(maximum_tracks, 1);
    assert!(b
        .snapshot()
        .projectiles
        .iter()
        .any(|p| p.id == snowman && p.visual == "snowball_snowman"));
}
#[test]
fn multi_ice_track_damages_teleport_afterimage_once() {
    let mut b = setup();
    let ghost = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        Point { x: 80., y: 80. },
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        3.5,
    )));
    cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    let mut defeats = 0;
    let mut marker_seen = false;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        defeats += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(e.event, crate::cards::CardEvent::AuxiliaryTargetDefeated { target, .. } if target == ghost)).count();
        marker_seen |= b.active.values().any(|s| {
            s.moving_visual()
                .is_some_and(|(p, _, v)| v == "multi_ice_marker" && p == Point { x: 80., y: 80. })
        });
        assert!(!b.active.values().any(|s| s
            .as_any()
            .downcast_ref::<crate::movement::ForcedMove>()
            .is_some_and(|m| m.target() == ghost)));
    }
    assert_eq!(defeats, 1);
    assert!(
        !marker_seen,
        "defeating an echo afterimage must not create a marker"
    );
}
#[test]
fn multi_ice_afterimage_does_not_spawn_marker() {
    let mut b = setup();
    let ghost = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        Point { x: 80., y: 80. },
        Team::B,
        StateId(2),
        54.,
        4.,
        350.,
        3.5,
    )));
    cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    let mut defeats = 0;
    let mut marker_seen = false;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        defeats += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(e.event, crate::cards::CardEvent::AuxiliaryTargetDefeated { target, .. } if target == ghost)).count();
        marker_seen |= b.active.values().any(|s| {
            s.moving_visual()
                .is_some_and(|(p, _, v)| v == "multi_ice_marker" && p == Point { x: 80., y: 80. })
        });
        assert!(!b.active.values().any(|s| s
            .as_any()
            .downcast_ref::<crate::movement::ForcedMove>()
            .is_some_and(|m| m.target() == ghost)));
    }
    assert_eq!(defeats, 1);
    assert!(!marker_seen, "afterimages must not create markers");
}
#[test]
fn multi_ice_single_track_delayed_damage_and_bounded_length() {
    let mut b = setup();
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    let mut marker = false;
    for _ in 0..110 {
        b.advance(vec![], 1. / 60.);
        marker |= b
            .snapshot()
            .area_visuals
            .iter()
            .any(|a| a.visual == "multi_ice");
    }
    assert!(marker);
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, hp);
    for _ in 0..25 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        hp - 389.
    );
    let mut b = setup();
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 1., y: 1. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 155., y: 190. };
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b, 1, "multi_ice", Point { x: 155., y: 190. });
    for _ in 0..140 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, hp);
}
#[test]
fn multi_ice_uses_new_caster_position_but_keeps_selected_world_target() {
    let mut b = setup();
    let target = Point { x: 120., y: 80. };
    cast(&mut b, 1, "multi_ice", target);
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    let destination = Point { x: 20., y: 40. };
    b.enqueue(Box::new(crate::movement::InstantMove {
        target: StateId(1),
        destination,
    }));
    let mut line = None;
    for _ in 0..45 {
        b.advance(vec![], 1. / 60.);
        if let Some(a) = b
            .snapshot()
            .area_visuals
            .into_iter()
            .find(|a| a.visual == "multi_ice")
        {
            line = Some((a.center, a.source.unwrap()));
            break;
        }
    }
    let (start, end) = line.expect("track after cast windup");
    assert_eq!(start, destination);
    let d = end - start;
    let t = target - start;
    assert!(
        (d.x * t.y - d.y * t.x).abs() < 1e-7,
        "track aims at the original selected point"
    );
    assert!(
        (b.active[&StateId(1)].unit().unwrap().dynamic.facing + std::f64::consts::FRAC_PI_2).abs()
            < 1e-9,
        "teleport owns the actual facing"
    );
}
#[test]
fn multi_ice_clear_track_before_resolution_prevents_damage() {
    let mut b = setup();
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    for _ in 0..65 {
        b.advance(vec![], 1. / 60.);
    }
    let track = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.effect_context()
                .is_some_and(|c| c.effect_id == "multi_ice")
        })
        .unwrap()
        .0;
    b.enqueue(Box::new(ClearTrack(track)));
    for _ in 0..100 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, hp);
    assert!(!b
        .snapshot()
        .area_visuals
        .iter()
        .any(|a| a.visual == "multi_ice"));
}
#[test]
fn multi_ice_two_players_have_independent_damage_batches() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let loadout = PlayerLoadout {
        cards: [
            "multi_ice",
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "speed_increasing_spell",
        ]
        .iter()
        .map(|kind| LoadoutCard {
            kind: (*kind).into(),
            level: 18,
        })
        .collect(),
        companions: vec![],
        echo: None,
    };
    let mut b = Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
    for (id, pos) in [
        (1, Point { x: 20., y: 80. }),
        (2, Point { x: 100., y: 80. }),
        (3, Point { x: 20., y: 50. }),
        (4, Point { x: 150., y: 150. }),
    ] {
        let u = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        u.dynamic.position = pos;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let mut commands = Vec::new();
    for owner in [1, 3] {
        let p = b
            .active
            .get_mut(&StateId(owner))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        let i = p
            .data
            .deck
            .iter()
            .position(|c| c.kind == "multi_ice")
            .unwrap();
        p.data.deck.swap(0, i);
        commands.push(Input::Cast {
            player: owner as usize,
            card_id: p.data.deck[0].id,
            target: Point { x: 100., y: 80. },
        });
    }
    b.advance_inputs(commands, 1. / 60.);
    for _ in 0..135 {
        b.advance(vec![], 1. / 60.);
    }
    let u = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(u.dynamic.health, hp - 778.);
    assert!(
        !u.effective().block_move,
        "different casts do not create cross-batch overlap freeze"
    );
}
#[test]
fn multi_ice_existing_clone_cooperates_without_extra_payment() {
    let mut b = setup();
    cast(&mut b, 1, "player_clone", Point { x: 35., y: 80. });
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    let clone = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some_and(|u| u.kind == UnitKind::Clone))
        .unwrap()
        .0;
    let unit = b.active.get_mut(&clone).unwrap().unit_mut().unwrap();
    unit.dynamic.position = Point { x: 40., y: 55. };
    unit.modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let mana = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .mana;
    cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    let mut paths = None;
    for _ in 0..135 {
        b.advance(vec![], 1. / 60.);
        let current: Vec<_> = b
            .snapshot()
            .area_visuals
            .into_iter()
            .filter(|a| a.visual == "multi_ice")
            .map(|a| (a.center, a.source.unwrap()))
            .collect();
        if current.len() == 2 {
            paths = Some(current);
        }
    }
    let paths = paths.expect("both independently oriented tracks must be visible");
    let target = Point { x: 120., y: 80. };
    for (start, end) in &paths {
        let d = *end - *start;
        let t = target - *start;
        assert!((d.x * t.y - d.y * t.x).abs() < 1e-7);
    }
    let a = paths[0].1 - paths[0].0;
    let c = paths[1].1 - paths[1].0;
    assert!(
        (a.x * c.y - a.y * c.x).abs() > 1.,
        "tracks from different positions cannot be parallel copies"
    );
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        before - 389. - 366.
    );
    assert!(b.active[&StateId(2)].unit().unwrap().effective().block_move);
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active[&StateId(2)].unit().unwrap().effective().block_move);
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active[&StateId(2)].unit().unwrap().effective().block_move);
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!((p.data.mana - (mana - 6.)).abs() < 1e-8);
}
#[test]
fn multi_ice_does_not_trigger_spell_copier_origin_clone() {
    let mut b = setup();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companions[0].kind = "spell_copier".into();
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 45., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let spell_copier = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    cast(&mut b, 1, "player_clone", Point { x: 35., y: 80. });
    let mut clones = Vec::new();
    for _ in 0..300 {
        b.advance(vec![], 1. / 60.);
        clones = b
            .active
            .iter()
            .filter_map(|(&id, s)| s.unit().filter(|u| u.kind == UnitKind::Clone).map(|_| id))
            .collect();
        if clones.len() >= 2 {
            break;
        }
    }
    assert!(
        clones.len() >= 2,
        "actual SpellCopier copy and player clone must exist"
    );
    let mut sources = BTreeSet::new();
    for (index, id) in clones.iter().enumerate() {
        let state = b.active.get_mut(id).unwrap();
        sources.insert(state.effect_context().unwrap().source);
        let u = state.unit_mut().unwrap();
        u.dynamic.position = Point {
            x: 40. + index as f64 * 20.,
            y: 80.,
        };
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    assert!(sources.contains(&StateId(1)) && sources.contains(&spell_copier));
    b.active
        .get_mut(&spell_copier)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    let mut max_tracks = 0;
    for _ in 0..135 {
        b.advance(vec![], 1. / 60.);
        max_tracks = max_tracks.max(
            b.snapshot()
                .area_visuals
                .iter()
                .filter(|a| a.visual == "multi_ice")
                .count(),
        );
    }
    assert_eq!(max_tracks, 2);
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        hp - 389. - 366.
    );
}
#[test]
fn multi_ice_auto_flashback_and_spell_copier_use_actual_caster() {
    for flash in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 0.;
        cfg.mana_initial = 10.;
        cfg.mana_max = 10.;
        cfg.mana_regen_interval = 1e12;
        cfg.test_companions = vec!["spell_copier".into()];
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 40.), (2, 100.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x, y: 50. };
            unit.modifiers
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
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = if flash { "spell_copy" } else { "multi_ice" }.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        p.data.last_spell = Some(player::SpellRecord {
            kind: "multi_ice".into(),
            level: 18,
            base_cost: 5.,
            echo_bonus: 0,
        });
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 55., y: 50. },
            }],
            1. / 60.,
        );
        for _ in 0..4 {
            b.advance(vec![], 1. / 60.);
        }
        let spell_copier = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .unwrap()
            .0;
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: card,
            }],
            1. / 60.,
        );
        let mut copied = false;
        let mut damage = false;
        for _ in 0..360 {
            b.advance(vec![], 1. / 60.);
            copied|=b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.effect_id=="multi_ice" && c.source==spell_copier && c.values["damage"]==389.));
            damage|=b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::DamageResolved{source:Some(s),target:StateId(2),before,after,..} if *s==spell_copier && before-after==389.));
        }
        assert!(
            copied && damage,
            "flash={flash} copied={copied} damage={damage}"
        );
    }
}
#[test]
fn multi_ice_level_values_are_exact_and_extrapolate_independently() {
    let cfg = BattleConfig::default();
    let d = &cfg.card_definitions["multi_ice"];
    for (level, damage) in [
        (6, 173.),
        (8, 198.),
        (9, 212.),
        (18, 389.),
        (21, 476.),
        (22, 509.),
    ] {
        assert_eq!(d.effect_level_values(level).unwrap()["damage"], damage);
    }
}
#[test]
fn multi_ice_red_echo_is_inherited_without_new_player_cast_event() {
    let mut b = setup();
    cast(&mut b, 1, "player_clone", Point { x: 35., y: 80. });
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    let clone = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some_and(|u| u.kind == UnitKind::Clone))
        .unwrap()
        .0;
    let u = b.active.get_mut(&clone).unwrap().unit_mut().unwrap();
    u.dynamic.position = Point { x: 40., y: 80. };
    u.modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("three_colored".into());
    p.data.red_synergy = true;
    p.data.red_pending = true;
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    let mut accepted = BTreeSet::new();
    let mut executed = BTreeSet::new();
    for _ in 0..135 {
        b.advance(vec![], 1. / 60.);
        for e in &b.events {
            match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.kind == "multi_ice" => {
                    accepted.insert((e.tick, c.instance_id));
                }
                crate::cards::CardEvent::EffectExecuted(c) if c.kind == "multi_ice" => {
                    executed.insert((e.tick, c.source));
                }
                _ => {}
            }
        }
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        before - 486. - 458.
    );
    assert_eq!(accepted.len(), 1);
    assert_eq!(executed.len(), 1);
}
#[test]
fn multi_ice_consumes_only_three_nearest_real_kill_markers() {
    let mut b = setup();
    cast(&mut b, 2, "six_spiders", Point { x: 130., y: 80. });
    for _ in 0..8 {
        b.advance(vec![], 1. / 60.);
    }
    let victims: Vec<_> = b
        .active
        .iter()
        .filter_map(|(&id, s)| {
            s.unit()
                .filter(|_| {
                    s.effect_context()
                        .is_some_and(|c| c.kind == "six_spiders" && c.owner == 2)
                })
                .map(|_| id)
        })
        .collect();
    assert_eq!(victims.len(), 6);
    for (i, id) in victims.iter().enumerate() {
        let u = b.active.get_mut(id).unwrap().unit_mut().unwrap();
        u.dynamic.position = if i < 4 {
            Point {
                x: 60. + i as f64 * 20.,
                y: 80.,
            }
        } else {
            Point {
                x: 120. + (i - 4) as f64 * 20.,
                y: 150.,
            }
        };
        u.dynamic.health = 100.;
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 140., y: 175. };
    let card = cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    for _ in 0..155 {
        b.advance(vec![], 1. / 60.);
    }
    let markers: Vec<_> = b
        .snapshot()
        .projectiles
        .into_iter()
        .filter(|p| p.visual == "multi_ice_marker")
        .collect();
    assert_eq!(markers.len(), 4);
    let target = Point { x: 120., y: 80. };
    let expected = markers
        .iter()
        .max_by(|a, b| {
            a.position
                .distance_squared(target)
                .total_cmp(&b.position.distance_squared(target))
                .then(a.id.cmp(&b.id))
        })
        .unwrap()
        .id;
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let index = p.data.deck.iter().position(|c| c.id == card).unwrap();
    p.data.deck.swap(0, index);
    p.data.mana = 30.;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 120., y: 80. },
        }],
        1. / 60.,
    );
    let mut four = false;
    let mut snowmen = false;
    for _ in 0..80 {
        b.advance(vec![], 1. / 60.);
        four |= b
            .snapshot()
            .area_visuals
            .iter()
            .filter(|a| a.visual == "multi_ice")
            .count()
            == 4;
        snowmen |= b
            .snapshot()
            .projectiles
            .iter()
            .filter(|p| p.visual == "multi_ice_snowman")
            .count()
            == 3;
    }
    assert!(four, "one player plus three marker sources");
    assert!(
        snowmen,
        "selected markers must become distinct snowman states"
    );
    let rest: Vec<_> = b
        .snapshot()
        .projectiles
        .into_iter()
        .filter(|p| p.visual == "multi_ice_marker")
        .collect();
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].id, expected, "the farthest marker remains");
    // A kill by this release creates a new marker for the following release;
    // it must not be erased together with the three old markers.
    let survivor = b.active.get_mut(&victims[4]).unwrap().unit_mut().unwrap();
    survivor.dynamic.position = Point { x: 90., y: 80. };
    survivor
        .modifiers
        .register(StateId(998), 0, Modifier::BlockMove, false);
    for _ in 0..100 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active.contains_key(&victims[4]));
    let markers: Vec<_> = b
        .snapshot()
        .projectiles
        .into_iter()
        .filter(|p| p.visual == "multi_ice_marker")
        .collect();
    assert_eq!(markers.len(), 2);
    assert!(markers.iter().any(|m| m.id == expected));
    assert!(!b
        .snapshot()
        .projectiles
        .iter()
        .any(|p| p.visual == "multi_ice_snowman"));
}
#[test]
fn multi_ice_clearing_snowman_cancels_its_track_only() {
    let mut b = setup();
    cast(&mut b, 2, "troll", Point { x: 105., y: 80. });
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let troll = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|c| c.kind == "troll" && c.owner == 2)
        })
        .unwrap()
        .0;
    {
        let u = b.active.get_mut(&troll).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x: 80., y: 80. };
        u.dynamic.health = 300.;
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 140., y: 150. };
    let card = cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    for _ in 0..155 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.snapshot()
            .projectiles
            .iter()
            .filter(|p| p.visual == "multi_ice_marker")
            .count(),
        1
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 120., y: 80. };
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let i = p.data.deck.iter().position(|c| c.id == card).unwrap();
    p.data.deck.swap(0, i);
    p.data.mana = 30.;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 120., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
    }
    let snowman = StateId(
        b.snapshot()
            .projectiles
            .iter()
            .find(|p| p.visual == "multi_ice_snowman")
            .expect("selected marker becomes a snowman")
            .id,
    );
    b.enqueue(Box::new(ClearTrack(snowman)));
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    let u = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(u.dynamic.health, hp - 389.);
    assert!(!u.effective().block_move);
    assert!(!b
        .snapshot()
        .projectiles
        .iter()
        .any(|p| p.visual == "multi_ice_snowman"));
}
#[test]
fn multi_ice_one_shot_without_remaining_original_card_creates_no_marker() {
    let mut b = setup();
    cast(&mut b, 2, "troll", Point { x: 105., y: 80. });
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let troll = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|c| c.kind == "troll" && c.owner == 2)
        })
        .unwrap()
        .0;
    {
        let u = b.active.get_mut(&troll).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x: 80., y: 80. };
        u.dynamic.health = 300.;
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 140., y: 150. };
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .deck[0]
        .flags
        .insert("one_shot".into(), true);
    cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    for _ in 0..155 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active.contains_key(&troll));
    assert!(!b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck
        .iter()
        .any(|c| c.kind == "multi_ice"));
    assert_eq!(
        b.snapshot()
            .projectiles
            .iter()
            .filter(|p| p.visual == "multi_ice_marker")
            .count(),
        0
    );
}
#[test]
fn multi_ice_reserves_only_markers_present_at_acceptance() {
    let mut b = setup();
    let old = b.enqueue(crate::cards::test_multi_ice_marker(
        1,
        Team::A,
        Point { x: 60., y: 80. },
    ));
    b.advance(vec![], 1. / 60.);
    cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    let new = b.enqueue(crate::cards::test_multi_ice_marker(
        1,
        Team::A,
        Point { x: 70., y: 80. },
    ));
    let mut tracks = 0;
    for _ in 0..80 {
        b.advance(vec![], 1. / 60.);
        tracks = tracks.max(
            b.snapshot()
                .area_visuals
                .iter()
                .filter(|a| a.visual == "multi_ice")
                .count(),
        );
    }
    assert_eq!(tracks, 2, "only the old marker joins the player's track");
    let visuals = b.snapshot().projectiles;
    assert!(visuals
        .iter()
        .any(|p| p.id == new.0 && p.visual == "multi_ice_marker"));
    assert!(visuals
        .iter()
        .any(|p| p.id == old.0 && p.visual == "multi_ice_snowman"));
}
#[test]
fn multi_ice_lethal_hit_creates_persistent_marker_and_next_cast_consumes_it() {
    let mut b = setup();
    cast(&mut b, 2, "troll", Point { x: 105., y: 80. });
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let troll = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.unit().is_some()
                && s.effect_context()
                    .is_some_and(|c| c.kind == "troll" && c.owner == 2)
        })
        .unwrap()
        .0;
    {
        let u = b.active.get_mut(&troll).unwrap().unit_mut().unwrap();
        u.dynamic.position = Point { x: 80., y: 80. };
        u.dynamic.health = 300.;
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 140., y: 150. };
    let card = cast(&mut b, 1, "multi_ice", Point { x: 120., y: 80. });
    for _ in 0..155 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active.contains_key(&troll));
    assert_eq!(
        b.snapshot()
            .projectiles
            .iter()
            .filter(|p| p.visual == "multi_ice_marker")
            .count(),
        1
    );
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.snapshot()
            .projectiles
            .iter()
            .filter(|p| p.visual == "multi_ice_marker")
            .count(),
        1
    );
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let index = p.data.deck.iter().position(|c| c.id == card).unwrap();
    p.data.deck.swap(0, index);
    p.data.mana = 30.;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 120., y: 80. },
        }],
        1. / 60.,
    );
    let mut two = false;
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
        two |= b
            .snapshot()
            .area_visuals
            .iter()
            .filter(|a| a.visual == "multi_ice")
            .count()
            >= 2;
    }
    assert!(two);
    assert_eq!(
        b.snapshot()
            .projectiles
            .iter()
            .filter(|p| p.visual == "multi_ice_marker")
            .count(),
        0
    );
}
