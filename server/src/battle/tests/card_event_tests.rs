use super::*;
use crate::cards::{CardEvent, CastContext, Invocation};
struct Listener {
    seen: Vec<String>,
}
impl State for Listener {
    fn grade(&self) -> Grade {
        Grade(1)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let mut seen = self.seen.clone();
        for event in view.events() {
            seen.push(match event {
                CardEvent::PlayerCardAccepted(c, _) => {
                    format!("card:{}:{}:{}", c.owner, c.kind, c.level)
                }
                CardEvent::PlayerCompanionAccepted(c) => {
                    format!("companion:{}:{}:{}", c.owner, c.kind, c.level)
                }
                CardEvent::EffectExecuted(c) => format!("effect:{:?}:{}", c.invocation, c.kind),
                CardEvent::BattleOperation { operation, .. } => {
                    format!("operation:{operation}")
                }
                CardEvent::DamageResolved { .. }
                | CardEvent::WaterImpact { .. }
                | CardEvent::OwnedDamage { .. }
                | CardEvent::AuxiliaryTargetDefeated { .. }
                | CardEvent::UnitDefeated { .. }
                | CardEvent::OwnedSummonDied { .. }
                | CardEvent::PlayerMoveAccepted { .. }
                | CardEvent::PlayerMoveIntent { .. }
                | CardEvent::PlayerTeleportCommitted { .. }
                | CardEvent::SlingTargetAcquired { .. }
                | CardEvent::ShieldAbsorbed { .. }
                | CardEvent::ForcedMovementCompleted { .. } => continue,
            });
        }
        Outcome {
            own_update: Some(Box::new(seen)),
            ..Default::default()
        }
    }
    fn apply_update(&mut self, v: Box<dyn Any + Send>) {
        self.seen = *v.downcast().unwrap();
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
struct ReadEffect {
    ctx: CastContext,
    observed: std::sync::Arc<std::sync::Mutex<Vec<(u32, f64)>>>,
}
impl State for ReadEffect {
    fn grade(&self) -> Grade {
        Grade(2)
    }
    fn effect_context(&self) -> Option<&CastContext> {
        Some(&self.ctx)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let health = view.get(StateId(1)).unwrap().unit().unwrap().dynamic.health;
        self.observed.lock().unwrap().push((self.ctx.level, health));
        Outcome {
            operations: vec![TargetOperation {
                target: StateId(1),
                operation: Modification::Damage {
                    amount: health * 0.1 + self.ctx.level as f64,
                    source: Some(self.ctx.source),
                },
            }],
            finish: true,
            ..Default::default()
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
fn same_grade_reads_and_event_delivery_are_order_independent() {
    for order in [[1, 2], [2, 1]] {
        let mut b = Battle::new(test_config());
        let listener = b.insert_initial(Box::new(Listener { seen: vec![] }));
        let observed = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        for level in order {
            let ctx = CastContext {
                runtime: crate::cards::CastRuntime::default(),
                kind: "probe".into(),
                played_kind: String::new(),
                instance_id: None,
                target_unit: None,
                effect_id: "virtual".into(),
                values: Default::default(),
                level,
                source: StateId(2),
                owner: 2,
                team: Team::B,
                target: Point { x: 0., y: 0. },
                origin: None,
                facing: 0.,
                invocation: Invocation::Effect,
                cost: 0.,
            }
            .separate_runtime();
            b.enqueue(Box::new(ReadEffect {
                ctx,
                observed: observed.clone(),
            }));
        }
        b.advance(vec![], 0.01);
        let mut observations = observed.lock().unwrap().clone();
        observations.sort_by_key(|v| v.0);
        assert_eq!(observations, vec![(1, 100.0), (2, 100.0)]);
        assert_eq!(b.active[&StateId(1)].unit().unwrap().dynamic.health, 77.0);
        assert_eq!(
            seen(&b, listener)
                .iter()
                .filter(|v| *v == "operation:damage")
                .count(),
            2
        );
    }
}
#[test]
fn cheap_spell_caster_echo_preserves_grade_snapshot_and_does_not_boost_independent_effects() {
    for order in [[1, 2], [2, 1]] {
        let mut b = Battle::new(test_config());
        let observed = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        for level in order {
            let ctx = CastContext {
                runtime: crate::cards::CastRuntime::default(),
                kind: "probe".into(),
                played_kind: "probe".into(),
                instance_id: Some(level as u64),
                target_unit: None,
                effect_id: "virtual".into(),
                values: BTreeMap::from([("__cheap_spell_caster_echo".into(), 1.)]),
                level,
                source: StateId(2),
                owner: 2,
                team: Team::B,
                target: Point { x: 0., y: 0. },
                origin: None,
                facing: 0.,
                invocation: if level == 1 {
                    Invocation::PlayerCard
                } else {
                    Invocation::Effect
                },
                cost: 0.,
            }
            .separate_runtime();
            b.enqueue(Box::new(ReadEffect {
                ctx,
                observed: observed.clone(),
            }));
        }
        b.advance(vec![], 0.01);
        let mut observations = observed.lock().unwrap().clone();
        observations.sort_by_key(|v| v.0);
        assert_eq!(observations, vec![(1, 100.), (2, 100.)]);
        assert!((b.active[&StateId(1)].unit().unwrap().dynamic.health - 73.).abs() < 1e-9);
    }
}
fn seen(b: &Battle, id: StateId) -> &[String] {
    &b.active[&id]
        .as_any()
        .downcast_ref::<Listener>()
        .unwrap()
        .seen
}
#[test]
fn external_definition_reaches_effect_with_exact_level_values() {
    for (level, amount) in [(1, 3.0), (18, 8.0)] {
        let mut cfg = test_config();
        cfg.test_card_level = level;
        cfg.test_deck = vec!["custom".into(); 5];
        let definition:player::CardDefinition=serde_json::from_str(r#"{"kind":"custom","effect_id":"virtual","display_name":"custom","category":"spell","base_cost":2,"target_mode":"point","preview_type":"point","windup":0,"stop_move":false,"continue_move":true,"allow_new_move":true,"allow_special":false,"levels":{"1":{"amount":3},"18":{"amount":8}}}"#).unwrap();
        cfg.card_definitions.insert("custom".into(), definition);
        let mut b = Battle::new(cfg);
        let p = b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 10., y: 10. },
            }],
            0.01,
        );
        let context = b
            .pending
            .values()
            .filter_map(|s| s.effect_context())
            .find(|c| c.kind == "custom")
            .unwrap();
        assert_eq!(context.level, level);
        assert_eq!(context.values["amount"], amount);
    }
}
#[test]
fn flashback_enhanced_level_uses_copied_effects_extrapolated_values() {
    let mut config = test_config();
    let actual = BattleConfig::default();
    config.card_definitions.insert(
        "exploding_sand".into(),
        actual.card_definitions["exploding_sand"].clone(),
    );
    config.mana_initial = 10.;
    let mut b = Battle::new(config);
    let player = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.last_spell = Some(player::SpellRecord {
        kind: "exploding_sand".into(),
        level: 21,
        base_cost: 3.,
        echo_bonus: 0,
    });
    let card = &mut player.data.deck[0];
    card.kind = "spell_copy".into();
    card.level = 21;
    card.cost = 0.;
    card.parameters.insert("echo_bonus".into(), 2.);
    let id = card.id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 10., y: 10. },
        }],
        0.01,
    );
    let context = b
        .pending
        .values()
        .filter_map(|s| s.effect_context())
        .find(|c| c.kind == "exploding_sand")
        .unwrap();
    assert_eq!(context.played_kind, "spell_copy");
    assert!(context.level > 21);
    assert_eq!(
        context.values["damage"],
        (186. * 1.07_f64.powf(f64::from(context.level - 21))).round()
    );
}
#[test]
fn enhanced_card_extrapolates_before_cost_commit_and_keeps_actual_level() {
    let mut config = test_config();
    let actual = BattleConfig::default();
    config.card_definitions.insert(
        "exploding_sand".into(),
        actual.card_definitions["exploding_sand"].clone(),
    );
    let mut b = Battle::new(config);
    let player = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    let card = &mut player.data.deck[0];
    card.kind = "exploding_sand".into();
    card.level = 21;
    card.cost = 1.;
    card.parameters.insert("echo_bonus".into(), 2.);
    let id = card.id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 10., y: 10. },
        }],
        0.01,
    );
    let context = b
        .pending
        .values()
        .filter_map(|s| s.effect_context())
        .find(|c| c.kind == "exploding_sand")
        .unwrap();
    assert_eq!(context.level, 23);
    assert_eq!(context.values["damage"], (186. * 1.07_f64.powi(2)).round());
    assert_eq!(
        b.config.card_definitions["exploding_sand"].levels[&21]["damage"],
        186.
    );
    assert!(!b.config.card_definitions["exploding_sand"].supports_level(23));
}
#[test]
fn spell_copier_enhanced_instance_uses_effective_level_values_without_mutating_definition() {
    let mut cfg = test_config();
    let definition: player::CardDefinition = serde_json::from_str(r#"{"kind":"custom_echo","effect_id":"virtual","display_name":"custom","category":"spell","base_cost":2,"target_mode":"point","preview_type":"point","windup":0,"stop_move":false,"continue_move":true,"allow_new_move":true,"allow_special":false,"levels":{"18":{"amount":8},"20":{"amount":12}}}"#).unwrap();
    cfg.card_definitions
        .insert("custom_echo".into(), definition);
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "custom_echo".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    p.data.deck[0].parameters.insert("echo_bonus".into(), 2.);
    p.data.deck[0].parameters.insert("echo_discount".into(), 1.);
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 10., y: 10. },
        }],
        0.01,
    );
    let ctx = b
        .pending
        .values()
        .filter_map(|s| s.effect_context())
        .find(|c| c.kind == "custom_echo")
        .unwrap();
    assert_eq!(ctx.level, 20);
    assert_eq!(ctx.values["amount"], 12.);
    assert_eq!(ctx.cost, 1.);
    assert_eq!(
        b.config.card_definitions["custom_echo"].levels[&18]["amount"],
        8.
    );
    let played = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck
        .iter()
        .find(|c| c.id == card)
        .unwrap();
    assert_eq!(played.level, 18);
    assert!(!played.parameters.contains_key("echo_bonus"));
    assert!(!played.parameters.contains_key("echo_discount"));
}
#[test]
fn companion_acceptance_and_effect_are_distinct() {
    let mut b = Battle::new(test_config());
    let listener = b.insert_initial(Box::new(Listener { seen: vec![] }));
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let card = p.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 10., y: 10. },
        }],
        0.01,
    );
    assert!(seen(&b, listener)
        .iter()
        .any(|v| v.starts_with("companion:1:test_fixture_companion:")));
    assert!(!seen(&b, listener).iter().any(|v| v.starts_with("effect:")));
    b.advance(vec![], 0.01);
    b.advance(vec![], 0.01);
    assert!(seen(&b, listener)
        .iter()
        .any(|v| v == "effect:PlayerCompanion:test_fixture_companion"));
}
#[test]
fn companion_kind_level_applies_to_display_and_effect_context() {
    let mut cfg = test_config();
    cfg.test_card_level = 1;
    cfg.test_card_levels
        .insert("test_fixture_companion".into(), 18);
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let card = p.data.companions[0].id;
    let snapshot = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .snapshot(&b.config);
    assert_eq!(snapshot.companion.unwrap().level, 18);
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 10., y: 10. },
        }],
        0.01,
    );
    let context = b
        .pending
        .values()
        .filter_map(|s| s.effect_context())
        .find(|c| c.kind == "test_fixture_companion")
        .unwrap();
    assert_eq!(context.level, 18);
}
#[test]
fn accepted_cast_and_independent_effect_are_consumed_at_distinct_times() {
    let mut b = Battle::new(test_config());
    let listener = b.insert_initial(Box::new(Listener { seen: vec![] }));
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
        .position(|c| c.kind == "test_stop")
        .unwrap();
    p.data.deck.swap(0, i);
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: 99999,
            target: Point { x: 10., y: 10. },
        }],
        0.01,
    );
    assert!(seen(&b, listener).is_empty());
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 10., y: 10. },
        }],
        0.1,
    );
    assert_eq!(seen(&b, listener).len(), 1);
    assert!(seen(&b, listener)[0].starts_with("card:1:test_stop:"));
    b.advance(vec![], 0.5);
    assert_eq!(seen(&b, listener).len(), 1);
    b.advance(vec![], 0.01);
    assert_eq!(seen(&b, listener).len(), 1);
    b.advance(vec![], 0.01);
    assert!(seen(&b, listener)
        .iter()
        .any(|v| v == "effect:PlayerCard:test_stop"));
    let prior = seen(&b, listener).len();
    let ctx = CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "test_keep".into(),
        played_kind: String::new(),
        instance_id: None,
        target_unit: None,
        effect_id: "virtual".into(),
        values: Default::default(),
        level: 18,
        source: StateId(2),
        owner: 2,
        team: Team::B,
        target: Point { x: 0., y: 0. },
        origin: None,
        facing: 0.,
        invocation: Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    b.enqueue(crate::cards::execute(ctx).unwrap());
    b.advance(vec![], 0.01);
    assert_eq!(seen(&b, listener).len(), prior);
    b.advance(vec![], 0.01);
    assert!(seen(&b, listener)
        .iter()
        .any(|v| v == "effect:Effect:test_keep"));
    assert_eq!(
        seen(&b, listener)
            .iter()
            .filter(|v| v.starts_with("card:"))
            .count(),
        1
    );
}
