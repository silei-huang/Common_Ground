use super::*;
fn fixture(output: bool) -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.battle_seed = Some(5);
    // Keep the unrelated summon stationary throughout the damage attribution test.
    cfg.card_definitions
        .get_mut("troll")
        .unwrap()
        .parameters
        .insert("spawn_windup".into(), 60.);
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 10.;
    cfg.mana_max = 10.;
    cfg.mana_regen_interval = 1e12;
    // ResourcePainter is used only as an explicit synthetic output fixture; production
    // metadata keeps her potential unknown until evidence is available.
    if output {
        cfg.card_definitions
            .get_mut("resource_painter")
            .unwrap()
            .potential = Some("output".into());
    }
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
        .iter()
        .map(|kind| LoadoutCard {
            kind: (*kind).into(),
            level: 18,
        })
        .collect(),
        companions: ["resource_painter", "ball_striker", "twin_fighters"]
            .iter()
            .map(|kind| LoadoutCard {
                kind: (*kind).into(),
                level: 18,
            })
            .collect(),
        echo: Some("three_colored".into()),
    };
    Battle::with_loadouts(cfg, [loadout.clone(), loadout]).unwrap()
}
fn player(b: &mut Battle) -> &mut PlayerState {
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
}
fn cast(b: &mut Battle, kind: &str, target: Point) -> u64 {
    let p = player(b);
    let i = p.data.deck.iter().position(|c| c.kind == kind).unwrap();
    p.data.deck.swap(0, i);
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target,
        }],
        1. / 60.,
    );
    id
}
#[test]
fn red_synergy_unknown_is_conservative_and_companion_triggers_after_acceptance() {
    let mut without = fixture(false);
    assert!(!player(&mut without).data.red_synergy);
    let mut b = fixture(true);
    let p = player(&mut b);
    assert!(p.data.red_synergy);
    assert_eq!(p.data.companion_duration, 6.);
    p.data.companion_elapsed = p.data.companion_duration;
    let id = p.data.companions[0].id;
    let origin = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: id,
            target: Point {
                x: origin.x + 15.,
                y: origin.y,
            },
        }],
        1. / 60.,
    );
    let cfg = b.config.clone();
    let p = player(&mut b);
    assert!(p.data.red_pending);
    assert_eq!(p.data.companion_duration, 46.);
    let lightning = p
        .data
        .deck
        .iter()
        .find(|c| c.kind == "random_lightning")
        .unwrap()
        .clone();
    let mut discounted = lightning.clone();
    discounted.cost = 3.;
    assert_eq!(p.data.resolve_card(&discounted, &cfg).unwrap().cost, 2.);
}
#[test]
fn red_pending_skips_flashback_instance() {
    let mut b = fixture(true);
    cast(&mut b, "disarming", Point { x: 150., y: 80. });
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    player(&mut b).data.red_pending = true;
    let flash = cast(&mut b, "spell_copy", Point { x: 150., y: 80. });
    let p = player(&mut b);
    assert!(
        p.data.red_pending,
        "flashback must not consume the pending upgrade"
    );
    assert_ne!(
        p.data
            .deck
            .iter()
            .find(|c| c.id == flash)
            .unwrap()
            .flags
            .get("red_upgraded"),
        Some(&true)
    );
}
#[test]
fn red_unit_with_inherited_context_does_not_amplify_its_own_damage() {
    struct UnitEmitter {
        inner: Box<dyn State>,
        ctx: crate::cards::CastContext,
    }
    impl State for UnitEmitter {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn unit(&self) -> Option<&Unit> {
            self.inner.unit()
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            self.inner.unit_mut()
        }
        fn effect_context(&self) -> Option<&crate::cards::CastContext> {
            Some(&self.ctx)
        }
        fn effect_is_executing(&self, _: &BattleView<'_>) -> bool {
            false
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                finish: true,
                operations: vec![TargetOperation {
                    target: StateId(2),
                    operation: Modification::Damage {
                        amount: 100.,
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
    let mut b = fixture(true);
    cast(&mut b, "troll", Point { x: 50., y: 80. });
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let troll = *b
        .active
        .iter()
        .find(|(_, s)| s.unit().is_some() && s.effect_context().is_some_and(|c| c.kind == "troll"))
        .unwrap()
        .0;
    player(&mut b).data.red_pending = true;
    cast(&mut b, "disarming", Point { x: 80., y: 80. });
    let ctx = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.played_kind == "disarming" => {
                Some(c.clone())
            }
            _ => None,
        })
        .unwrap();
    assert!(ctx.runtime.red_damage);
    let inner = b.active.remove(&troll).unwrap();
    b.active.insert(troll, Box::new(UnitEmitter { inner, ctx }));
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.advance(vec![], 1. / 60.);
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        before - 100.
    );
}
#[test]
fn red_rejected_cast_preserves_pending_and_instance() {
    let mut b = fixture(true);
    let p = player(&mut b);
    p.data.red_pending = true;
    p.data.mana = 0.;
    let card = cast(&mut b, "random_lightning", Point { x: 80., y: 80. });
    let p = player(&mut b);
    assert!(p.data.mana < 1e-12, "only natural regeneration may occur");
    assert!(p.data.red_pending);
    assert_ne!(
        p.data
            .deck
            .iter()
            .find(|c| c.id == card)
            .unwrap()
            .flags
            .get("red_upgraded"),
        Some(&true)
    );
}
#[test]
fn red_two_companions_produce_one_pending_upgrade() {
    let mut b = fixture(true);
    for offset in [15., 35.] {
        let p = player(&mut b);
        p.data.companion_elapsed = p.data.companion_duration;
        let id = p.data.companions[0].id;
        let origin = p.unit.dynamic.position;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: id,
                target: Point {
                    x: origin.x + offset,
                    y: origin.y,
                },
            }],
            1. / 60.,
        );
        assert!(player(&mut b).data.red_pending);
    }
    let target = player(&mut b).unit.dynamic.position;
    cast(&mut b, "small_shield", target);
    assert!(!player(&mut b).data.red_pending);
    // Repeated companion triggers are a single pending bit, not a queue.
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    let p = player(&mut b);
    assert!(!p.data.red_pending);
}
#[test]
fn red_derived_spell_skips_pending_and_shield_consumes_without_amplification() {
    let mut b = fixture(true);
    player(&mut b).data.red_pending = true;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
    let initial = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let p = player(&mut b);
    let index = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "disarming")
        .unwrap();
    p.data.deck[index].flags.insert("one_shot".into(), true);
    cast(&mut b, "disarming", Point { x: 80., y: 80. });
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        initial - 300.
    );
    assert!(player(&mut b).data.red_pending);
    let target = player(&mut b).unit.dynamic.position;
    let expected = b.config.card_definitions["small_shield"]
        .effect_level_values(18)
        .unwrap()["shield"];
    let id = cast(&mut b, "small_shield", target);
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!player(&mut b).data.red_pending);
    assert_eq!(
        player(&mut b)
            .data
            .deck
            .iter()
            .find(|c| c.id == id)
            .unwrap()
            .flags
            .get("red_upgraded"),
        Some(&true)
    );
    assert_eq!(
        b.active[&StateId(1)]
            .unit()
            .unwrap()
            .modifiers
            .shield_total(),
        expected
    );
}
#[test]
fn red_direct_damage_upgrades_same_original_card_and_summon_does_not_consume() {
    let mut b = fixture(true);
    player(&mut b).data.red_pending = true;
    let summon = cast(&mut b, "troll", Point { x: 50., y: 80. });
    assert!(player(&mut b).data.red_pending);
    assert_ne!(
        player(&mut b)
            .data
            .deck
            .iter()
            .find(|c| c.id == summon)
            .unwrap()
            .flags
            .get("red_upgraded"),
        Some(&true)
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
    let initial = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let card = cast(&mut b, "disarming", Point { x: 80., y: 80. });
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        initial - 375.
    );
    let p = player(&mut b);
    assert!(!p.data.red_pending);
    assert_eq!(
        p.data
            .deck
            .iter()
            .find(|c| c.id == card)
            .unwrap()
            .flags
            .get("red_upgraded"),
        Some(&true)
    );
    p.data.mana = 10.;
    assert_eq!(cast(&mut b, "disarming", Point { x: 80., y: 80. }), card);
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        initial - 750.
    );
    player(&mut b).data.mana = 10.;
    cast(&mut b, "spell_copy", Point { x: 80., y: 80. });
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        initial - 1050.
    );
}
