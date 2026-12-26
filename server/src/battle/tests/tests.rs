use super::*;
use std::sync::{Arc, Mutex};
type Log = Arc<Mutex<Vec<(u8, i32)>>>;
enum Action {
    Observe(StateId),
    ObservePresence(StateId),
    ObserveOwnHealth,
    FinishSpawn,
    Hit(StateId, f64),
    Heal(StateId, f64),
    Mana(StateId, f64),
    Clear(StateId),
    Register(StateId, u32, Modifier, bool),
    RegisterFromCaster(StateId, StateId),
    RemoveAndRefresh(StateId),
    RegisterTwo(StateId, (u32, Modifier, bool), (u32, Modifier, bool)),
    Remove(StateId, u32),
    HitFrom(StateId, f64, StateId),
    Interrupt(StateId),
    Terminate(StateId),
    Spawn,
    Finish,
    Nothing,
}
struct Fake {
    grade: Grade,
    value: i32,
    action: Action,
    log: Log,
    unit: Option<Unit>,
    dead: bool,
    persistent: bool,
    tracking_available: bool,
    projectile_contact: bool,
    deaths: Arc<Mutex<u32>>,
    ends: Arc<Mutex<u32>>,
}
impl Fake {
    fn new(grade: u8, action: Action, log: &Log) -> Self {
        Self {
            grade: Grade(grade),
            value: 0,
            action,
            log: log.clone(),
            unit: None,
            dead: false,
            persistent: false,
            tracking_available: true,
            projectile_contact: true,
            deaths: Arc::default(),
            ends: Arc::default(),
        }
    }
    fn unit(mut self, health: f64, persistent: bool) -> Self {
        self.unit = Some(Unit {
            base: BaseAttributes {
                max_health: 500.,
                move_speed: 0.,
                attack_speed: 1.,
                attack_damage: 10.,
                attack_range: 1.,
            },
            dynamic: UnitDynamic {
                position: Point { x: 0., y: 0. },
                facing: 0.,
                health,
            },
            modifiers: Modifiers::default(),
            team: Team::A,
            kind: UnitKind::Animal,
            height: Height::Ground,
            hit_radius: 5.,
        });
        self.persistent = persistent;
        self
    }
}
impl State for Fake {
    fn collision_profile(
        &self,
        _: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        None
    }
    fn tracking_target_available(&self) -> bool {
        self.tracking_available
    }
    fn accepts_projectile_contact(&self) -> bool {
        self.projectile_contact
    }
    fn grade(&self) -> Grade {
        self.grade
    }
    fn unit(&self) -> Option<&Unit> {
        self.unit.as_ref()
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        self.unit.as_mut()
    }
    fn step(&self, _id: StateId, view: &BattleView<'_>) -> Outcome {
        let observed = if let Action::Observe(id) = self.action {
            view.get(id)
                .and_then(|s| s.as_any().downcast_ref::<Fake>())
                .map_or(-1, |s| s.value)
        } else if let Action::ObservePresence(id) = self.action {
            i32::from(view.get(id).is_some())
        } else if matches!(self.action, Action::ObserveOwnHealth) {
            self.unit.as_ref().unwrap().dynamic.health as i32
        } else {
            self.value
        };
        self.log.lock().unwrap().push((self.grade.0, observed));
        let mut result = Outcome {
            own_update: Some(Box::new(self.value + 1)),
            ..Outcome::default()
        };
        match self.action {
            Action::Hit(target, amount) => result.operations.push(TargetOperation {
                target,
                operation: Modification::Damage {
                    amount,
                    source: Some(_id),
                },
            }),
            Action::Heal(target, amount) => result.operations.push(TargetOperation {
                target,
                operation: Modification::Heal {
                    amount,
                    source: Some(_id),
                },
            }),
            Action::Mana(target, amount) => result.operations.push(TargetOperation {
                target,
                operation: Modification::AddMana { amount },
            }),
            Action::Clear(target) => result.operations.push(TargetOperation {
                target,
                operation: Modification::Clear,
            }),
            Action::Register(target, id, value, control) => {
                result.operations.push(TargetOperation {
                    target,
                    operation: Modification::Register { id, value, control },
                })
            }
            Action::RemoveAndRefresh(target) => {
                result.operations.push(TargetOperation {
                    target,
                    operation: Modification::RemoveModifier { id: 0 },
                });
                result.operations.push(TargetOperation {
                    target,
                    operation: Modification::Register {
                        id: 0,
                        value: Modifier::BlockMove,
                        control: true,
                    },
                });
            }
            Action::RegisterFromCaster(target, _caster) => {
                result.operations.push(TargetOperation {
                    target,
                    operation: Modification::Register {
                        id: 0,
                        value: Modifier::BlockMove,
                        control: true,
                    },
                })
            }
            Action::RegisterTwo(target, a, b) => {
                for (id, value, control) in [a, b] {
                    result.operations.push(TargetOperation {
                        target,
                        operation: Modification::Register { id, value, control },
                    });
                }
            }
            Action::Remove(target, id) => result.operations.push(TargetOperation {
                target,
                operation: Modification::RemoveModifier { id },
            }),
            Action::HitFrom(target, amount, source) => result.operations.push(TargetOperation {
                target,
                operation: Modification::Damage {
                    amount,
                    source: Some(source),
                },
            }),
            Action::Interrupt(target) => result.operations.push(TargetOperation {
                target,
                operation: Modification::InterruptCast,
            }),
            Action::Terminate(target) => result.operations.push(TargetOperation {
                target,
                operation: Modification::TerminateMove,
            }),
            Action::Spawn => {
                result
                    .spawn
                    .push(Box::new(Fake::new(2, Action::Nothing, &self.log)));
                result.finish = true;
            }
            Action::Finish | Action::FinishSpawn => result.finish = true,
            _ => {}
        }
        result
    }
    fn apply_update(&mut self, update: Box<dyn Any + Send>) {
        if update.is::<i32>() {
            self.value = *update.downcast::<i32>().unwrap()
        } else {
            self.dead = *update.downcast::<bool>().unwrap()
        }
    }
    fn death(&self) -> Death {
        *self.deaths.lock().unwrap() += 1;
        if self.persistent {
            Death::Update(Box::new(true))
        } else {
            Death::Finish
        }
    }
    fn is_dead(&self) -> bool {
        self.dead
    }
    fn on_end(&self, _: &BattleView<'_>) -> Vec<Box<dyn State>> {
        *self.ends.lock().unwrap() += 1;
        if matches!(self.action, Action::FinishSpawn) {
            vec![Box::new(Fake::new(1, Action::Nothing, &self.log))]
        } else {
            Vec::new()
        }
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}
fn empty() -> Battle {
    Battle {
        mode: BattleMode::Solo,
        active: BTreeMap::new(),
        pending: BTreeMap::new(),
        next_id: 1,
        tick: 0,
        config: BattleConfig::default(),
        elapsed: 0.0,
        dt: 0.0,
        result: None,
        sudden_death_count: 0,
        sudden_death_pre_health: None,
        equal_lethal_home: None,
        events: Vec::new(),
        effects_started: BTreeSet::new(),
        visual_effects: Vec::new(),
        visual_retention: 20.0,
        next_visual_id: 1,
        collision_pending: BTreeMap::new(),
        collision_bodies: Vec::new(),
        credited_owners: BTreeMap::new(),
        effect_source_damage: BTreeMap::new(),
    }
}
#[test]
fn invalid_effect_is_rejected_before_cost_rotation_and_history() {
    for kind in ["biting_cat", "circling_birds", "disarming"] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        let mut battle = Battle::new(cfg);
        let p = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].level = 1000;
        let card = p.data.deck[0].id;
        let mana = p.data.mana;
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 75., y: 80. },
            }],
            0.01,
        );
        let p = player(&battle);
        assert_eq!(p.data.mana, mana);
        assert_eq!(p.data.deck[0].id, card);
        assert!(p.data.last_spell.is_none());
        assert!(p.data.casting.is_none());
        assert!(!battle
            .events
            .iter()
            .any(|e| matches!(&e.event, crate::cards::CardEvent::PlayerCardAccepted(..))));
    }
}
#[test]
fn auto_card_uses_authoritative_target_and_normal_cost_rotation() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    let mana = p.data.mana;
    let enemy_position = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    b.advance_inputs(
        vec![Input::AutoCard {
            player: 1,
            card_id: card,
        }],
        0.01,
    );
    assert!(b.events.iter().any(|e| matches!(&e.event, crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.instance_id == Some(card) && c.target == enemy_position)));
    assert!(player(&b).data.mana < mana);
    assert!(!player(&b).data.deck.iter().take(4).any(|c| c.id == card));
}
#[test]
fn auto_legalizes_enemy_and_center_fallback_to_configured_range() {
    for invisible in [false, true] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 1.;
        cfg.card_definitions
            .get_mut("disarming")
            .unwrap()
            .target_range = Some(20.);
        let mut b = Battle::new(cfg);
        if invisible {
            b.active
                .get_mut(&StateId(2))
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(888), 0, Modifier::Invisible, false);
        }
        let p = player_mut(&mut b);
        p.data.deck[0].kind = "disarming".into();
        p.data.deck[0].level = 18;
        let id = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: id,
            }],
            0.01,
        );
        let target = b
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.instance_id == Some(id) => {
                    Some(c.target)
                }
                _ => None,
            })
            .expect("legalized automatic cast must be accepted");
        assert!((target.x - 70.).abs() < 1e-8);
        assert!((target.y - 80.).abs() < 1e-8);
    }
}
#[test]
fn auto_cast_rejects_insufficient_mana_control_and_foreign_instance() {
    for case in ["mana", "control", "foreign"] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 1.;
        let mut b = Battle::new(cfg);
        let enemy_id = b.active[&StateId(2)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .deck[0]
            .id;
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "disarming".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        if case == "mana" {
            p.data.mana = 1.;
        }
        if case == "control" {
            p.unit
                .modifiers
                .register(StateId(999), 0, Modifier::BlockCast, false);
        }
        let hand_id = p.data.deck[0].id;
        let mana = p.data.mana;
        let request = if case == "foreign" { enemy_id } else { hand_id };
        assert!(case != "foreign" || request != hand_id);
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: request,
            }],
            0.,
        );
        assert_eq!(player(&b).data.mana, mana, "{case}");
        assert_eq!(player(&b).data.deck[0].id, hand_id, "{case}");
        assert!(
            !b.events
                .iter()
                .any(|e| matches!(&e.event, crate::cards::CardEvent::PlayerCardAccepted(..))),
            "{case}"
        );
    }
}
#[test]
fn repeated_auto_intent_cannot_cast_replacement_or_charge_twice() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "exploding_sand".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![
            Input::AutoCard {
                player: 1,
                card_id: id,
            },
            Input::AutoCard {
                player: 1,
                card_id: id,
            },
        ],
        0.,
    );
    let accepted=b.events.iter().filter(|e|matches!(&e.event,crate::cards::CardEvent::PlayerCardAccepted(c,_) if c.instance_id==Some(id))).count();
    assert_eq!(accepted, 1);
    assert!((player(&b).data.mana - 7.).abs() < 1e-9);
}
#[test]
fn automatic_companions_use_direction_range_and_normal_cooldown() {
    for (kind, expected_x) in [("spell_copier", 80.), ("resource_painter", 0.)] {
        let mut cfg = test_config();
        cfg.test_companions = vec![kind.into(), kind.into()];
        cfg.test_card_levels.insert(kind.into(), 18);
        cfg.card_definitions
            .get_mut(kind)
            .unwrap()
            .max_cast_distance = Some(if kind == "spell_copier" { 30. } else { 60. });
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
        b.advance_inputs(
            vec![Input::AutoCompanion {
                player: 1,
                card_id: card,
            }],
            0.01,
        );
        assert!(b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::PlayerCompanionAccepted(c) if c.instance_id==Some(card)&& (c.target.x-expected_x).abs()<1e-9)),"{kind}");
        assert!(!player(&b).data.companions.iter().any(|c| c.id == card));
        assert_eq!(player(&b).data.companions.len(), 1);
        assert!(player(&b).data.companion_elapsed < player(&b).data.companion_duration);
        let next = player(&b).data.companions[0].id;
        b.advance_inputs(
            vec![Input::AutoCompanion {
                player: 1,
                card_id: next,
            }],
            0.01,
        );
        assert_eq!(
            player(&b).data.companions[0].id,
            next,
            "cooldown must reject {kind}"
        );
    }
}
#[test]
fn auto_companion_respects_broom_action_lock_then_can_release() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    cfg.player_max_health = 1000.;
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.card_definitions
        .get_mut("resource_painter")
        .unwrap()
        .max_cast_distance = Some(60.);
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    p.data.deck[0].kind = "flying_broomstick".into();
    p.data.deck[0].level = 18;
    let broom = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: broom,
            target: Point { x: 130., y: 80. },
        }],
        0.05,
    );
    for _ in 0..10 {
        b.advance(vec![], 0.05);
        if player(&b).unit.height == Height::Air {
            break;
        }
    }
    assert_eq!(player(&b).unit.height, Height::Air);
    b.advance_inputs(
        vec![Input::AutoCompanion {
            player: 1,
            card_id: companion,
        }],
        0.01,
    );
    assert_eq!(player(&b).data.companions[0].id, companion);
    for _ in 0..100 {
        b.advance(vec![], 0.05);
        if player(&b).unit.height == Height::Ground && !player(&b).unit.effective().block_cast {
            break;
        }
    }
    assert_eq!(player(&b).unit.height, Height::Ground);
    b.advance_inputs(
        vec![Input::AutoCompanion {
            player: 1,
            card_id: companion,
        }],
        0.01,
    );
    assert!(player(&b).data.companions.is_empty());
}
#[test]
fn auto_companion_uses_furthest_unoccupied_point_on_direction() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.card_definitions
        .get_mut("spell_copier")
        .unwrap()
        .max_cast_distance = Some(30.);
    let mut b = Battle::new(cfg);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
    let p = player_mut(&mut b);
    p.data.companion_elapsed = p.data.companion_duration;
    let card = p.data.companions[0].id;
    b.advance_inputs(
        vec![Input::AutoCompanion {
            player: 1,
            card_id: card,
        }],
        0.01,
    );
    let target = b
        .events
        .iter()
        .find_map(|e| match &e.event {
            crate::cards::CardEvent::PlayerCompanionAccepted(c) if c.instance_id == Some(card) => {
                Some(c.target)
            }
            _ => None,
        })
        .expect("automatic placement should find an open point");
    assert!(target.x < 70. && target.x > 69.99);
    assert_eq!(target.y, 80.);
}
#[test]
fn queued_auto_cast_resolves_target_when_dequeued() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    p.data.deck[1].kind = "biting_cat".into();
    p.data.deck[1].level = 18;
    let first = p.data.deck[0].id;
    let second = p.data.deck[1].id;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: first,
                target: Point { x: 150., y: 80. },
            },
            Input::AutoCard {
                player: 1,
                card_id: second,
            },
        ],
        0.01,
    );
    assert!(
        matches!(player(&b).data.queued_casts.front(),Some(player::QueuedCast::AutoCard(id)) if *id==second)
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 175., y: 60. };
    let mut accepted = None;
    for _ in 0..60 {
        b.advance(vec![], 0.05);
        for e in &b.events {
            if let crate::cards::CardEvent::PlayerCardAccepted(c, _) = &e.event {
                if c.instance_id == Some(second) {
                    accepted = Some(c.target);
                }
            }
        }
        if accepted.is_some() {
            break;
        }
    }
    assert_eq!(accepted, Some(Point { x: 175., y: 60. }));
}
#[test]
fn queued_flashback_reresolves_effect_identity_at_acceptance() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    cfg.player_max_health = 1000.;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 1.;
    p.data.deck[1].kind = "spell_copy".into();
    p.data.deck[1].level = 18;
    let first = p.data.deck[0].id;
    let flash = p.data.deck[1].id;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: first,
                target: Point { x: 150., y: 80. },
            },
            Input::AutoCard {
                player: 1,
                card_id: flash,
            },
        ],
        0.01,
    );
    assert!(
        matches!(player(&b).data.queued_casts.front(),Some(player::QueuedCast::AutoCard(id)) if *id==flash)
    );
    player_mut(&mut b).data.last_spell = Some(player::SpellRecord {
        kind: "explosive_firework".into(),
        level: 18,
        base_cost: 7.,
        echo_bonus: 0,
    });
    let mut accepted = None;
    for _ in 0..80 {
        b.advance(vec![], 0.05);
        for e in &b.events {
            if let crate::cards::CardEvent::PlayerCardAccepted(c, _) = &e.event {
                if c.instance_id == Some(flash) {
                    accepted = Some((c.effect_id.clone(), c.played_kind.clone()));
                }
            }
        }
        if accepted.is_some() {
            break;
        }
    }
    assert_eq!(
        accepted,
        Some(("explosive_firework".into(), "spell_copy".into()))
    );
}
#[test]
fn generated_cards_are_auto_cast_using_effect_identity_and_consumed_once() {
    for origin in ["randomized_book", "card_stealer"] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        cfg.player_max_health = 10000.;
        cfg.player_attack_range = 1.;
        cfg.test_companions = vec!["spell_copier".into()];
        cfg.test_card_levels.insert("spell_copier".into(), 18);
        if origin == "randomized_book" {
            cfg.card_definitions.retain(|k, _| {
                k == "randomized_book" || k == "exploding_sand" || k == "spell_copier"
            });
        }
        let mut b = Battle::new(cfg);
        if origin == "card_stealer" {
            let enemy = b
                .active
                .get_mut(&StateId(2))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            for card in enemy.data.deck.iter_mut().take(4) {
                card.kind = "explosive_firework".into();
                card.level = 18;
                card.cost = 7.;
            }
        }
        let p = player_mut(&mut b);
        p.data.deck[0].kind = origin.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        let id = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 50., y: 80. },
            }],
            0.05,
        );
        for _ in 0..80 {
            b.advance(vec![], 0.05);
        }
        if origin == "card_stealer" {
            player_mut(&mut b).data.deck.swap(0, 4);
        }
        let generated = player(&b).data.deck[0].clone();
        let effect = if origin == "randomized_book" {
            "exploding_sand"
        } else {
            "explosive_firework"
        };
        assert_eq!(generated.kind, effect);
        assert_eq!(generated.flags.get("one_shot"), Some(&true));
        let p = player_mut(&mut b);
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 30., y: 80. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        let spell_copier = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .unwrap()
            .0;
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: generated.id,
            }],
            0.01,
        );
        assert!(b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::PlayerCardAccepted(c,_) if c.instance_id==Some(generated.id)&&c.effect_id==effect)));
        assert!(!player(&b).data.deck.iter().any(|c| c.id == generated.id));
        let mana = player(&b).data.mana;
        let mut copied = false;
        for _ in 0..100 {
            b.advance(vec![], 0.05);
            copied|=b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.effect_id==effect&&c.source==spell_copier&&c.invocation==crate::cards::Invocation::Effect));
        }
        assert!(copied, "generated {effect} should be copied by SpellCopier");
        assert!(
            (player(&b).data.mana - mana).abs() < 1e-8,
            "copy must not charge the owner"
        );
    }
}
#[test]
fn formal_spells_enter_normal_auto_cast_flow() {
    for kind in [
        "randomized_book",
        "random_lightning",
        "circling_birds",
        "card_stealer",
        "speed_increasing_spell",
        "big_shield",
        "small_shield",
        "hiding_fog",
        "biting_cat",
        "explosive_firework",
        "bouncing_aoe",
        "disarming",
        "exploding_sand",
        "bouncing_dart",
        "area_heal",
        "healing_drip",
        "flying_broomstick",
    ] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 1.;
        let mut b = Battle::new(cfg);
        let cost = b.config.card_definitions[kind].base_cost;
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = cost;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: card,
            }],
            0.01,
        );
        assert!(b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::PlayerCardAccepted(c,_) if c.instance_id==Some(card)&&c.effect_id==kind)),"automatic cast rejected: {kind}");
        assert!(
            !player(&b).data.deck.iter().take(4).any(|c| c.id == card),
            "normal card rotation missing: {kind}"
        );
        let mut executed = false;
        for _ in 0..120 {
            b.advance(vec![], 0.05);
            executed |= b.events.iter().any(|e| matches!(&e.event, crate::cards::CardEvent::EffectExecuted(c) if c.instance_id == Some(card) && c.effect_id == kind));
            if executed {
                break;
            }
        }
        assert!(executed, "automatic effect never executed: {kind}");
    }
}
#[test]
fn auto_and_manual_spell_effects_match_for_same_authoritative_target() {
    for kind in [
        "randomized_book",
        "random_lightning",
        "circling_birds",
        "card_stealer",
        "speed_increasing_spell",
        "big_shield",
        "small_shield",
        "hiding_fog",
        "biting_cat",
        "explosive_firework",
        "bouncing_aoe",
        "disarming",
        "exploding_sand",
        "bouncing_dart",
        "area_heal",
        "healing_drip",
        "flying_broomstick",
    ] {
        let mut cfg = test_config();
        cfg.battle_seed = Some(7);
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 1.;
        cfg.player_max_health = 2000.;
        let mut automatic = Battle::new(cfg.clone());
        let mut manual = Battle::new(cfg);
        let mut ids = vec![];
        for b in [&mut automatic, &mut manual] {
            let cost = b.config.card_definitions[kind].base_cost;
            let p = player_mut(b);
            p.unit.dynamic.health = 1000.;
            p.data.deck[0].kind = kind.into();
            p.data.deck[0].level = 18;
            p.data.deck[0].cost = cost;
            ids.push(p.data.deck[0].id);
        }
        assert_eq!(ids[0], ids[1]);
        automatic.advance_inputs(
            vec![Input::AutoCard {
                player: 1,
                card_id: ids[0],
            }],
            0.01,
        );
        let target = automatic
            .events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::PlayerCardAccepted(c, _)
                    if c.instance_id == Some(ids[0]) =>
                {
                    Some(c.target)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("auto rejected {kind}"));
        manual.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: ids[1],
                target,
            }],
            0.01,
        );
        for tick in 0..160 {
            let a = serde_json::to_value(automatic.snapshot().for_player(1)).unwrap();
            let b = serde_json::to_value(manual.snapshot().for_player(1)).unwrap();
            assert_eq!(a, b, "{kind} differed at step {tick}");
            automatic.advance(vec![], 0.05);
            manual.advance(vec![], 0.05);
        }
    }
}
#[test]
fn visual_burst_keeps_newest_bounded_events() {
    let mut battle = empty();
    for _ in 0..4100 {
        battle.record_number("damage", Point { x: 1., y: 1. }, 1.);
    }
    let events = &battle.snapshot().visual_effects;
    assert_eq!(events.len(), 4096);
    assert_eq!(events.first().unwrap().id + 4095, events.last().unwrap().id);
}
#[test]
fn invalid_companion_construction_does_not_consume_slot_or_accept_event() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.card_definitions
        .get_mut("resource_painter")
        .unwrap()
        .levels
        .get_mut(&18)
        .unwrap()
        .insert("max_hp".into(), 0.);
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let id = p.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: id,
            target: Point { x: 50., y: 80. },
        }],
        0.,
    );
    assert_eq!(player(&b).data.companions[0].id, id);
    assert!(!b.events.iter().any(|e| matches!(
        &e.event,
        crate::cards::CardEvent::PlayerCompanionAccepted(_)
    )));
    assert_eq!(b.take_cast_rejections()[0].1[5], 1);
}
#[test]
fn rejected_casts_are_counted_locally_by_reason() {
    let mut cfg = test_config();
    cfg.mana_initial = 0.;
    let mut b = Battle::new(cfg);
    let card = player(&b).data.deck[0].id;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 80., y: 80. },
            },
            Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: -1., y: 80. },
            },
            Input::Cast {
                player: 1,
                card_id: 999999,
                target: Point { x: 80., y: 80. },
            },
        ],
        0.,
    );
    let records = b.take_cast_rejections();
    let counts = records.iter().find(|x| x.0 == 1).unwrap().1;
    assert_eq!((counts[0], counts[1], counts[2]), (1, 1, 1));
    assert!(b.take_cast_rejections().is_empty());
}
#[test]
fn equal_independent_damage_outcomes_are_not_deduplicated() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    b.insert_initial(Box::new(Fake::new(2, Action::Hit(target, 20.), &log)));
    b.insert_initial(Box::new(Fake::new(2, Action::Hit(target, 20.), &log)));
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.dynamic.health, 60.);
    assert_eq!(b.events.iter().filter(|e|matches!(e.event,crate::cards::CardEvent::DamageResolved{target:t,..} if t==target)).count(),2);
}
#[test]
fn persistent_effect_executes_event_once_per_state() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "random_lightning".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 75., y: 80. },
        }],
        0.05,
    );
    let mut events = 0;
    for _ in 0..80 {
        b.advance(vec![], 0.05);
        events+=b.events.iter().filter(|e| e.tick+1==b.tick && matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.effect_id=="random_lightning")).count();
    }
    assert_eq!(events, 1);
    assert!(b.active.values().any(|state| state
        .effect_context()
        .is_some_and(|c| c.effect_id == "random_lightning")));
}
#[test]
fn lightning_uses_fifteen_configured_strikes_and_preserves_movement() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.player_max_health = 5755.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(990), 0, Modifier::BlockAttack, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "random_lightning".into();
        p.data.deck[0].level = 18;
        let card = p.data.deck[0].id;
        let dt = 1. / hz as f64;
        b.advance_inputs(
            vec![
                Input::Move(Command {
                    player: 1,
                    target: Point { x: 90., y: 80. },
                }),
                Input::Cast {
                    player: 1,
                    card_id: card,
                    target: Point { x: 150., y: 80. },
                },
            ],
            dt,
        );
        assert!(player(&b).data.movement.is_some());
        for _ in 0..hz * 15 {
            b.advance(vec![], dt);
        }
        let snap = b.snapshot();
        let bolts: Vec<_> = snap
            .visual_effects
            .iter()
            .filter(|e| e.kind == "random_lightning")
            .collect();
        assert_eq!(bolts.len(), 15, "{hz} Hz");
        assert!((bolts[0].tick as f64 / hz as f64 - 1.0).abs() <= 0.05 + 2.0 * dt);
        let intervals = [
            1., 1., 0.8, 0.8, 0.8, 0.6, 0.6, 0.6, 0.4, 0.4, 0.4, 0.3, 0.3, 1.,
        ];
        for i in 0..14 {
            assert!(
                ((bolts[i + 1].tick - bolts[i].tick) as f64 / hz as f64 - intervals[i]).abs()
                    <= dt + 1e-8
            );
        }
        assert!((player(&b).unit.dynamic.position.x - 90.).abs() < 1e-6);
        assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 5005.);
        assert!(
            (b.active[&StateId(2)]
                .unit()
                .unwrap()
                .effective()
                .healing_taken_multiplier
                - 1.)
                .abs()
                < 1e-9
        );
    }
}
#[test]
fn lightning_five_kills_then_hits_all_visible_enemies() {
    let mut cfg = test_config();
    cfg.player_max_health = 5755.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(990), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(991), 0, Modifier::Invisible, false);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "random_lightning".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    let log = Log::default();
    for expected in [50., 55., 60., 65., 70.] {
        let mut mob = Fake::new(0, Action::Nothing, &log).unit(1., false);
        mob.unit.as_mut().unwrap().team = Team::B;
        let id = b.insert_initial(Box::new(mob));
        for _ in 0..60 {
            if !b.active.contains_key(&id) {
                break;
            }
            b.advance(vec![], 0.05);
        }
        assert!(!b.active.contains_key(&id));
        assert!(b
            .snapshot()
            .visual_effects
            .iter()
            .any(|e| e.kind == "damage" && e.amount == expected));
        b.advance(vec![], 0.05);
    }
    let mut ids = vec![];
    for x in [170., 190.] {
        let mut mob = Fake::new(0, Action::Nothing, &log).unit(500., false);
        let u = mob.unit.as_mut().unwrap();
        u.team = Team::B;
        u.dynamic.position = Point { x, y: 80. };
        ids.push(b.insert_initial(Box::new(mob)));
    }
    let mut hidden = Fake::new(0, Action::Nothing, &log).unit(500., false);
    hidden.unit.as_mut().unwrap().team = Team::B;
    hidden
        .unit
        .as_mut()
        .unwrap()
        .modifiers
        .register(StateId(900), 0, Modifier::Invisible, false);
    let hidden_id = b.insert_initial(Box::new(hidden));
    for _ in 0..60 {
        if ids
            .iter()
            .all(|id| b.active[id].unit().unwrap().dynamic.health < 500.)
        {
            break;
        }
        b.advance(vec![], 0.05);
    }
    assert!(ids
        .iter()
        .all(|id| b.active[id].unit().unwrap().dynamic.health == 425.));
    assert_eq!(b.active[&hidden_id].unit().unwrap().dynamic.health, 500.);
    assert!(
        (b.active[&ids[0]]
            .unit()
            .unwrap()
            .effective()
            .healing_taken_multiplier
            - 0.4)
            .abs()
            < 1e-9
    );
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 5755.);
}
#[test]
fn lightning_loses_strikes_with_no_visible_target_without_catchup() {
    let mut cfg = test_config();
    cfg.player_max_health = 5755.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(990), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(991), 0, Modifier::Invisible, false);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "random_lightning".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    for _ in 0..46 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 5755.);
    assert!(!b
        .snapshot()
        .visual_effects
        .iter()
        .any(|e| e.kind == "random_lightning"));
    assert_eq!(
        b.snapshot()
            .visual_effects
            .iter()
            .filter(|e| e.kind == "lightning_miss")
            .count(),
        2
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(991));
    for _ in 0..260 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(
        b.snapshot()
            .visual_effects
            .iter()
            .filter(|e| e.kind == "random_lightning")
            .count(),
        13
    );
}
#[test]
fn lightning_records_history_and_flashback_reuses_effect() {
    let mut cfg = test_config();
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "random_lightning".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 6.;
    p.data.deck[1].kind = "spell_copy".into();
    p.data.deck[1].level = 18;
    let card = p.data.deck[0].id;
    let flash = p.data.deck[1].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 100., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    assert_eq!(
        player(&b).data.last_spell.as_ref().unwrap().kind,
        "random_lightning"
    );
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: flash,
            target: Point { x: 100., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let n = b
        .active
        .values()
        .chain(b.pending.values())
        .filter_map(|s| s.effect_context())
        .filter(|c| c.effect_id == "random_lightning")
        .count();
    assert_eq!(n, 2);
    assert!((player(&b).data.mana - 7.).abs() < 0.01);
}
#[test]
fn lightning_continues_after_caster_death_and_keeps_result() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(990), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "random_lightning".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 100., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    let result = b.result;
    assert_eq!(result, Some(BattleResult::Winner { player_id: 2 }));
    for _ in 0..60 {
        b.advance(vec![], 0.05);
    }
    assert!(b.active[&StateId(2)].unit().unwrap().dynamic.health < 5755.);
    assert_eq!(b.result, result);
}
#[test]
fn lightning_healing_reduction_refreshes_without_compounding_and_rounds_observed_example() {
    let mut cfg = test_config();
    cfg.player_max_health = 5755.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(990), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "random_lightning".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    for _ in 0..100 {
        b.advance(vec![], 0.05);
    }
    let target = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    assert!((target.effective().healing_taken_multiplier - 0.4).abs() < 1e-9);
    let before = target.dynamic.health;
    target.heal(64.);
    assert_eq!(target.dynamic.health - before, 26.);
    target
        .modifiers
        .register(StateId(800), 0, Modifier::LightningHealingTaken(0.4), false);
    assert!((target.effective().healing_taken_multiplier - 0.4).abs() < 1e-9);
    target.modifiers.remove_source(StateId(800));
    for _ in 0..220 {
        b.advance(vec![], 0.05);
    }
    let target = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    assert_eq!(target.effective().healing_taken_multiplier, 1.);
    let before = target.dynamic.health;
    target.heal(64.);
    assert_eq!(target.dynamic.health - before, 64.);
}
#[test]
fn broom_cleanses_stops_move_flies_then_unlocks_at_each_tick_rate() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(990), 0, Modifier::BlockAttack, false);
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "flying_broomstick".into();
        p.data.deck[0].level = 18;
        let card = p.data.deck[0].id;
        let dt = 1. / hz as f64;
        b.advance_inputs(
            vec![Input::Move(Command {
                player: 1,
                target: Point { x: 90., y: 80. },
            })],
            dt,
        );
        {
            let p = b
                .active
                .get_mut(&StateId(1))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            assert!(p.data.movement.is_some());
            p.unit
                .modifiers
                .register(StateId(800), 0, Modifier::BlockMove, true);
            p.unit
                .modifiers
                .register(StateId(801), 0, Modifier::MoveSpeed(0.5), true);
        }
        let start = player(&b).unit.dynamic.position;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 90., y: 80. },
            }],
            dt,
        );
        assert!(player(&b).data.movement.is_none());
        for _ in 0..5 {
            b.advance(vec![], dt);
            if player(&b).unit.height == Height::Air {
                break;
            }
        }
        assert_eq!(player(&b).unit.height, Height::Air);
        assert!(player(&b).unit.effective().block_cast);
        assert_eq!(player(&b).unit.effective().move_speed_multiplier, 1.);
        let next_card = player(&b).data.deck[0].id;
        let mana = player(&b).data.mana;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: next_card,
                target: Point { x: 90., y: 80. },
            }],
            dt,
        );
        assert_eq!(player(&b).data.deck[0].id, next_card);
        assert!((player(&b).data.mana - mana).abs() < 1e-8);
        b.advance_inputs(
            vec![Input::Move(Command {
                player: 1,
                target: Point { x: 10., y: 10. },
            })],
            dt,
        );
        assert!(player(&b).data.movement.is_none());
        for _ in 0..hz * 2 {
            if player(&b).unit.height == Height::Ground {
                break;
            }
            b.advance(vec![], dt);
        }
        assert_eq!(player(&b).unit.height, Height::Ground);
        assert!(
            player(&b).unit.effective().block_cast,
            "landing recovery keeps casting locked"
        );
        for _ in 0..hz {
            b.advance(vec![], dt);
        }
        assert!(!player(&b).unit.effective().block_cast);
        assert!(player(&b).unit.dynamic.position.distance(start) < 1e-7);
    }
}
#[test]
fn broom_flight_immunity_cancels_existing_forced_movement_without_negating_damage() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut battle = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            battle
                .active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(990), 0, Modifier::BlockAttack, false);
        }
        let p = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "flying_broomstick".into();
        p.data.deck[0].level = 18;
        let card = p.data.deck[0].id;
        let dt = 1. / hz as f64;
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 90., y: 80. },
            }],
            dt,
        );
        for _ in 0..10 {
            if player(&battle).unit.height == Height::Air {
                break;
            }
            battle.advance(vec![], dt);
        }
        assert_eq!(player(&battle).unit.height, Height::Air);
        assert!(player(&battle).unit.effective().control_immune);
        let from = player(&battle).unit.dynamic.position;
        let forced = battle.insert_initial(Box::new(
            crate::movement::ForcedMove::new(StateId(1), from, Point { x: 0., y: 0. }, 1.).unwrap(),
        ));
        let log = Log::default();
        battle.insert_initial(Box::new(Fake::new(2, Action::Hit(StateId(1), 10.), &log)));
        let hp = player(&battle).unit.dynamic.health;
        battle.advance(vec![], dt);
        assert_eq!(player(&battle).unit.dynamic.health, hp - 10.);
        assert!(!battle.active.contains_key(&forced));
        assert!(player(&battle).unit.dynamic.position.y > 50.);
        for _ in 0..100 {
            battle.advance(vec![], dt);
            if player(&battle).unit.height == Height::Ground {
                break;
            }
        }
        assert_eq!(player(&battle).unit.height, Height::Ground);
        assert!(!player(&battle).unit.effective().control_immune);
    }
}
#[test]
fn broom_path_and_landing_are_identical_with_preexisting_force() {
    fn run(force: bool) -> (Vec<(f64, f64, Height)>, f64) {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(990), 0, Modifier::BlockAttack, false);
        }
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 75., y: 80. };
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "flying_broomstick".into();
        p.data.deck[0].level = 18;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 100., y: 80. },
            }],
            0.05,
        );
        // Install a force before the broom State begins its Grade 2 flight.
        if force {
            let p = player(&b).unit.dynamic.position;
            b.insert_initial(Box::new(
                crate::movement::ForcedMove::new(StateId(1), p, Point { x: 0., y: 0. }, 2.)
                    .unwrap(),
            ));
        }
        let mut positions = Vec::new();
        for _ in 0..35 {
            b.advance(vec![], 0.05);
            let u = &player(&b).unit;
            positions.push((u.dynamic.position.x, u.dynamic.position.y, u.height));
        }
        (
            positions,
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
        )
    }
    let baseline = run(false);
    let interrupted = run(true);
    assert_eq!(baseline, interrupted);
    assert_eq!(baseline.1, test_config().player_max_health - 126.);
}
#[test]
fn one_tick_broom_flight_blocks_already_pending_force_without_recovery_immunity() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(990), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "flying_broomstick".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    let start = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point {
                x: start.x + 0.01,
                y: start.y,
            },
        }],
        0.05,
    );
    let forced = b.insert_initial(Box::new(
        crate::movement::ForcedMove::new(StateId(1), start, Point { x: 0., y: 0. }, 1.).unwrap(),
    ));
    b.advance(vec![], 0.05);
    assert!(!b.active.contains_key(&forced));
    assert!(player(&b).unit.dynamic.position.distance(start) < 1e-6);
    assert_eq!(player(&b).unit.height, Height::Ground);
    assert!(!player(&b).unit.effective().control_immune);
    assert!(player(&b).unit.effective().block_cast);
}
#[test]
fn cat_and_one_tick_broom_start_together_do_not_leave_delayed_pull() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(990), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "flying_broomstick".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    let start = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point {
                x: start.x + 0.01,
                y: start.y,
            },
        }],
        0.05,
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = start;
    let mut values = b.config.card_definitions["biting_cat"].parameters.clone();
    for (key, val) in [
        ("hit1", 0.001),
        ("switch2", 0.002),
        ("lock2", 0.002),
        ("hit2", 0.003),
        ("lock3", 0.003),
        ("hit3", 0.004),
    ] {
        values.insert(key.into(), val);
    }
    let ctx = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "biting_cat".into(),
        played_kind: "biting_cat".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "biting_cat".into(),
        values,
        level: 18,
        source: StateId(2),
        owner: 2,
        team: Team::B,
        target: start,
        origin: Some(start),
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    b.insert_initial(crate::cards::execute(ctx).unwrap());
    let hp = player(&b).unit.dynamic.health;
    b.advance(vec![], 0.05);
    assert!(player(&b).unit.dynamic.health < hp);
    assert!(player(&b).unit.dynamic.position.distance(start) < 1e-6);
    assert!(!player(&b).unit.effective().control_immune);
    assert!(!b
        .pending
        .values()
        .any(|s| s.as_any().is::<crate::movement::ForcedMove>()));
    b.advance(vec![], 0.05);
    assert!(player(&b).unit.dynamic.position.distance(start) < 1e-6);
}
#[test]
fn cat_third_stage_damages_broom_rider_without_pull() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_max_health = 5755.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(990), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "flying_broomstick".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 100., y: 80. },
        }],
        0.05,
    );
    for _ in 0..10 {
        if player(&b).unit.height == Height::Air {
            break;
        }
        b.advance(vec![], 0.05);
    }
    assert!(player(&b).unit.effective().control_immune);
    let position = player(&b).unit.dynamic.position;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = position;
    let def = &b.config.card_definitions["biting_cat"];
    let mut values = def.parameters.clone();
    for (key, val) in [
        ("hit1", 0.05),
        ("switch2", 0.1),
        ("lock2", 0.1),
        ("hit2", 0.15),
        ("lock3", 0.15),
        ("hit3", 0.2),
    ] {
        values.insert(key.into(), val);
    }
    let ctx = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "biting_cat".into(),
        played_kind: "biting_cat".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "biting_cat".into(),
        values,
        level: 18,
        source: StateId(2),
        owner: 2,
        team: Team::B,
        target: position,
        origin: Some(position),
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    b.enqueue(crate::cards::execute(ctx).unwrap());
    let hp = player(&b).unit.dynamic.health;
    for _ in 0..5 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(hp - player(&b).unit.dynamic.health, 1252.);
    assert!(b
        .snapshot()
        .visual_effects
        .iter()
        .any(|v| v.kind == "cat_impact" && v.amount == 3.));
    assert!(!b
        .active
        .values()
        .chain(b.pending.values())
        .any(|s| s.as_any().is::<crate::movement::ForcedMove>()));
    assert!(player(&b).unit.effective().control_immune);
}
#[test]
fn broom_finishes_after_terminal_result_without_lingering_immunity() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "flying_broomstick".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 100., y: 80. },
        }],
        0.05,
    );
    for _ in 0..10 {
        if player(&b).unit.height == Height::Air {
            break;
        }
        b.advance(vec![], 0.05);
    }
    assert!(player(&b).unit.effective().control_immune);
    b.result = Some(BattleResult::Winner { player_id: 2 });
    for _ in 0..40 {
        b.advance_inputs(
            vec![Input::Move(Command {
                player: 1,
                target: Point { x: 0., y: 0. },
            })],
            0.05,
        );
    }
    assert_eq!(b.result, Some(BattleResult::Winner { player_id: 2 }));
    assert_eq!(player(&b).unit.height, Height::Ground);
    assert!(!player(&b).unit.effective().control_immune);
    assert!(!player(&b).unit.effective().block_cast);
    assert!(!b
        .active
        .values()
        .any(|state| state.action_lock_owner() == Some(StateId(1))));
}
#[test]
fn broom_mounted_rejection_does_not_consume_card_or_mana() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "flying_broomstick".into();
    p.data.deck[0].level = 18;
    p.unit
        .modifiers
        .register(StateId(900), 0, Modifier::Mounted, false);
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 90., y: 80. },
        }],
        0.01,
    );
    assert_eq!(player(&b).data.deck[0].id, card);
    assert_eq!(player(&b).data.mana, 10.);
}
#[test]
fn broom_sweeps_in_world_order_and_hits_each_enemy_only_once() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(990), 0, Modifier::BlockAttack, false);
        }
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 190., y: 150. };
        let log = Log::default();
        let mut ids = vec![];
        for x in [76., 90.] {
            let mut f = Fake::new(0, Action::Nothing, &log).unit(500., false);
            let u = f.unit.as_mut().unwrap();
            u.team = Team::B;
            u.dynamic.position = Point { x, y: 80. };
            ids.push(b.insert_initial(Box::new(f)));
        }
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "flying_broomstick".into();
        p.data.deck[0].level = 18;
        let card = p.data.deck[0].id;
        let dt = 1. / hz as f64;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 90., y: 80. },
            }],
            dt,
        );
        for _ in 0..hz * 2 {
            b.advance(vec![], dt);
        }
        assert_eq!(b.active[&ids[0]].unit().unwrap().dynamic.health, 374.);
        assert_eq!(b.active[&ids[1]].unit().unwrap().dynamic.health, 443.);
        let snap = b.snapshot();
        for amount in [126., 57.] {
            assert_eq!(
                snap.visual_effects
                    .iter()
                    .filter(|v| v.kind == "damage" && v.amount == amount)
                    .count(),
                1
            );
        }
    }
}
#[test]
fn broom_simultaneous_contacts_are_deterministic() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 190., y: 150. };
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(990), 0, Modifier::BlockAttack, false);
    }
    let log = Log::default();
    let mut ids = vec![];
    for _ in 0..2 {
        let mut mob = Fake::new(0, Action::Nothing, &log).unit(500., false);
        mob.unit.as_mut().unwrap().team = Team::B;
        mob.unit.as_mut().unwrap().dynamic.position = Point { x: 76., y: 80. };
        ids.push(b.insert_initial(Box::new(mob)));
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "flying_broomstick".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 90., y: 80. },
        }],
        0.05,
    );
    for _ in 0..30 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&ids[0]].unit().unwrap().dynamic.health, 374.);
    assert_eq!(b.active[&ids[1]].unit().unwrap().dynamic.health, 443.);
}
#[test]
fn broom_cleanup_restores_height_and_controls_after_external_clear_or_death() {
    for death in [false, true] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "flying_broomstick".into();
        p.data.deck[0].level = 18;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 100., y: 80. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        assert_eq!(player(&b).unit.height, Height::Air);
        assert!(player(&b).unit.effective().block_cast);
        let id = *b
            .active
            .iter()
            .find(|(_, s)| {
                s.effect_context()
                    .is_some_and(|c| c.effect_id == "flying_broomstick")
            })
            .unwrap()
            .0;
        if death {
            b.active
                .get_mut(&StateId(1))
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .health = 0.;
            b.advance(vec![], 0.05);
        } else {
            b.finish(id);
        }
        for _ in 0..3 {
            b.advance(vec![], 0.05);
        }
        assert_eq!(player(&b).unit.height, Height::Ground);
        assert!(!player(&b).unit.effective().block_cast);
        assert!(!b
            .active
            .values()
            .any(|s| s.action_lock_owner() == Some(StateId(1))));
    }
}
#[test]
fn resource_painter_collision_commits_after_higher_grades_observe_old_position() {
    struct Probe {
        target: StateId,
        seen: Arc<Mutex<Option<Point>>>,
    }
    impl State for Probe {
        fn grade(&self) -> Grade {
            Grade(1)
        }
        fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
            *self.seen.lock().unwrap() = view.get(self.target).and_then(|s| s.position());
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
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 75., y: 80. },
        }],
        0.01,
    );
    b.advance(vec![], 0.01);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("resource_painter"))
        .unwrap()
        .0;
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 58., y: 80. };
    let seen = Arc::new(Mutex::new(None));
    b.insert_initial(Box::new(Probe {
        target: id,
        seen: seen.clone(),
    }));
    b.advance(vec![], 0.1);
    assert_eq!(*seen.lock().unwrap(), Some(Point { x: 58., y: 80. }));
    assert!(b.active[&id].unit().unwrap().dynamic.position.x > 58.);
}
#[test]
fn forced_resource_painter_movement_wins_and_separation_resumes_afterward() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 75., y: 80. },
        }],
        0.01,
    );
    b.advance(vec![], 0.01);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("resource_painter"))
        .unwrap()
        .0;
    let start = Point { x: 58., y: 80. };
    let end = Point { x: 52., y: 80. };
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = start;
    b.insert_initial(Box::new(
        crate::movement::ForcedMove::new(id, start, end, 0.1).unwrap(),
    ));
    b.advance(vec![], 0.1);
    assert_eq!(b.active[&id].unit().unwrap().dynamic.position, end);
    let before = b.active[&id].unit().unwrap().dynamic.position;
    b.advance(vec![], 0.1);
    assert!(b.active[&id].unit().unwrap().dynamic.position.x > before.x);
}
#[test]
fn anonymous_stationary_unit_blocks_bodies_but_rejects_skill_displacement() {
    struct Fixed(Unit);
    impl State for Fixed {
        fn grade(&self) -> Grade {
            UNIT_GRADE
        }
        fn unit(&self) -> Option<&Unit> {
            Some(&self.0)
        }
        fn unit_mut(&mut self) -> Option<&mut Unit> {
            Some(&mut self.0)
        }
        fn collision_profile(
            &self,
            _: crate::collision::Parameters,
        ) -> Option<crate::collision::Profile> {
            Some(crate::collision::Profile {
                radius: 5.,
                placement_radius: Some(5.),
                separates: false,
                accepts_displacement: false,
                special_stationary: true,
            })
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
    let mut b = Battle::new(test_config());
    let p = b.active[&StateId(1)].unit().unwrap();
    let fixed = Unit {
        base: p.base,
        dynamic: UnitDynamic {
            position: Point { x: 58., y: 80. },
            facing: 0.,
            health: 100.,
        },
        modifiers: Modifiers::default(),
        team: Team::A,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    };
    let id = b.insert_initial(Box::new(Fixed(fixed)));
    b.advance(vec![], 0.1);
    assert_eq!(player(&b).unit.dynamic.position, Point { x: 50., y: 80. });
    b.insert_initial(Box::new(
        crate::movement::ForcedMove::new(
            id,
            Point { x: 58., y: 80. },
            Point { x: 80., y: 80. },
            1.,
        )
        .unwrap(),
    ));
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 90., y: 80. },
        })],
        0.1,
    );
    assert_eq!(
        b.active[&id].unit().unwrap().dynamic.position,
        Point { x: 58., y: 80. }
    );
    assert_eq!(player(&b).unit.dynamic.position, Point { x: 50., y: 80. });
    struct DirectPush(StateId);
    impl State for DirectPush {
        fn grade(&self) -> Grade {
            Grade(2)
        }
        fn step(&self, _: StateId, _: &BattleView<'_>) -> Outcome {
            Outcome {
                operations: vec![TargetOperation {
                    target: self.0,
                    operation: Modification::ForcePosition {
                        from: Point { x: 58., y: 80. },
                        to: Point { x: 80., y: 80. },
                        progress: 1.,
                        bounds: crate::movement::ForceBounds::Battlefield,
                        stop_at_boundary: false,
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
    b.insert_initial(Box::new(DirectPush(id)));
    b.advance(vec![], 0.1);
    assert_eq!(
        b.active[&id].unit().unwrap().dynamic.position,
        Point { x: 58., y: 80. }
    );
}
#[test]
fn collision_radius_is_independent_of_hit_radius() {
    let mut b = Battle::new(test_config());
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .hit_radius = 100.;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 61., y: 80. };
    b.advance(vec![], 0.01);
    assert_eq!(
        b.active[&StateId(1)].unit().unwrap().dynamic.position,
        Point { x: 50., y: 80. }
    );
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.position,
        Point { x: 61., y: 80. }
    );
}
#[test]
fn configured_collision_radius_changes_runtime_separation() {
    let mut cfg = test_config();
    cfg.collision.wizard_radius = 6.;
    let mut b = Battle::new(cfg);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 61., y: 80. };
    b.advance(vec![], 0.1);
    assert!(b.active[&StateId(1)].unit().unwrap().dynamic.position.x < 50.);
    assert!(b.active[&StateId(2)].unit().unwrap().dynamic.position.x > 61.);
}
#[test]
fn collision_positions_remain_inside_world_at_edge() {
    let mut b = Battle::new(test_config());
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 0., y: 0. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 1., y: 0. };
    for _ in 0..60 {
        b.advance(vec![], 1. / 60.);
    }
    for state in b.active.values() {
        if let Some(unit) = state.unit() {
            let p = unit.dynamic.position;
            assert!(
                p.x.is_finite()
                    && p.y.is_finite()
                    && p.x >= 0.
                    && p.y >= 0.
                    && p.x <= 200.
                    && p.y <= 160.
            );
        }
    }
    assert_eq!(b.active[&StateId(1)].unit().unwrap().dynamic.position.x, 0.);
    assert!(b.active[&StateId(2)].unit().unwrap().dynamic.position.x > 1.);
}
#[test]
fn collision_preview_metadata_uses_authoritative_configuration() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.collision.resource_painter_radius = 7.;
    cfg.collision.wizard_placement_radius = 4.;
    let battle = Battle::new(cfg);
    let snap = serde_json::to_value(battle.snapshot().for_player(1)).unwrap();
    assert_eq!(snap["players"][0]["placement_radius"], 4.);
    assert_eq!(snap["private"]["companion_spawn_radius"], 7.);
    assert!(snap["private"]["companion"].is_object());
}
#[test]
fn high_grade_control_recomputes_both_sides_of_collision_together() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 75., y: 80. },
        }],
        0.01,
    );
    b.advance(vec![], 0.01);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 60., y: 80. };
    let log = Arc::new(Mutex::new(Vec::new()));
    b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(id, 7, Modifier::BlockMove, false),
        &log,
    )));
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 90., y: 80. },
        })],
        0.1,
    );
    let a = player(&b).unit.dynamic.position.x;
    let c = b.active[&id].unit().unwrap().dynamic.position.x;
    assert!(
        (a - 51.75).abs() < 1e-8 && (c - 61.75).abs() < 1e-8,
        "{a} {c}"
    );
}
#[test]
fn high_grade_move_control_stops_spell_copier_on_same_tick() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 75., y: 80. },
        }],
        0.01,
    );
    b.advance(vec![], 0.01);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 70., y: 80. };
    let log = Arc::new(Mutex::new(Vec::new()));
    b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(id, 7, Modifier::BlockMove, false),
        &log,
    )));
    b.advance(vec![], 0.1);
    assert_eq!(
        b.active[&id].unit().unwrap().dynamic.position,
        Point { x: 70., y: 80. }
    );
}
#[test]
fn spell_copier_autonomous_intent_pushes_real_resource_painter() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into(), "resource_painter".into()];
    for kind in ["spell_copier", "resource_painter"] {
        cfg.test_card_levels.insert(kind.into(), 18);
    }
    let mut battle = Battle::new(cfg);
    for target in [Point { x: 25., y: 20. }, Point { x: 80., y: 20. }] {
        let player = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        player.data.companion_elapsed = player.data.companion_duration;
        let card = player.data.companions[0].id;
        battle.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: card,
                target,
            }],
            0.01,
        );
        battle.advance(vec![], 0.01);
    }
    let hero = *battle
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    let resource_painter = *battle
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("resource_painter"))
        .unwrap()
        .0;
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 10., y: 80. };
    battle
        .active
        .get_mut(&hero)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 60., y: 80. };
    battle
        .active
        .get_mut(&resource_painter)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 70., y: 80. };
    battle.advance(vec![], 0.1);
    let hp = battle.active[&hero].unit().unwrap().dynamic.position;
    let lp = battle.active[&resource_painter].unit().unwrap().dynamic.position;
    assert!(hp.x > 60. && hp.x < 61.5 && lp.x > 70., "{hp:?} {lp:?}");
}
#[test]
fn actual_moving_player_pushes_resource_painter_without_extra_move_cards() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 75., y: 80. },
        }],
        0.01,
    );
    b.advance(vec![], 0.01);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("resource_painter"))
        .unwrap()
        .0;
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 60., y: 80. };
    let before = player(&b).data.move_cards;
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 90., y: 80. },
        })],
        0.1,
    );
    let owner = player(&b).unit.dynamic.position;
    let target = b.active[&id].unit().unwrap().dynamic.position;
    assert!(
        (owner.x - 51.75).abs() < 1e-9 && (target.x - 61.75).abs() < 1e-9,
        "{owner:?} {target:?}"
    );
    assert_eq!(player(&b).data.move_cards, before);
}
#[test]
fn afterimage_blocks_companion_placement_until_defeated() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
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
    let position = Point { x: 80., y: 80. };
    let ghost = b.insert_initial(Box::new(crate::cards::afterimage::Afterimage::new(
        position,
        Team::A,
        StateId(1),
        10.,
        4.,
        350.,
        3.5,
    )));
    let snapshot = serde_json::to_value(b.snapshot()).unwrap();
    assert!(snapshot["projectiles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == ghost.0 && p["placement_radius"] == 4.));
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: position,
        }],
        1. / 60.,
    );
    assert_eq!(player(&b).data.companions[0].id, card);
    assert!(b
        .active
        .get_mut(&ghost)
        .unwrap()
        .damage_auxiliary(1., Some(StateId(2))));
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: position,
        }],
        1. / 60.,
    );
    assert!(b
        .pending
        .values()
        .any(|s| s.unit_visual_name() == Some("resource_painter")));
    assert!(player(&b).data.companions.is_empty());
}
#[test]
fn companion_placement_observes_wizard_occupancy_before_consumption() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 55., y: 80. },
        }],
        1. / 60.,
    );
    assert!(b
        .pending
        .values()
        .all(|s| s.unit_visual_name() != Some("resource_painter")));
    assert_eq!(player(&b).data.companions[0].id, card);
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 60., y: 80. },
        }],
        1. / 60.,
    );
    assert!(b
        .pending
        .values()
        .any(|s| s.unit_visual_name() == Some("resource_painter")));
    assert!(player(&b).data.companions.is_empty());
}
#[test]
fn collision_moves_actual_player_and_stationary_companions() {
    for kind in ["resource_painter", "spell_copier"] {
        let mut cfg = test_config();
        cfg.test_companions = vec![kind.into()];
        cfg.test_card_levels.insert(kind.into(), 18);
        let mut battle = Battle::new(cfg);
        let player = battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        player.data.companion_elapsed = player.data.companion_duration;
        let card = player.data.companions[0].id;
        battle.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: card,
                target: Point { x: 80., y: 60. },
            }],
            1. / 60.,
        );
        battle.advance(vec![], 1. / 60.);
        let companion = *battle
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some(kind))
            .unwrap()
            .0;
        battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 50., y: 80. };
        battle
            .active
            .get_mut(&companion)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 58., y: 80. };
        // Freeze only autonomous movement, not eligibility for body displacement.
        battle
            .active
            .get_mut(&companion)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockMove, false);
        battle.advance(vec![], 1. / 60.);
        let a = battle.active[&StateId(1)].unit().unwrap().dynamic.position;
        let b = battle.active[&companion].unit().unwrap().dynamic.position;
        assert!(a.x < 50. && b.x > 58., "{kind}: {a:?} {b:?}");
    }
}
#[test]
fn companion_cast_range_is_authoritative_and_per_card() {
    let defaults = BattleConfig::default();
    assert_eq!(
        defaults.card_definitions["spell_copier"].max_cast_distance,
        Some(30.)
    );
    assert_eq!(
        defaults.card_definitions["resource_painter"].max_cast_distance,
        Some(60.)
    );
    for (kind, range, player_id, origin, target, expected) in [
        (
            "resource_painter",
            Some(30.),
            1,
            Point { x: 50., y: 80. },
            Point { x: 65., y: 80. },
            Point { x: 65., y: 80. },
        ),
        (
            "resource_painter",
            Some(30.),
            1,
            Point { x: 50., y: 80. },
            Point { x: 80., y: 80. },
            Point { x: 80., y: 80. },
        ),
        (
            "resource_painter",
            Some(30.),
            1,
            Point { x: 75., y: 80. },
            Point { x: 180., y: 80. },
            Point { x: 105., y: 80. },
        ),
        (
            "spell_copier",
            Some(60.),
            1,
            Point { x: 50., y: 80. },
            Point { x: 110., y: 80. },
            Point { x: 110., y: 80. },
        ),
        (
            "resource_painter",
            None,
            1,
            Point { x: 50., y: 80. },
            Point { x: 190., y: 80. },
            Point { x: 190., y: 80. },
        ),
        (
            "resource_painter",
            Some(30.),
            2,
            Point { x: 150., y: 80. },
            Point { x: 30., y: 80. },
            Point { x: 120., y: 80. },
        ),
        (
            "resource_painter",
            Some(60.),
            1,
            Point { x: 190., y: 80. },
            Point { x: 300., y: 80. },
            Point { x: 200., y: 80. },
        ),
    ] {
        let mut cfg = test_config();
        cfg.test_companions = vec![kind.into()];
        cfg.test_card_levels.insert(kind.into(), 18);
        cfg.card_definitions
            .get_mut(kind)
            .unwrap()
            .max_cast_distance = range;
        let mut b = Battle::new(cfg);
        let p = b
            .active
            .get_mut(&StateId(player_id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = origin;
        p.data.companion_elapsed = p.data.companion_duration;
        let id = p.data.companions[0].id;
        assert_eq!(
            p.data
                .snapshot(&b.config)
                .companion
                .unwrap()
                .max_cast_distance,
            range
        );
        b.advance_inputs(
            vec![Input::Companion {
                player: player_id as usize,
                card_id: id,
                target,
            }],
            0.01,
        );
        let c = b
            .pending
            .values()
            .find(|s| s.unit_visual_name() == Some(kind))
            .expect("accepted");
        let pos = c.position().unwrap();
        assert!(pos.distance(expected) < 1e-8, "{pos:?} != {expected:?}");
        assert!(range.is_none_or(|r| pos.distance(origin) <= r + 1e-8));
        assert!(b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::PlayerCompanionAccepted(c) if c.target==pos)));
    }
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.card_definitions
        .get_mut("resource_painter")
        .unwrap()
        .max_cast_distance = Some(30.);
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let id = p.data.companions[0].id;
    p.data
        .queued_casts
        .push_back(player::QueuedCast::Companion(id, Point { x: 180., y: 80. }));
    p.unit.dynamic.position = Point { x: 75., y: 80. };
    b.advance(vec![], 0.01);
    let pos = b
        .pending
        .values()
        .find(|s| s.unit_visual_name() == Some("resource_painter"))
        .unwrap()
        .position()
        .unwrap();
    assert_eq!(pos, Point { x: 105., y: 80. });
}
#[test]
fn spell_copier_spawn_windup_blocks_movement_and_attack_until_end() {
    for enemy_x in [80., 150.] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["spell_copier".into()];
        cfg.test_card_levels.insert("spell_copier".into(), 18);
        cfg.card_definitions
            .get_mut("spell_copier")
            .unwrap()
            .parameters
            .insert("spawn_windup".into(), 1.);
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: enemy_x, y: 80. };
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
                target: Point { x: 40., y: 80. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        let id = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .unwrap()
            .0;
        for _ in 0..18 {
            b.advance(vec![], 0.05);
            assert_eq!(b.active[&id].position().unwrap(), Point { x: 40., y: 80. });
            assert!(!b
                .active
                .values()
                .chain(b.pending.values())
                .any(|s| s.as_any().is::<crate::projectile::Projectile>()));
        }
        for _ in 0..8 {
            b.advance(vec![], 0.05);
        }
        if enemy_x == 150. {
            assert!(b.active[&id].position().unwrap().x > 40.);
        } else {
            assert!(b
                .active
                .values()
                .chain(b.pending.values())
                .any(|s| s.as_any().is::<crate::projectile::Projectile>()));
        }
    }
}
#[test]
fn spell_copier_copies_accepted_spell_during_spawn_windup() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.card_definitions
        .get_mut("spell_copier")
        .unwrap()
        .parameters
        .insert("spawn_windup".into(), 1.);
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    p.data.deck[0].kind = "circling_birds".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    let start = b.active[&id].position().unwrap();
    assert!(b
        .snapshot()
        .units
        .iter()
        .any(|u| u.id == id.0 && u.owner == Some(1)));
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    let (cooldown, copying) = b.active[&id].unit_visual_status().unwrap();
    assert!(copying && cooldown > 7.9);
    for _ in 0..26 {
        b.advance(vec![], 0.05);
        assert_eq!(b.active[&id].position().unwrap(), start);
    }
    for _ in 0..10 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(
        b.active
            .values()
            .filter_map(|s| s.effect_context())
            .filter(|c| c.effect_id == "circling_birds"
                && c.source == id
                && c.invocation == crate::cards::Invocation::Effect)
            .count(),
        6
    );
    assert!((player(&b).data.mana - 8.).abs() < 1e-6);
}
#[test]
fn spell_copier_copies_only_spells_accepted_after_same_tick_summon() {
    for cast_after in [false, true] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["spell_copier".into()];
        cfg.test_card_levels.insert("spell_copier".into(), 18);
        cfg.card_definitions
            .get_mut("spell_copier")
            .unwrap()
            .parameters
            .insert("spawn_windup".into(), 1.);
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut b = Battle::new(cfg);
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = "circling_birds".into();
        p.data.deck[0].level = 18;
        let card = p.data.deck[0].id;
        let summon = Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 40., y: 80. },
        };
        let cast = Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        };
        b.advance_inputs(
            if cast_after {
                vec![summon, cast]
            } else {
                vec![cast, summon]
            },
            0.05,
        );
        b.advance(vec![], 0.05);
        let id = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .unwrap()
            .0;
        assert_eq!(b.active[&id].unit_visual_status().unwrap().1, cast_after);
        for _ in 0..36 {
            b.advance(vec![], 0.05);
        }
        let copies = b
            .active
            .values()
            .filter_map(|s| s.effect_context())
            .filter(|c| {
                c.effect_id == "circling_birds"
                    && c.source == id
                    && c.invocation == crate::cards::Invocation::Effect
            })
            .count();
        assert_eq!(copies, if cast_after { 6 } else { 0 });
    }
}
#[test]
fn spell_copier_copy_locks_position_through_disarm_release_then_resumes() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.mana_initial = 10.;
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        0.05,
    );
    let locked = b.active[&id].position().unwrap();
    for _ in 0..48 {
        b.advance(vec![], 0.05);
        assert_eq!(b.active[&id].position().unwrap(), locked);
        assert!(!b.active.values().chain(b.pending.values()).any(|s| s
            .as_any()
            .downcast_ref::<crate::projectile::Projectile>()
            .is_some_and(|p| p.source == Some(id))));
    }
    let cast = b.snapshot().cast_visuals;
    assert!(cast.iter().any(|c| c.origin == locked));
    for _ in 0..8 {
        b.advance(vec![], 0.05);
    }
    assert!(b.active[&id].position().unwrap().x > locked.x);
}
#[test]
fn interrupted_copied_spell_clears_action_lock_and_does_not_fire() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.mana_initial = 10.;
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        0.05,
    );
    for _ in 0..33 {
        b.advance(vec![], 0.05);
    }
    assert!(b.active.values().any(|s| s.action_lock_owner() == Some(id)));
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(990), 0, Modifier::BlockAttack, true);
    b.advance(vec![], 0.05);
    assert!(!b.active.values().any(|s| s.action_lock_owner() == Some(id)));
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(990));
    let before = b.active[&id].position().unwrap();
    for _ in 0..30 {
        b.advance(vec![], 0.05);
    }
    assert!(b.active[&id].position().unwrap().x > before.x);
    assert_eq!(
        b.snapshot()
            .visual_effects
            .iter()
            .filter(|v| v.kind == "damage" && v.amount == 300.)
            .count(),
        1
    );
}
#[test]
fn opposing_spell_copier_action_locks_are_independent() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    let mut b = Battle::new(cfg);
    let mut summons = vec![];
    for id in [1, 2] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.companion_elapsed = p.data.companion_duration;
        summons.push(Input::Companion {
            player: id as usize,
            card_id: p.data.companions[0].id,
            target: Point {
                x: if id == 1 { 40. } else { 160. },
                y: 80.,
            },
        });
    }
    b.advance_inputs(summons, 0.05);
    b.advance(vec![], 0.05);
    let ids: Vec<_> = b
        .active
        .iter()
        .filter(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .map(|(&id, _)| id)
        .collect();
    for owner in [1, 2] {
        let context = crate::cards::CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: "disarming".into(),
            played_kind: "disarming".into(),
            instance_id: None,
            target_unit: None,
            effect_id: "disarming".into(),
            values: b.config.card_definitions["disarming"].parameters.clone(),
            level: 18,
            source: StateId(owner),
            owner: owner as usize,
            team: if owner == 1 { Team::A } else { Team::B },
            target: Point { x: 100., y: 80. },
            origin: Some(Point { x: 100., y: 80. }),
            facing: 0.,
            invocation: crate::cards::Invocation::PlayerCard,
            cost: 3.,
        }
        .separate_runtime();
        b.events.push(EventRecord {
            tick: b.tick,
            grade: None,
            event: crate::cards::CardEvent::PlayerCardAccepted(context, 1.),
        });
    }
    for _ in 0..34 {
        b.advance(vec![], 0.05);
    }
    assert!(ids.iter().all(|id| b
        .active
        .values()
        .any(|s| s.action_lock_owner() == Some(*id))));
    let fixed = b.active[&ids[1]].position().unwrap();
    b.active
        .get_mut(&ids[0])
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(990), 0, Modifier::BlockAttack, true);
    b.advance(vec![], 0.05);
    assert!(!b
        .active
        .values()
        .any(|s| s.action_lock_owner() == Some(ids[0])));
    assert!(b
        .active
        .values()
        .any(|s| s.action_lock_owner() == Some(ids[1])));
    for _ in 0..5 {
        b.advance(vec![], 0.05);
        assert_eq!(b.active[&ids[1]].position().unwrap(), fixed);
    }
}
#[test]
fn copied_spell_lock_cleans_up_when_spell_copier_dies() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.mana_initial = 10.;
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        0.05,
    );
    for _ in 0..33 {
        b.advance(vec![], 0.05);
    }
    assert!(b.active.values().any(|s| s.action_lock_owner() == Some(id)));
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    b.advance(vec![], 0.05);
    assert!(!b.active.contains_key(&id));
    assert!(!b.active.values().any(|s| s.action_lock_owner() == Some(id)));
}
#[test]
fn cat_impacts_emit_once_at_each_authoritative_stage_even_on_miss() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.player_max_health = 5755.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut b = Battle::new(cfg);
        let p = b
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "biting_cat".into();
        p.data.deck[0].level = 18;
        let id = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 10., y: 10. },
            }],
            1. / hz as f64,
        );
        for _ in 0..hz * 9 {
            b.advance(vec![], 1. / hz as f64);
        }
        let snapshot = b.snapshot();
        let impacts: Vec<_> = snapshot
            .visual_effects
            .iter()
            .filter(|e| e.kind == "cat_impact")
            .collect();
        assert_eq!(impacts.len(), 3);
        assert_eq!(
            impacts.iter().map(|e| e.amount as u8).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert_eq!(impacts[0].origin, Point { x: 10., y: 10. });
        assert_eq!(
            impacts.iter().map(|e| e.width).collect::<Vec<_>>(),
            vec![30., 30., 40.]
        );
        assert!(impacts[0].tick < impacts[1].tick && impacts[1].tick < impacts[2].tick);
    }
}
#[test]
fn resource_painter_free_orb_and_periodic_self_damage_are_authoritative() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["resource_painter".into()];
        cfg.test_card_levels.insert("resource_painter".into(), 18);
        cfg.mana_initial = 0.;
        cfg.mana_regen_interval = 1e12;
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
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: card,
                target: Point { x: 40., y: 80. },
            }],
            1. / hz as f64,
        );
        let tick = 1. / hz as f64;
        for _ in 0..(hz * 3) {
            b.advance(vec![], tick);
        }
        let resource_painter = b
            .active
            .values()
            .find(|s| s.unit_visual_name() == Some("resource_painter"))
            .unwrap()
            .unit()
            .unwrap();
        assert_eq!(resource_painter.dynamic.health, 632.);
        b.active
            .values_mut()
            .find(|s| s.unit_visual_name() == Some("resource_painter"))
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::DamageTaken(0.), false);
        assert!(player(&b).data.mana < 0.01, "mana must wait for impact");
        for _ in 0..(hz * 3) {
            b.advance(vec![], tick);
        }
        assert!((player(&b).data.mana - 1.).abs() < 0.01);
        for _ in 0..(hz * 2) {
            b.advance(vec![], tick);
        }
        let resource_painter = b
            .active
            .values()
            .find(|s| s.unit_visual_name() == Some("resource_painter"))
            .unwrap()
            .unit()
            .unwrap();
        assert_eq!(resource_painter.dynamic.health, 568.);
        assert!(b
            .snapshot()
            .visual_effects
            .iter()
            .any(|v| v.kind == "damage" && v.amount == 64.));
        for _ in 0..(hz * 4) {
            b.advance(vec![], tick);
        }
        let resource_painter = b
            .active
            .values()
            .find(|s| s.unit_visual_name() == Some("resource_painter"))
            .unwrap()
            .unit()
            .unwrap();
        assert_eq!(resource_painter.dynamic.health, 504.);
        assert!((player(&b).data.mana - 2.).abs() < 0.01);
    }
}
#[test]
fn resource_painter_mana_impact_emits_nominal_feedback_even_when_capped() {
    for initial in [5., 9., 10.] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["resource_painter".into()];
        cfg.test_card_levels.insert("resource_painter".into(), 18);
        cfg.mana_initial = initial;
        cfg.mana_regen_interval = 1e12;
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
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: card,
                target: Point { x: 40., y: 80. },
            }],
            0.05,
        );
        for _ in 0..70 {
            b.advance(vec![], 0.05);
        }
        assert_eq!(
            b.snapshot()
                .visual_effects
                .iter()
                .filter(|v| v.kind == "mana")
                .count(),
            0
        );
        for _ in 0..50 {
            b.advance(vec![], 0.05);
        }
        assert!((player(&b).data.mana - (initial + 1.).min(10.)).abs() < 0.01);
        assert_eq!(
            b.snapshot()
                .visual_effects
                .iter()
                .filter(|v| v.kind == "mana" && v.amount == 1.)
                .count(),
            1
        );
        for _ in 0..80 {
            b.advance(vec![], 0.05);
        }
        assert_eq!(
            b.snapshot()
                .visual_effects
                .iter()
                .filter(|v| v.kind == "mana" && v.amount == 1.)
                .count(),
            2
        );
        assert!(player(&b).data.mana <= 10.);
    }
}
#[test]
fn resource_painter_self_cost_rounds_up_from_configured_max_health() {
    for (level, hp, cost) in [(9, 343., 35.), (13, 450., 45.), (18, 632., 64.)] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["resource_painter".into()];
        cfg.test_card_levels
            .insert("resource_painter".into(), level);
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
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: card,
                target: Point { x: 40., y: 80. },
            }],
            0.05,
        );
        for _ in 0..150 {
            b.advance(vec![], 0.05);
        }
        let unit = b
            .active
            .values()
            .find(|s| s.unit_visual_name() == Some("resource_painter"))
            .unwrap()
            .unit()
            .unwrap();
        assert_eq!(unit.base.max_health, hp);
        assert_eq!(unit.dynamic.health, hp - cost);
    }
}
#[test]
fn companion_health_tables_and_spell_copier_autonomous_movement() {
    for (kind, values) in [
        (
            "resource_painter",
            vec![(6, 280.), (9, 343.), (13, 450.), (18, 632.), (21, 774.)],
        ),
        (
            "spell_copier",
            vec![(9, 454.), (16, 728.), (18, 834.), (21, 1022.)],
        ),
    ] {
        for (level, hp) in values {
            let mut cfg = test_config();
            cfg.test_companions = vec![kind.into()];
            cfg.test_card_levels.insert(kind.into(), level);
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
            b.advance_inputs(
                vec![Input::Companion {
                    player: 1,
                    card_id: card,
                    target: Point { x: 20., y: 80. },
                }],
                0.05,
            );
            b.advance(vec![], 0.05);
            let unit = b
                .active
                .values()
                .find(|s| s.unit_visual_name() == Some(kind))
                .unwrap()
                .unit()
                .unwrap();
            assert_eq!(unit.base.max_health, hp);
            if kind == "spell_copier" {
                assert!(unit.dynamic.position.x > 20.);
                assert_eq!(unit.base.move_speed, 15.);
                assert_eq!(unit.base.attack_range, 30.);
                assert_eq!(
                    unit.base.attack_damage,
                    match level {
                        9 => 34.,
                        16 => 55.,
                        18 => 63.,
                        21 => 77.,
                        _ => unreachable!(),
                    }
                );
                assert_eq!(unit.hit_radius, 5.);
            }
        }
    }
}
#[test]
fn grouped_speed_affects_spell_copier_own_base_not_player_base() {
    fn displacement(multiplier: f64) -> f64 {
        let mut cfg = test_config();
        cfg.test_companions = vec!["spell_copier".into()];
        cfg.test_card_levels.insert("spell_copier".into(), 18);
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
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: card,
                target: Point { x: 20., y: 80. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        let id = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .unwrap()
            .0;
        let unit = b.active.get_mut(&id).unwrap().unit_mut().unwrap();
        assert_eq!(unit.base.move_speed, 15.);
        unit.modifiers.register(
            StateId(999),
            0,
            Modifier::GroupedMoveSpeed {
                group: ("test", 0),
                multiplier,
            },
            false,
        );
        let start = unit.dynamic.position;
        b.advance(vec![], 0.1);
        b.active[&id].unit().unwrap().dynamic.position.x - start.x
    }
    assert!((displacement(1.) - 1.5).abs() < 1e-8);
    assert!((displacement(1.5) - 2.25).abs() < 1e-8);
}
#[test]
fn spell_copier_copies_birds_from_companion_without_player_cost() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    p.data.deck[0].kind = "circling_birds".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    for _ in 0..40 {
        b.advance(vec![], 0.05);
    }
    let birds: Vec<_> = b
        .active
        .values()
        .filter(|s| s.moving_visual().is_some_and(|(_, _, v)| v == "bird"))
        .collect();
    assert_eq!(birds.len(), 12);
    assert!((player(&b).data.mana - 8.).abs() < 1e-6);
    assert!(birds.iter().any(|s| s
        .effect_context()
        .is_some_and(|c| c.invocation == crate::cards::Invocation::Effect
            && c.level == 18
            && c.source != StateId(1))));
    let source = birds
        .iter()
        .filter_map(|s| s.effect_context())
        .find(|c| c.invocation == crate::cards::Invocation::Effect)
        .unwrap()
        .source;
    let center = b.active[&source].position().unwrap();
    for bird in &birds {
        if bird
            .effect_context()
            .is_some_and(|c| c.invocation == crate::cards::Invocation::Effect)
        {
            let position = bird.moving_visual().unwrap().0;
            assert!((position.distance(center) - 18.).abs() < 1.);
        }
    }
    b.finish(source);
    b.advance(vec![], 0.05);
    assert_eq!(
        b.active
            .values()
            .filter_map(|s| s.effect_context())
            .filter(|c| c.effect_id == "circling_birds"
                && c.invocation == crate::cards::Invocation::Effect)
            .count(),
        6
    );
}
#[test]
fn opposing_spell_copiers_copy_independently_in_either_state_order() {
    for reverse in [false, true] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["spell_copier".into()];
        cfg.test_card_levels.insert("spell_copier".into(), 18);
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut b = Battle::new(cfg);
        let mut casts = vec![];
        let mut summons = vec![];
        for id in [1, 2] {
            let p = b
                .active
                .get_mut(&StateId(id))
                .unwrap()
                .as_any_mut()
                .downcast_mut::<PlayerState>()
                .unwrap();
            p.data.companion_elapsed = p.data.companion_duration;
            p.data.deck[0].kind = "circling_birds".into();
            p.data.deck[0].level = 18;
            summons.push(Input::Companion {
                player: id as usize,
                card_id: p.data.companions[0].id,
                target: Point {
                    x: if id == 1 { 30. } else { 170. },
                    y: 80.,
                },
            });
            casts.push(Input::Cast {
                player: id as usize,
                card_id: p.data.deck[0].id,
                target: Point {
                    x: if id == 1 { 50. } else { 150. },
                    y: 80.,
                },
            });
        }
        b.advance_inputs(summons, 0.05);
        b.advance(vec![], 0.05);
        let ids: Vec<_> = b
            .active
            .iter()
            .filter(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .map(|(&id, _)| id)
            .collect();
        assert_eq!(ids.len(), 2);
        if reverse {
            let a = b.active.remove(&ids[0]).unwrap();
            let z = b.active.remove(&ids[1]).unwrap();
            b.active.insert(ids[0], z);
            b.active.insert(ids[1], a);
        }
        b.advance_inputs(casts, 0.05);
        for _ in 0..40 {
            b.advance(vec![], 0.05);
        }
        let birds: Vec<_> = b
            .active
            .values()
            .filter(|s| s.moving_visual().is_some_and(|(_, _, n)| n == "bird"))
            .filter_map(|s| s.effect_context())
            .collect();
        for owner in [1, 2] {
            assert_eq!(
                    birds
                        .iter()
                        .filter(|c| c.owner == owner
                            && c.invocation == crate::cards::Invocation::Effect)
                        .count(),
                    6
                );
            assert_eq!(
                birds
                    .iter()
                    .filter(|c| c.owner == owner
                        && c.invocation == crate::cards::Invocation::PlayerCard)
                    .count(),
                6
            );
        }
        let states: Vec<_> = b
            .active
            .values()
            .filter(|s| s.unit_visual_name() == Some("spell_copier"))
            .collect();
        assert!(states
            .iter()
            .all(|s| s.unit_visual_status().unwrap().0 > 5.8));
    }
}
#[test]
fn resource_painter_lethal_health_cost_still_emits_independent_mana_orb() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.mana_initial = 0.;
    cfg.mana_regen_interval = 1e12;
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    for _ in 0..138 {
        b.advance(vec![], 0.05);
    }
    let resource_painter = b
        .active
        .values_mut()
        .find(|s| s.unit_visual_name() == Some("resource_painter"))
        .unwrap()
        .unit_mut()
        .unwrap();
    resource_painter.dynamic.health = 64.;
    for _ in 0..8 {
        b.advance(vec![], 0.05);
    }
    assert!(!b
        .active
        .values()
        .any(|s| s.unit_visual_name() == Some("resource_painter")));
    assert!(b.active.values().any(|s| s
        .moving_visual()
        .is_some_and(|(_, _, name)| name == "mana_orb")));
    for _ in 0..50 {
        b.advance(vec![], 0.05);
    }
    assert!((player(&b).data.mana - 2.).abs() < 0.01);
    assert_eq!(
        b.snapshot()
            .visual_effects
            .iter()
            .filter(|v| v.kind == "mana" && v.amount == 1.)
            .count(),
        2
    );
}
#[test]
fn resource_painter_targets_nearest_ally_tracks_movement_and_still_pays_at_full_mana() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.mana_initial = 0.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let friend = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    friend.team = Team::A;
    friend.dynamic.position = Point { x: 155., y: 80. };
    let mut extra = Battle::new(b.config.clone())
        .active
        .remove(&StateId(2))
        .unwrap();
    let enemy = extra.as_any_mut().downcast_mut::<PlayerState>().unwrap();
    enemy.player_id = 3;
    enemy.unit.team = Team::B;
    enemy.unit.dynamic.position = Point { x: 165., y: 80. };
    enemy
        .unit
        .modifiers
        .register(StateId(990), 0, Modifier::BlockAttack, false);
    let enemy_id = b.insert_initial(extra);
    let owner = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    owner.data.companion_elapsed = owner.data.companion_duration;
    let card = owner.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 140., y: 80. },
        }],
        0.05,
    );
    for _ in 0..64 {
        b.advance(vec![], 0.05);
    }
    let owner = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    let friend = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(
        owner.data.mana < 0.01 && friend.data.mana < 0.01,
        "mana arrives only on impact"
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 120., y: 80. };
    for _ in 0..55 {
        b.advance(vec![], 0.05);
    }
    let owner = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    let friend = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(owner.data.mana < 0.01 && (friend.data.mana - 1.).abs() < 0.01);
    assert!(
        b.active[&enemy_id]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .mana
            < 0.01
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .mana = 10.;
    for _ in 0..100 {
        b.advance(vec![], 0.05);
    }
    let friend = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(friend.data.mana, 10.);
    let resource_painter = b
        .active
        .values()
        .find(|s| s.unit_visual_name() == Some("resource_painter"))
        .unwrap()
        .unit()
        .unwrap();
    assert_eq!(resource_painter.dynamic.health, 568.);
    for _ in 0..4 {
        b.advance(vec![], 0.05);
    }
    let resource_painter = b
        .active
        .values()
        .find(|s| s.unit_visual_name() == Some("resource_painter"))
        .unwrap()
        .unit()
        .unwrap();
    assert_eq!(resource_painter.dynamic.health, 504.);
    for _ in 0..80 {
        b.advance(vec![], 0.05);
    }
    let resource_painter = b
        .active
        .values()
        .find(|s| s.unit_visual_name() == Some("resource_painter"))
        .unwrap()
        .unit()
        .unwrap();
    assert_eq!(resource_painter.dynamic.health, 440.);
}
#[test]
fn resource_painter_orb_uses_configured_orbit_outward_and_tracking_motion() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.mana_regen_interval = 1e12;
    let p = &mut cfg
        .card_definitions
        .get_mut("resource_painter")
        .unwrap()
        .parameters;
    p.insert("orbit_speed".into(), 2.);
    p.insert("orbit_radius".into(), 7.);
    p.insert("outward_speed".into(), 30.);
    p.insert("tracking_speed".into(), 100.);
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let owner = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    owner.data.companion_elapsed = owner.data.companion_duration;
    let card = owner.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 140., y: 80. },
        }],
        0.05,
    );
    let orb = loop {
        b.advance(vec![], 0.05);
        if let Some(id) = b
            .active
            .iter()
            .find(|(_, s)| s.moving_visual().is_some_and(|(_, _, v)| v == "mana_orb"))
            .map(|(&id, _)| id)
        {
            break id;
        }
        assert!(b.elapsed < 4.);
    };
    for _ in 0..19 {
        b.advance(vec![], 0.05);
    }
    let pos = b.active[&orb].position().unwrap();
    let expected = Point {
        x: 140. + 5. * 2_f64.cos(),
        y: 80. + 5. * 2_f64.sin(),
    };
    assert!(pos.distance(expected) < 1e-8);
    for _ in 0..9 {
        b.advance(vec![], 0.05);
    }
    let before = b.active[&orb].position().unwrap();
    b.advance(vec![], 0.05);
    let after = b.active[&orb].position().unwrap();
    assert!((after.distance(before) - 1.5).abs() < 1e-8);
    for _ in 0..5 {
        b.advance(vec![], 0.05);
    }
    let before = b.active[&orb].position().unwrap();
    b.advance(vec![], 0.05);
    let after = b.active[&orb].position().unwrap();
    assert!((after.distance(before) - 5.).abs() < 1e-8);
}
#[test]
fn opposing_resource_painters_regenerate_independently_with_matching_costs() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.mana_initial = 0.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let mut inputs = vec![];
    for id in [1, 2] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        p.data.companion_elapsed = p.data.companion_duration;
        inputs.push(Input::Companion {
            player: id as usize,
            card_id: p.data.companions[0].id,
            target: Point {
                x: if id == 1 { 40. } else { 160. },
                y: 80.,
            },
        });
    }
    b.advance_inputs(inputs, 0.05);
    for _ in 0..200 {
        b.advance(vec![], 0.05);
    }
    let units: Vec<_> = b
        .active
        .values()
        .filter(|s| s.unit_visual_name() == Some("resource_painter"))
        .map(|s| s.unit().unwrap())
        .collect();
    assert_eq!(units.len(), 2);
    assert!(units.iter().all(|u| u.dynamic.health == 568.));
    for id in [StateId(1), StateId(2)] {
        let p = b.active[&id]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert!((p.data.mana - 2.).abs() < 0.01);
    }
}
#[test]
fn damage_healing_and_mana_commit_together_with_both_companions_active() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into(), "spell_copier".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.mana_initial = 0.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for x in [40., 60.] {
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
                target: Point { x, y: 80. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
    }
    assert_eq!(
        b.active
            .values()
            .filter(|s| s.unit_visual_name().is_some())
            .count(),
        2
    );
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 50.;
    let log = Log::default();
    for action in [
        Action::Hit(StateId(1), 20.),
        Action::Heal(StateId(1), 10.),
        Action::Mana(StateId(1), 1.),
    ] {
        b.insert_initial(Box::new(Fake::new(1, action, &log)));
    }
    b.advance(vec![], 0.05);
    let p = player(&b);
    assert_eq!(p.unit.dynamic.health, 40.);
    assert!((p.data.mana - 1.).abs() < 0.01);
    let visuals = &b.snapshot().visual_effects;
    for (kind, amount) in [("damage", 20.), ("heal", 10.), ("mana", 1.)] {
        assert!(visuals.iter().any(|v| v.kind == kind && v.amount == amount));
    }
}
#[test]
fn resource_painter_orb_continues_after_result_without_reopening_input() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.mana_initial = 0.;
    cfg.mana_regen_interval = 1e12;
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    for _ in 0..64 {
        b.advance(vec![], 0.05);
    }
    assert!(b
        .active
        .values()
        .any(|s| s.moving_visual().is_some_and(|(_, _, v)| v == "mana_orb")));
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    let result = b.result;
    assert_eq!(result, Some(BattleResult::Winner { player_id: 1 }));
    let target = player(&b).target;
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 80., y: 80. },
        })],
        0.05,
    );
    for _ in 0..60 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.result, result);
    assert_eq!(player(&b).target, target);
    assert!((player(&b).data.mana - 1.).abs() < 0.01);
}
#[test]
fn resource_painter_mana_orb_is_not_an_interceptable_attack_projectile() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.mana_initial = 0.;
    cfg.mana_regen_interval = 1e12;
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    let orb = loop {
        b.advance(vec![], 0.05);
        if let Some(id) = b
            .active
            .iter()
            .find(|(_, s)| s.moving_visual().is_some_and(|(_, _, v)| v == "mana_orb"))
            .map(|(&id, _)| id)
        {
            break id;
        }
        assert!(b.elapsed < 4.);
    };
    let pos = b.active[&orb].position().unwrap();
    let shot = crate::projectile::Projectile {
        position: pos,
        visual: "projectile",
        team: Team::B,
        source: Some(StateId(2)),
        speed: 250.,
        movement: crate::projectile::Movement::Direction(Point { x: 1., y: 0. }),
        hit: crate::projectile::HitPolicy::None,
        damage: 10.,
        attack_bonus: 0.,
        basic_attack: true,
        primary_attack: false,
        interception: crate::projectile::Interception::NormalAttack,
        intercept_radius: 1.,
        unit_radius: 0.,
        remaining: 2.,
        grade: Grade(2),
        arrival_effect: None,
        already_hit: BTreeSet::new(),
    };
    let shot_id = b.enqueue(Box::new(shot));
    b.advance(vec![], 0.05);
    assert!(b.active.contains_key(&orb));
    assert!(b.active.contains_key(&shot_id));
    assert!(player(&b).data.mana < 0.01);
}
#[test]
fn resource_painter_orb_ends_safely_when_locked_wizard_dies() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["resource_painter".into()];
    cfg.test_card_levels.insert("resource_painter".into(), 18);
    cfg.mana_initial = 0.;
    cfg.mana_regen_interval = 1e12;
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    let orb = loop {
        b.advance(vec![], 0.05);
        if let Some(id) = b
            .active
            .iter()
            .find(|(_, s)| s.moving_visual().is_some_and(|(_, _, v)| v == "mana_orb"))
            .map(|(&id, _)| id)
        {
            break id;
        }
        assert!(b.elapsed < 4.);
    };
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.05);
    assert!(!b.active.contains_key(&orb));
    assert!(player(&b).data.mana < 0.01);
}
#[test]
fn spell_copier_copies_disarm_after_own_and_spell_windups() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        let u = b.active.get_mut(&id).unwrap().unit_mut().unwrap();
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 90., y: 80. };
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 90., y: 80. },
        }],
        0.05,
    );
    for _ in 0..35 {
        b.advance(vec![], 0.05);
    }
    assert!(
        !b.snapshot().cast_visuals.is_empty(),
        "copied disarm must expose its windup"
    );
    for _ in 0..25 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(
        b.snapshot()
            .visual_effects
            .iter()
            .filter(|v| v.kind == "damage" && v.amount == 300.)
            .count(),
        2
    );
    assert!(
        b.active[&StateId(2)].unit().unwrap().effective().block_cast,
        "copied disarm retains control after original expires"
    );
}
#[test]
fn spell_copier_copy_interruption_does_not_reset_cooldown() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    let event = crate::cards::CardEvent::PlayerCardAccepted(
        crate::cards::CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: "circling_birds".into(),
            played_kind: "circling_birds".into(),
            instance_id: None,
            target_unit: None,
            effect_id: "circling_birds".into(),
            values: b.config.card_definitions["circling_birds"]
                .parameters
                .clone(),
            level: 18,
            source: StateId(1),
            owner: 1,
            team: Team::A,
            target: Point { x: 50., y: 80. },
            origin: Some(Point { x: 50., y: 80. }),
            facing: 0.,
            invocation: crate::cards::Invocation::PlayerCard,
            cost: 2.,
        }
        .separate_runtime(),
        0.,
    );
    b.events.push(EventRecord {
        tick: b.tick,
        grade: None,
        event: event.clone(),
    });
    b.advance(vec![], 0.05);
    let (before, copying) = b.active[&id].unit_visual_status().unwrap();
    assert!(copying && before > 7.9);
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, true);
    b.events.push(EventRecord {
        tick: b.tick,
        grade: None,
        event,
    });
    b.advance(vec![], 0.05);
    let (after, copying) = b.active[&id].unit_visual_status().unwrap();
    assert!(!copying && after < before);
    for _ in 0..40 {
        b.advance(vec![], 0.05);
    }
    assert!(!b
        .active
        .values()
        .any(|s| s.moving_visual().is_some_and(|(_, _, v)| v == "bird")));
}
#[test]
fn spell_copier_copy_cooldown_starts_at_acceptance_and_disarm_does_not_reset_it() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 30., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    let event = crate::cards::CardEvent::PlayerCardAccepted(
        crate::cards::CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: "circling_birds".into(),
            played_kind: "circling_birds".into(),
            instance_id: None,
            target_unit: None,
            effect_id: "circling_birds".into(),
            values: b.config.card_definitions["circling_birds"]
                .parameters
                .clone(),
            level: 18,
            source: StateId(1),
            owner: 1,
            team: Team::A,
            target: Point { x: 50., y: 80. },
            origin: Some(Point { x: 50., y: 80. }),
            facing: 0.,
            invocation: crate::cards::Invocation::PlayerCard,
            cost: 2.,
        }
        .separate_runtime(),
        0.,
    );
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, true);
    b.events.push(EventRecord {
        tick: b.tick,
        grade: None,
        event: event.clone(),
    });
    b.advance(vec![], 0.05);
    assert_eq!(b.active[&id].unit_visual_status(), Some((0., false)));
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(999));
    b.events.push(EventRecord {
        tick: b.tick,
        grade: None,
        event: event.clone(),
    });
    b.advance(vec![], 0.05);
    for _ in 0..158 {
        b.advance(vec![], 0.05);
    }
    let (remaining, copying) = b.active[&id].unit_visual_status().unwrap();
    assert!(!copying && remaining > 0. && remaining < 0.2);
    b.events.push(EventRecord {
        tick: b.tick,
        grade: None,
        event: event.clone(),
    });
    b.advance(vec![], 0.05);
    assert!(!b.active[&id].unit_visual_status().unwrap().1);
    for _ in 0..2 {
        b.advance(vec![], 0.05);
    }
    b.events.push(EventRecord {
        tick: b.tick,
        grade: None,
        event,
    });
    b.advance(vec![], 0.05);
    let (remaining, copying) = b.active[&id].unit_visual_status().unwrap();
    assert!(copying && remaining > 7.9);
}
#[test]
fn spell_copier_ignores_copied_effects_companions_and_flashback() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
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
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 30., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    let ctx = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "circling_birds".into(),
        played_kind: "spell_copy".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "circling_birds".into(),
        values: b.config.card_definitions["circling_birds"]
            .parameters
            .clone(),
        level: 18,
        source: StateId(1),
        owner: 1,
        team: Team::A,
        target: Point { x: 50., y: 80. },
        origin: Some(Point { x: 50., y: 80. }),
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    for event in [
        crate::cards::CardEvent::EffectExecuted(ctx.clone()),
        crate::cards::CardEvent::PlayerCompanionAccepted(ctx.clone()),
        crate::cards::CardEvent::PlayerCardAccepted(ctx, 0.),
    ] {
        b.events.push(EventRecord {
            tick: b.tick,
            grade: None,
            event,
        });
        b.advance(vec![], 0.05);
        assert_eq!(b.active[&id].unit_visual_status(), Some((0., false)));
    }
}
#[test]
fn spell_copier_copies_actual_flashback_spells_without_recursion_or_original_use() {
    for (kind, base, cost, expected) in [
        ("random_lightning", 6., 7., 1),
        ("speed_increasing_spell", 4., 5., 1),
        ("card_stealer", 4., 5., 0),
    ] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["spell_copier".into()];
        cfg.test_card_levels.insert("spell_copier".into(), 18);
        cfg.mana_initial = 20.;
        cfg.mana_max = 20.;
        cfg.mana_regen_interval = 1e12;
        cfg.player_max_health = 5755.;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let p = player_mut(&mut b);
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = "spell_copy".into();
        p.data.deck[0].level = 18;
        let flash = p.data.deck[0].id;
        p.data.deck[1].kind = "speed_increasing_spell".into();
        p.data.deck[1].level = 18;
        p.data.deck[1].cost = 6.;
        p.data.deck[1]
            .parameters
            .insert("successful_uses".into(), 2.);
        let original = p.data.deck[1].id;
        p.data.last_spell = Some(player::SpellRecord {
            kind: kind.into(),
            level: 18,
            base_cost: base,
            echo_bonus: 0,
        });
        let displayed = b.snapshot().for_player(1).private.unwrap();
        let flash_view = displayed.hand.iter().find(|c| c.id == flash).unwrap();
        assert_eq!(
            flash_view.spell_copier_copyable,
            expected == 1,
            "{kind} display eligibility"
        );
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 30., y: 80. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        let spell_copier = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .unwrap()
            .0;
        let before = player(&b).data.mana;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: flash,
                target: Point { x: 100., y: 80. },
            }],
            0.05,
        );
        assert!(
            (player(&b).data.mana - (before - cost)).abs() < 1e-6,
            "{kind}"
        );
        let mut copied = 0;
        for _ in 0..60 {
            b.advance(vec![], 0.05);
            copied+=b.events.iter().filter(|e|e.tick+1==b.tick && matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.effect_id==kind && c.invocation==crate::cards::Invocation::Effect && c.source==spell_copier && c.played_kind=="spell_copy" && c.instance_id==Some(flash) && c.cost==cost)).count();
        }
        assert_eq!(copied, expected, "{kind}");
        let card = player(&b)
            .data
            .deck
            .iter()
            .find(|c| c.id == original)
            .unwrap();
        assert_eq!(card.parameters["successful_uses"], 2.);
        assert_eq!(card.cost, 6.);
    }
}
#[test]
fn spell_copier_cannot_auto_attack_during_copy_windup() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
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
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let event = crate::cards::CardEvent::PlayerCardAccepted(
        crate::cards::CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: "circling_birds".into(),
            played_kind: "circling_birds".into(),
            instance_id: None,
            target_unit: None,
            effect_id: "circling_birds".into(),
            values: b.config.card_definitions["circling_birds"]
                .parameters
                .clone(),
            level: 18,
            source: StateId(1),
            owner: 1,
            team: Team::A,
            target: Point { x: 50., y: 80. },
            origin: Some(Point { x: 50., y: 80. }),
            facing: 0.,
            invocation: crate::cards::Invocation::PlayerCard,
            cost: 2.,
        }
        .separate_runtime(),
        0.,
    );
    b.events.push(EventRecord {
        tick: b.tick,
        grade: None,
        event,
    });
    for _ in 0..27 {
        b.advance(vec![], 0.05);
        assert!(!b
            .active
            .values()
            .chain(b.pending.values())
            .any(|s| s.as_any().is::<crate::projectile::Projectile>()));
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 5755.);
}
#[test]
fn spell_copier_copy_cat_uses_spell_copier_as_source() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    p.data.deck[0].kind = "biting_cat".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let source = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 120., y: 80. },
        }],
        0.05,
    );
    for _ in 0..20 {
        b.advance(vec![], 0.05);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 140., y: 80. };
    for _ in 0..20 {
        b.advance(vec![], 0.05);
    }
    let copied = b
        .active
        .values()
        .filter_map(|s| s.effect_context())
        .find(|c| c.effect_id == "biting_cat" && c.invocation == crate::cards::Invocation::Effect)
        .unwrap();
    assert_eq!(copied.source, source);
    assert_eq!(copied.owner, 1);
    assert_eq!(copied.level, 18);
    assert_eq!(copied.target, Point { x: 140., y: 80. });
    let origin = copied.origin.unwrap();
    let target = copied.target;
    let cat_id = *b
        .active
        .iter()
        .find(|(_, s)| {
            s.effect_context().is_some_and(|c| {
                c.effect_id == "biting_cat" && c.invocation == crate::cards::Invocation::Effect
            })
        })
        .unwrap()
        .0;
    let area = |b: &Battle| {
        let view = BattleView {
            active: &b.active,
            dt: b.dt,
            events: &b.events,
            tick: b.tick,
            grade: Grade(2),
            bounds: b.config.battlefield_bounds(),
            config: &b.config,
        };
        b.active[&cat_id].area_visual(&view).unwrap()
    };
    assert_eq!(area(&b).center, target);
    // Keep the owner clear of the deliberately positioned companion: this test
    // checks the copied cat's relative geometry, not body separation.
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 10., y: 10. };
    let unit = b.active.get_mut(&source).unwrap().unit_mut().unwrap();
    unit.modifiers
        .register(StateId(990), 0, Modifier::BlockMove, false);
    unit.dynamic.position = Point { x: 60., y: 80. };
    for _ in 0..55 {
        b.advance(vec![], 0.05);
    }
    let second = area(&b).center;
    assert!(
        (second.x - (target.x + 60. - origin.x)).abs() < 1e-8,
        "second={second:?} origin={origin:?} hero={:?}",
        b.active[&source].unit().unwrap().dynamic.position
    );
    b.active
        .get_mut(&source)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 70., y: 80. };
    for _ in 0..40 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(area(&b).center, Point { x: 70., y: 80. });
    b.finish(source);
    b.advance(vec![], 0.05);
    assert_eq!(area(&b).center, Point { x: 70., y: 80. });
    for _ in 0..70 {
        b.advance(vec![], 0.05);
    }
    assert!(
        !b.active.contains_key(&cat_id),
        "copied cat must complete after source disappears"
    );
    let snapshot = b.snapshot();
    let impacts: Vec<_> = snapshot
        .visual_effects
        .iter()
        .filter(|e| e.kind == "cat_impact")
        .collect();
    assert_eq!(impacts.len(), 6);
    assert!(impacts.iter().any(|e| e.amount == 1. && e.origin == target));
    assert!(impacts
        .iter()
        .any(|e| e.amount == 3. && e.origin == Point { x: 70., y: 80. }));
}
#[test]
fn spell_copier_attack_uses_fixed_and_variable_cycle() {
    for multiplier in [1., 1.4] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["spell_copier".into()];
        cfg.test_card_levels.insert("spell_copier".into(), 18);
        cfg.player_max_health = 10000.;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 80., y: 80. };
        let p = player_mut(&mut b);
        p.data.companion_elapsed = p.data.companion_duration;
        let card = p.data.companions[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: card,
                target: Point { x: 40., y: 80. },
            }],
            1. / 60.,
        );
        b.advance(vec![], 1. / 60.);
        let id = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .unwrap()
            .0;
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(900), 0, Modifier::AttackSpeed(multiplier), false);
        let mut fired = Vec::new();
        for tick in 0..360 {
            b.advance(vec![], 1. / 60.);
            if b.pending.values().any(|s| {
                s.as_any()
                    .downcast_ref::<crate::projectile::Projectile>()
                    .is_some_and(|p| p.source == Some(id))
            }) {
                fired.push(tick as f64 / 60.);
            }
        }
        assert!(fired.len() >= 2, "{multiplier} {fired:?}");
        assert!(
            (fired[1] - fired[0] - (0.1 + 2.0 / multiplier)).abs() <= 1. / 60. + 1e-9,
            "{multiplier} {fired:?}"
        );
    }
}
#[test]
fn spell_copier_attack_uses_both_radii_and_period_without_pursuit() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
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
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    for _ in 0..54 {
        b.advance(vec![], 0.05);
    }
    let unit = b
        .active
        .values()
        .find(|s| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .unit()
        .unwrap();
    assert_eq!(unit.dynamic.position, Point { x: 40., y: 80. });
    assert_eq!(unit.base.attack_damage, 63.);
    assert_eq!(
        b.snapshot()
            .visual_effects
            .iter()
            .filter(|v| v.kind == "damage" && v.amount == 63.)
            .count(),
        2
    );
}
#[test]
fn spell_copier_attack_projectile_cancels_enemy_normal_attack() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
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
            target: Point { x: 40., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let source = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    for _ in 0..4 {
        b.advance(vec![], 0.05);
    }
    assert!(b
        .pending
        .values()
        .any(|s| s.as_any().is::<crate::projectile::Projectile>()));
    let enemy = crate::projectile::Projectile::tracking_with_damage(
        &b.config,
        Point { x: 80., y: 80. },
        Point { x: 40., y: 80. },
        source,
        Team::B,
        Some(StateId(2)),
        5.,
        Grade(2),
        999.,
        0.,
    );
    b.enqueue(Box::new(enemy));
    for _ in 0..4 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&source].unit().unwrap().dynamic.health, 834.);
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 5755.);
    assert!(!b
        .active
        .values()
        .any(|s| s.as_any().is::<crate::projectile::Projectile>()));
}
#[test]
fn spell_copier_advances_across_midline_then_requires_visible_enemy() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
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
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::Invisible, false);
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: card,
            target: Point { x: 90., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    let mut last = b.active[&id].unit().unwrap().dynamic.position.x;
    for _ in 0..30 {
        b.advance(vec![], 0.05);
        let x = b.active[&id].unit().unwrap().dynamic.position.x;
        assert!(x >= last);
        last = x;
    }
    assert!(last >= 105., "position={last}");
    for _ in 0..5 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&id].unit().unwrap().dynamic.position.x, last);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(999));
    b.advance(vec![], 0.05);
    assert!(b.active[&id].unit().unwrap().dynamic.position.x > last);
}
#[test]
fn away_spell_copier_crosses_midline_in_mirrored_direction() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    let mut b = Battle::new(cfg);
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.companion_elapsed = p.data.companion_duration;
    let card = p.data.companions[0].id;
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::Invisible, false);
    b.advance_inputs(
        vec![Input::Companion {
            player: 2,
            card_id: card,
            target: Point { x: 110., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let id = *b
        .active
        .iter()
        .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
        .unwrap()
        .0;
    let mut last = b.active[&id].unit().unwrap().dynamic.position.x;
    for _ in 0..30 {
        b.advance(vec![], 0.05);
        let x = b.active[&id].unit().unwrap().dynamic.position.x;
        assert!(x <= last);
        last = x;
    }
    assert!(last <= 95.);
    for _ in 0..5 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&id].unit().unwrap().dynamic.position.x, last);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(999));
    b.advance(vec![], 0.05);
    assert!(b.active[&id].unit().unwrap().dynamic.position.x < last);
}
#[test]
fn equal_common_lethal_damage_uses_home_team_independent_of_order() {
    for reverse_players in [false, true] {
        for reverse_hits in [false, true] {
            for reverse_identity in [false, true] {
                let mut b = Battle::new(test_config());
                if reverse_players {
                    let a = b.active.remove(&StateId(1)).unwrap();
                    let z = b.active.remove(&StateId(2)).unwrap();
                    b.active.insert(StateId(1), z);
                    b.active.insert(StateId(2), a);
                }
                let players: Vec<_> = b
                    .active
                    .iter_mut()
                    .filter_map(|(&id, s)| {
                        let p = s.as_any_mut().downcast_mut::<PlayerState>()?;
                        p.unit.dynamic.health = 100.0;
                        if reverse_identity {
                            p.player_id = 3 - p.player_id;
                        }
                        Some((id, p.unit.team, p.player_id))
                    })
                    .collect();
                let home = players.iter().find(|p| p.1 == Team::A).unwrap().2;
                let log = Log::default();
                let mut ids = [players[0].0, players[1].0];
                if reverse_hits {
                    ids.reverse();
                }
                for id in ids {
                    b.insert_initial(Box::new(Fake::new(1, Action::Hit(id, 100.0), &log)));
                }
                b.advance(vec![], 0.01);
                assert_eq!(b.result, Some(BattleResult::Winner { player_id: home }));
                b.advance(vec![], 0.01);
                assert_eq!(b.result, Some(BattleResult::Winner { player_id: home }));
            }
        }
    }
}
#[test]
fn unequal_common_damage_and_healing_preserve_existing_results() {
    for (hp1, hp2, hit1, hit2, heal2, expected) in [
        (100., 90., 100., 100., 0., BattleResult::Draw),
        (
            100.,
            100.,
            100.,
            0.,
            0.,
            BattleResult::Winner { player_id: 2 },
        ),
        (
            100.,
            100.,
            0.,
            100.,
            0.,
            BattleResult::Winner { player_id: 1 },
        ),
        (
            100.,
            100.,
            100.,
            100.,
            10.,
            BattleResult::Winner { player_id: 2 },
        ),
    ] {
        let mut b = Battle::new(test_config());
        for (id, hp) in [(StateId(1), hp1), (StateId(2), hp2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .health = hp;
        }
        let log = Log::default();
        for (id, damage) in [(StateId(1), hit1), (StateId(2), hit2)] {
            if damage > 0. {
                b.insert_initial(Box::new(Fake::new(1, Action::Hit(id, damage), &log)));
            }
        }
        if heal2 > 0. {
            b.insert_initial(Box::new(Fake::new(
                1,
                Action::Heal(StateId(2), heal2),
                &log,
            )));
        }
        b.advance(vec![], 0.01);
        assert_eq!(b.result, Some(expected));
    }
}
fn fake(b: &Battle, id: StateId) -> &Fake {
    b.active[&id].as_any().downcast_ref().unwrap()
}
fn action(b: &mut Battle, id: StateId, new_action: Action) {
    b.active
        .get_mut(&id)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<Fake>()
        .unwrap()
        .action = new_action;
}
fn player(b: &Battle) -> &PlayerState {
    b.active
        .values()
        .find_map(|s| s.as_any().downcast_ref::<PlayerState>())
        .unwrap()
}
#[test]
fn modifiers_refresh_aggregate_and_normal_end_preserves_other_sources() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    let original = player(&b).unit.base;
    let a = b.insert_initial(Box::new(Fake::new(
        2,
        Action::RegisterTwo(
            target,
            (0, Modifier::MoveSpeed(0.5), false),
            (1, Modifier::BlockCast, false),
        ),
        &log,
    )));
    let c = b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(target, 0, Modifier::MoveSpeed(0.5), false),
        &log,
    )));
    b.advance(vec![], 0.);
    b.advance(vec![], 0.);
    let unit = &player(&b).unit;
    assert_eq!(unit.base, original);
    assert_eq!(unit.effective().move_speed_multiplier, 0.25);
    assert!(unit.effective().block_cast);
    action(&mut b, a, Action::Remove(target, 0));
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.effective().move_speed_multiplier, 0.5);
    assert!(player(&b).unit.effective().block_cast);
    action(&mut b, a, Action::Finish);
    action(&mut b, c, Action::Nothing);
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.effective().move_speed_multiplier, 0.5);
    assert!(!player(&b).unit.effective().block_cast);
    assert_eq!(player(&b).unit.base, original);
}
#[test]
fn attack_speed_multiple_states_refresh_and_end_independently() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let a = b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(StateId(1), 0, Modifier::AttackSpeed(1.4), false),
        &log,
    )));
    let c = b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(StateId(1), 0, Modifier::AttackSpeed(1.5), false),
        &log,
    )));
    b.advance(vec![], 0.01);
    assert!((player(&b).unit.effective().attack_speed_multiplier - 1.9).abs() < 1e-12);
    b.advance(vec![], 0.01);
    assert!((player(&b).unit.effective().attack_speed_multiplier - 1.9).abs() < 1e-12);
    action(
        &mut b,
        a,
        Action::Register(StateId(1), 0, Modifier::AttackSpeed(1.8), false),
    );
    b.advance(vec![], 0.01);
    assert!((player(&b).unit.effective().attack_speed_multiplier - 2.3).abs() < 1e-12);
    action(&mut b, a, Action::Finish);
    action(&mut b, c, Action::Nothing);
    b.advance(vec![], 0.01);
    assert!((player(&b).unit.effective().attack_speed_multiplier - 1.5).abs() < 1e-12);
    action(&mut b, c, Action::Finish);
    b.advance(vec![], 0.01);
    assert_eq!(player(&b).unit.effective().attack_speed_multiplier, 1.);
}
#[test]
fn attack_speed_state_commit_and_expiry_preserve_windup_progress() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 90., y: 80. };
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    let source = b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(StateId(1), 0, Modifier::AttackSpeed(1.4), false),
        &log,
    )));
    b.advance(vec![], 0.1);
    assert!((player(&b).unit.effective().attack_speed_multiplier - 1.4).abs() < 1e-10);
    assert!(
        matches!(player(&b).attack.phase, crate::attack::AttackPhase::Windup { remaining, .. } if (remaining - 0.11).abs() < 1e-9)
    );
    action(&mut b, source, Action::Finish);
    b.advance(vec![], 0.1);
    assert_eq!(player(&b).unit.effective().attack_speed_multiplier, 1.0);
    assert!(
        matches!(player(&b).attack.phase, crate::attack::AttackPhase::Windup { remaining, .. } if (remaining - 0.01).abs() < 1e-9)
    );
    b.advance(vec![], 0.01);
    assert!(b.pending.values().any(|s| s
        .as_any()
        .downcast_ref::<crate::projectile::Projectile>()
        .is_some_and(|p| p.source == Some(StateId(1)))));
}
#[test]
fn grouped_speed_changes_ongoing_movement_without_retarget_or_extra_card() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = StateId(1);
    b.advance_inputs(vec![move_input(100., 80.)], 0.1);
    let modifier = Modifier::GroupedMoveSpeed {
        group: ("test-birds", 0),
        multiplier: 1.5,
    };
    let a = b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(target, 0, modifier, false),
        &log,
    )));
    let c = b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(target, 0, modifier, false),
        &log,
    )));
    b.advance(vec![], 0.);
    let before = player(&b).unit.dynamic.position;
    let cards = player(&b).data.move_cards;
    b.advance(vec![], 0.1);
    assert!((player(&b).unit.dynamic.position.x - before.x - 5.25).abs() < 1e-8);
    assert_eq!(player(&b).data.move_cards, cards);
    assert_eq!(player(&b).unit.base.move_speed, 35.);
    action(&mut b, a, Action::Finish);
    action(&mut b, c, Action::Nothing);
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.effective().move_speed_multiplier, 1.5);
    action(&mut b, c, Action::Finish);
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.effective().move_speed_multiplier, 1.);
    let before = player(&b).unit.dynamic.position;
    b.advance(vec![], 0.1);
    assert!((player(&b).unit.dynamic.position.x - before.x - 3.5).abs() < 1e-8);
    assert_eq!(player(&b).data.move_cards, cards);
}
#[test]
fn grouped_speed_integrates_consistently_at_multiple_tick_rates() {
    for hz in [20, 30, 60] {
        let log = Log::default();
        let mut b = Battle::new(test_config());
        b.insert_initial(Box::new(Fake::new(
            2,
            Action::Register(
                StateId(1),
                0,
                Modifier::GroupedMoveSpeed {
                    group: ("test", 0),
                    multiplier: 1.5,
                },
                false,
            ),
            &log,
        )));
        b.advance(vec![], 0.);
        let initial = player(&b).unit.dynamic.position;
        b.advance_inputs(vec![move_input(140., 80.)], 1. / hz as f64);
        for _ in 1..(hz / 2) {
            b.advance(vec![], 1. / hz as f64);
        }
        assert!(
            (player(&b).unit.dynamic.position.x - initial.x - 26.25).abs() < 1e-7,
            "hz={hz}"
        );
    }
}
#[test]
fn external_clear_removes_only_own_modifiers_and_missing_targets_are_safe() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    let a = b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(target, 0, Modifier::BlockMove, true),
        &log,
    )));
    let other = b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(target, 0, Modifier::BlockMove, true),
        &log,
    )));
    b.advance(vec![], 0.);
    assert!(player(&b).unit.effective().block_move);
    b.insert_initial(Box::new(Fake::new(3, Action::Clear(a), &log)));
    action(&mut b, other, Action::Nothing);
    b.advance(vec![], 0.);
    assert!(player(&b).unit.effective().block_move);
    action(&mut b, other, Action::Finish);
    b.advance(vec![], 0.);
    assert!(!player(&b).unit.effective().block_move);
    b.insert_initial(Box::new(Fake::new(
        3,
        Action::Register(StateId(999999), 0, Modifier::BlockMove, true),
        &log,
    )));
    b.advance(vec![], 0.);
}
#[test]
fn controls_pause_movement_independently_and_immunity_is_not_a_cleanse() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    let first = b.insert_initial(Box::new(Fake::new(
        3,
        Action::Register(target, 0, Modifier::BlockMove, true),
        &log,
    )));
    let second = b.insert_initial(Box::new(Fake::new(
        3,
        Action::Register(target, 0, Modifier::BlockMove, true),
        &log,
    )));
    b.advance(vec![], 0.);
    let original = player(&b).unit.dynamic.position;
    b.advance(
        vec![Command {
            player: 1,
            target: Point { x: 90., y: 80. },
        }],
        1.,
    );
    assert_eq!(player(&b).unit.dynamic.position, original);
    action(&mut b, first, Action::Finish);
    action(&mut b, second, Action::Nothing);
    b.advance(vec![], 0.);
    assert!(player(&b).unit.effective().block_move);
    b.insert_initial(Box::new(Fake::new(
        4,
        Action::Register(target, 0, Modifier::ControlImmune, false),
        &log,
    )));
    b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(target, 0, Modifier::BlockAttack, true),
        &log,
    )));
    b.advance(vec![], 0.);
    let e = player(&b).unit.effective();
    assert!(e.control_immune && e.block_move);
    assert!(!e.block_attack);
    action(&mut b, second, Action::Finish);
    b.advance(vec![], 0.);
    assert!(!player(&b).unit.effective().block_move);
    assert!(player(&b).unit.effective().control_immune);
    b.advance(vec![], 1.);
    assert!(player(&b).unit.dynamic.position.x > original.x);
}
#[test]
fn damage_healing_and_explicit_source_use_committed_modifiers() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    b.insert_initial(Box::new(Fake::new(
        4,
        Action::Register(target, 0, Modifier::DamageTaken(0.7), false),
        &log,
    )));
    b.insert_initial(Box::new(Fake::new(
        4,
        Action::RegisterTwo(
            target,
            (0, Modifier::DamageTaken(0.5), false),
            (1, Modifier::HealingTaken(0.5), false),
        ),
        &log,
    )));
    let attack = b.insert_initial(Box::new(Fake::new(
        2,
        Action::HitFrom(target, 40., StateId(999999)),
        &log,
    )));
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.dynamic.health, 80.);
    assert!(b.events.iter().any(|record| matches!(
        record.event,
        crate::cards::CardEvent::DamageResolved {
            source: Some(StateId(999999)),
            ..
        }
    )));
    assert_eq!(b.snapshot().visual_effects.last().unwrap().amount, 20.);
    action(&mut b, attack, Action::Heal(target, 20.));
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.dynamic.health, 90.);
    assert_eq!(b.snapshot().visual_effects.last().unwrap().kind, "heal");
    assert_eq!(b.snapshot().visual_effects.last().unwrap().amount, 10.);
    b.advance(vec![], 0.);
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.dynamic.health, 100.);
    let shield = b.insert_initial(Box::new(Fake::new(
        5,
        Action::Register(target, 0, Modifier::DamageTaken(0.0), false),
        &log,
    )));
    action(&mut b, attack, Action::Hit(target, 100.));
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.dynamic.health, 100.);
    assert_eq!(player(&b).unit.effective().damage_taken_multiplier, 0.);
    action(&mut b, shield, Action::Finish);
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.dynamic.health, 50.);
}
#[test]
fn grade_permissions_and_same_grade_commit_order_are_deterministic() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    let self_id = b.insert_initial(Box::new(Fake::new(2, Action::Nothing, &log)));
    action(
        &mut b,
        self_id,
        Action::Register(self_id, 0, Modifier::BlockMove, true),
    );
    // Same-grade damage sees the shared pre-grade modifiers; the new shield
    // is visible only after this grade commits.
    b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(target, 0, Modifier::DamageTaken(0.5), false),
        &log,
    )));
    b.insert_initial(Box::new(Fake::new(2, Action::Hit(target, 20.), &log)));
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.dynamic.health, 80.);
    assert!(b.active.contains_key(&self_id));
    assert_eq!(fake(&b, self_id).value, 1);
    // A lowest-grade unit cannot damage, heal or register a modifier on a higher State.
    let higher = b.insert_initial(Box::new(Fake::new(3, Action::Nothing, &log)));
    let lower = b.insert_initial(Box::new(
        Fake::new(
            0,
            Action::Register(higher, 0, Modifier::BlockMove, true),
            &log,
        )
        .unit(1., false),
    ));
    b.advance(vec![], 0.);
    assert!(b.active.contains_key(&higher));
    assert!(b.active.contains_key(&lower));
}
#[test]
fn all_multiplicative_and_boolean_attributes_are_exposed() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    for (index, value) in [
        Modifier::AttackSpeed(0.5),
        Modifier::CostRegen(2.),
        Modifier::HealingTaken(0.5),
        Modifier::BlockAttack,
        Modifier::Invisible,
    ]
    .into_iter()
    .enumerate()
    {
        b.insert_initial(Box::new(Fake::new(
            3,
            Action::Register(target, index as u32, value, false),
            &log,
        )));
    }
    b.advance(vec![], 0.);
    let e = player(&b).unit.effective();
    assert_eq!(e.attack_speed_multiplier, 0.5);
    assert_eq!(e.cost_regen_multiplier, 2.);
    assert_eq!(e.healing_taken_multiplier, 0.5);
    assert!(e.block_attack && e.invisible);
}
#[test]
fn independent_effect_remains_after_caster_ends() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    let caster = b.insert_initial(Box::new(Fake::new(3, Action::Finish, &log)));
    let effect = b.insert_initial(Box::new(Fake::new(
        2,
        Action::RegisterFromCaster(target, caster),
        &log,
    )));
    b.advance(vec![], 0.);
    assert!(!b.active.contains_key(&caster));
    assert!(b.active.contains_key(&effect));
    assert!(player(&b).unit.effective().block_move);
    b.advance(vec![], 0.);
    assert!(player(&b).unit.effective().block_move);
}
#[test]
fn same_grade_damage_and_new_modifier_ignore_insertion_order() {
    fn run(register_first: bool) -> f64 {
        let log = Log::default();
        let mut battle = Battle::new(test_config());
        let target = *battle.active.keys().next().unwrap();
        let hit = || Box::new(Fake::new(2, Action::Hit(target, 20.), &log)) as Box<dyn State>;
        let shield = || {
            Box::new(Fake::new(
                2,
                Action::Register(target, 0, Modifier::DamageTaken(0.5), false),
                &log,
            )) as Box<dyn State>
        };
        if register_first {
            battle.insert_initial(shield());
            battle.insert_initial(hit());
        } else {
            battle.insert_initial(hit());
            battle.insert_initial(shield());
        }
        battle.advance(vec![], 0.);
        player(&battle).unit.dynamic.health
    }
    assert_eq!((run(true), run(false)), (80., 80.));
}
#[test]
fn same_grade_control_uses_pre_grade_immunity_regardless_of_order() {
    fn run(immune_first: bool, prior: bool) -> (bool, bool) {
        let log = Log::default();
        let mut battle = Battle::new(test_config());
        let target = *battle.active.keys().next().unwrap();
        if prior {
            battle
                .active
                .get_mut(&target)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(9999), 0, Modifier::ControlImmune, false);
        }
        let immune = || {
            Box::new(Fake::new(
                2,
                Action::Register(target, 0, Modifier::ControlImmune, false),
                &log,
            )) as Box<dyn State>
        };
        let control = || {
            Box::new(Fake::new(
                2,
                Action::Register(target, 0, Modifier::BlockMove, true),
                &log,
            )) as Box<dyn State>
        };
        if immune_first {
            battle.insert_initial(immune());
            battle.insert_initial(control());
        } else {
            battle.insert_initial(control());
            battle.insert_initial(immune());
        }
        battle.advance(vec![], 0.);
        let a = player(&battle).unit.effective();
        (a.control_immune, a.block_move)
    }
    assert_eq!(run(true, false), (true, true));
    assert_eq!(run(false, false), (true, true));
    assert_eq!(run(true, true), (true, false));
    assert_eq!(run(false, true), (true, false));
}
#[test]
fn same_grade_damage_and_heal_use_deterministic_batch_order() {
    fn run(heal_first: bool) -> f64 {
        let log = Log::default();
        let mut battle = Battle::new(test_config());
        let target = *battle.active.keys().next().unwrap();
        let heal = || Box::new(Fake::new(2, Action::Heal(target, 20.), &log)) as Box<dyn State>;
        let hit = || Box::new(Fake::new(2, Action::Hit(target, 30.), &log)) as Box<dyn State>;
        if heal_first {
            battle.insert_initial(heal());
            battle.insert_initial(hit());
        } else {
            battle.insert_initial(hit());
            battle.insert_initial(heal());
        }
        battle.advance(vec![], 0.);
        player(&battle).unit.dynamic.health
    }
    assert_eq!((run(true), run(false)), (90., 90.));
}
#[test]
fn duo_simultaneous_lethal_grade_commits_before_team_result() {
    for order in [[1, 2, 3, 4], [4, 3, 2, 1]] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 1.;
        cfg.player_max_health = 100.;
        let loadout = PlayerLoadout {
            cards: [
                "disarming",
                "spell_copy",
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
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        let log = Log::default();
        for id in order {
            b.insert_initial(Box::new(Fake::new(2, Action::Hit(StateId(id), 100.), &log)));
        }
        b.advance(vec![], 0.05);
        for id in 1..=4 {
            assert!(b.active[&StateId(id)].is_dead());
        }
        assert_eq!(b.result, Some(BattleResult::TeamWinner { team: Team::A }));
        assert_eq!(
            b.events
                .iter()
                .filter(|e| matches!(e.event, crate::cards::CardEvent::DamageResolved { .. }))
                .count(),
            4
        );
    }
}
#[test]
fn duo_same_grade_heal_can_save_last_surviving_teammate() {
    for damage_first in [false, true] {
        let mut cfg = BattleConfig::default();
        cfg.player_attack_range = 1.;
        cfg.player_max_health = 100.;
        let loadout = PlayerLoadout {
            cards: [
                "disarming",
                "spell_copy",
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
        let mut b =
            Battle::with_duo_loadouts(cfg, std::array::from_fn(|_| loadout.clone())).unwrap();
        let log = Log::default();
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .health = 0.;
        let actions = if damage_first {
            [
                Action::Hit(StateId(4), 100.),
                Action::Heal(StateId(4), 100.),
            ]
        } else {
            [
                Action::Heal(StateId(4), 100.),
                Action::Hit(StateId(4), 100.),
            ]
        };
        for action in actions {
            b.insert_initial(Box::new(Fake::new(2, action, &log)));
        }
        b.advance(vec![], 0.05);
        assert!(b.active[&StateId(2)].is_dead());
        assert!(!b.active[&StateId(4)].is_dead());
        assert!(b.active[&StateId(4)].unit().unwrap().dynamic.health > 0.);
        assert!(b.result.is_none());
    }
}
#[test]
fn simultaneous_damage_attribution_is_independent_of_insertion_for_distinct_amounts() {
    fn run(reverse: bool) -> f64 {
        let log = Log::default();
        let mut b = Battle::new(test_config());
        let target = *b.active.keys().next().unwrap();
        b.active
            .get_mut(&target)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .health = 45.;
        let hit =
            |amount| Box::new(Fake::new(2, Action::Hit(target, amount), &log)) as Box<dyn State>;
        if reverse {
            b.insert_initial(hit(30.));
            b.insert_initial(hit(20.));
        } else {
            b.insert_initial(hit(20.));
            b.insert_initial(hit(30.));
        }
        b.advance(vec![], 0.);
        b.events
            .iter()
            .find_map(|e| match &e.event {
                crate::cards::CardEvent::DamageResolved { before, after, .. }
                    if *before > 0. && *after <= 0. =>
                {
                    Some(before - after)
                }
                _ => None,
            })
            .unwrap()
    }
    assert_eq!((run(false), run(true)), (30., 30.));
}
#[test]
fn indistinguishable_simultaneous_lethal_damage_does_not_assign_arbitrary_kill() {
    for reverse in [false, true] {
        let log = Log::default();
        let mut b = Battle::new(test_config());
        let target = *b.active.keys().next().unwrap();
        b.active
            .get_mut(&target)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .health = 45.;
        let first = Box::new(Fake::new(2, Action::Hit(target, 30.), &log));
        let second = Box::new(Fake::new(2, Action::Hit(target, 30.), &log));
        if reverse {
            b.insert_initial(second);
            b.insert_initial(first);
        } else {
            b.insert_initial(first);
            b.insert_initial(second);
        }
        b.advance(vec![], 0.);
        let hits: Vec<_> = b
            .events
            .iter()
            .filter_map(|e| match &e.event {
                crate::cards::CardEvent::DamageResolved {
                    target: t,
                    before,
                    after,
                    credit_eligible,
                    ..
                } if *t == target => Some((*before, *after, *credit_eligible)),
                _ => None,
            })
            .collect();
        assert_eq!(hits.len(), 2);
        assert!(hits
            .iter()
            .any(|(before, after, _)| *before > 0. && *after <= 0.));
        assert!(hits.iter().all(|(_, _, credit)| !*credit));
    }
}
#[test]
fn same_grade_clear_and_damage_finish_once_in_either_insertion_order() {
    for reverse in [false, true] {
        let log = Log::default();
        let mut b = Battle::new(test_config());
        let victim = Fake::new(0, Action::Nothing, &log).unit(100., false);
        let ends = victim.ends.clone();
        let target = b.insert_initial(Box::new(victim));
        let clear = || Box::new(Fake::new(2, Action::Clear(target), &log)) as Box<dyn State>;
        let hit = || Box::new(Fake::new(2, Action::Hit(target, 25.), &log)) as Box<dyn State>;
        if reverse {
            b.insert_initial(clear());
            b.insert_initial(hit());
        } else {
            b.insert_initial(hit());
            b.insert_initial(clear());
        }
        b.advance(vec![], 0.);
        assert!(!b.active.contains_key(&target));
        assert_eq!(*ends.lock().unwrap(), 1);
        assert!(b
            .snapshot()
            .visual_effects
            .iter()
            .any(|e| e.kind == "damage" && e.amount == 25.));
    }
}
#[test]
fn same_grade_new_immunity_does_not_retroactively_block_force() {
    for reverse in [false, true] {
        let log = Log::default();
        let mut b = empty();
        let mut victim = Fake::new(0, Action::Nothing, &log).unit(100., false);
        victim.unit.as_mut().unwrap().dynamic.position = Point { x: 50., y: 50. };
        let target = b.insert_initial(Box::new(victim));
        let force = || {
            Box::new(
                crate::movement::ForcedMove::new(
                    target,
                    Point { x: 50., y: 50. },
                    Point { x: 90., y: 50. },
                    1.,
                )
                .unwrap(),
            ) as Box<dyn State>
        };
        let immune = || {
            Box::new(Fake::new(
                1,
                Action::Register(target, 0, Modifier::ControlImmune, false),
                &log,
            )) as Box<dyn State>
        };
        if reverse {
            b.insert_initial(force());
            b.insert_initial(immune());
        } else {
            b.insert_initial(immune());
            b.insert_initial(force());
        }
        b.advance(vec![], 0.5);
        let u = b.active[&target].unit().unwrap();
        assert_eq!(u.dynamic.position.x, 70.);
        assert!(u.effective().control_immune);
        b.advance(vec![], 0.5);
        assert_eq!(b.active[&target].unit().unwrap().dynamic.position.x, 70.);
    }
}
#[test]
fn existing_control_can_refresh_during_immunity_even_when_removed_in_same_grade() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    let source = b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(target, 0, Modifier::BlockMove, true),
        &log,
    )));
    b.advance(vec![], 0.);
    assert!(player(&b).unit.effective().block_move);
    b.active
        .get_mut(&target)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(9999), 0, Modifier::ControlImmune, false);
    action(&mut b, source, Action::RemoveAndRefresh(target));
    b.advance(vec![], 0.);
    let effective = player(&b).unit.effective();
    assert!(effective.control_immune && effective.block_move);
}
#[test]
fn simultaneous_forces_choose_same_controller_and_discard_loser() {
    fn run(reverse: bool) -> (f64, usize) {
        let log = Log::default();
        let mut b = empty();
        let mut target = Fake::new(0, Action::Nothing, &log).unit(100., false);
        target.unit.as_mut().unwrap().dynamic.position = Point { x: 50., y: 80. };
        let id = b.insert_initial(Box::new(target));
        let left = || {
            Box::new(
                crate::movement::ForcedMove::new(
                    id,
                    Point { x: 50., y: 80. },
                    Point { x: 0., y: 80. },
                    1.,
                )
                .unwrap()
                .with_source(2, "biting_cat"),
            ) as Box<dyn State>
        };
        let right = || {
            Box::new(
                crate::movement::ForcedMove::new(
                    id,
                    Point { x: 50., y: 80. },
                    Point { x: 100., y: 80. },
                    1.,
                )
                .unwrap()
                .with_source(1, "biting_cat"),
            ) as Box<dyn State>
        };
        if reverse {
            b.insert_initial(right());
            b.insert_initial(left());
        } else {
            b.insert_initial(left());
            b.insert_initial(right());
        }
        b.advance(vec![], 0.5);
        let p = b.active[&id].unit().unwrap().dynamic.position.x;
        (
            p,
            b.active
                .values()
                .filter(|s| s.as_any().is::<crate::movement::ForcedMove>())
                .count(),
        )
    }
    assert_eq!(run(false), (75., 1));
    assert_eq!(run(true), (75., 1));
}
#[test]
fn explicit_force_priority_precedes_stable_source_and_retains_independent_damage() {
    for reverse in [false, true] {
        let log = Log::default();
        let mut b = empty();
        let mut target = Fake::new(0, Action::Nothing, &log).unit(100., false);
        target.unit.as_mut().unwrap().dynamic.position = Point { x: 50., y: 80. };
        let id = b.insert_initial(Box::new(target));
        let low = || {
            Box::new(
                crate::movement::ForcedMove::new(
                    id,
                    Point { x: 50., y: 80. },
                    Point { x: 0., y: 80. },
                    1.,
                )
                .unwrap()
                .with_source(1, "control")
                .with_priority(0),
            ) as Box<dyn State>
        };
        let high = || {
            Box::new(
                crate::movement::ForcedMove::new(
                    id,
                    Point { x: 50., y: 80. },
                    Point { x: 100., y: 80. },
                    1.,
                )
                .unwrap()
                .with_source(2, "control")
                .with_priority(1),
            ) as Box<dyn State>
        };
        if reverse {
            b.insert_initial(high());
            b.insert_initial(low());
        } else {
            b.insert_initial(low());
            b.insert_initial(high());
        }
        b.insert_initial(Box::new(Fake::new(2, Action::Hit(id, 20.), &log)));
        b.advance(vec![], 0.5);
        let unit = b.active[&id].unit().unwrap();
        assert_eq!(unit.dynamic.position.x, 75.);
        assert_eq!(unit.dynamic.health, 80.);
    }
}
#[test]
fn losing_control_remains_visible_in_the_common_grade_view_until_commit() {
    let log = Log::default();
    let mut b = empty();
    let mut target = Fake::new(0, Action::Nothing, &log).unit(100., false);
    target.unit.as_mut().unwrap().dynamic.position = Point { x: 50., y: 80. };
    let target = b.insert_initial(Box::new(target));
    let loser = b.insert_initial(Box::new(
        crate::movement::ForcedMove::new(
            target,
            Point { x: 50., y: 80. },
            Point { x: 0., y: 80. },
            1.,
        )
        .unwrap()
        .with_source(2, "control"),
    ));
    b.insert_initial(Box::new(
        crate::movement::ForcedMove::new(
            target,
            Point { x: 50., y: 80. },
            Point { x: 100., y: 80. },
            1.,
        )
        .unwrap()
        .with_source(1, "control"),
    ));
    b.insert_initial(Box::new(Fake::new(1, Action::ObservePresence(loser), &log)));
    b.advance(vec![], 0.5);
    assert!(log.lock().unwrap().contains(&(1, 1)));
    assert!(!b.active.contains_key(&loser));
}
#[test]
fn newly_activated_control_replaces_old_control() {
    let log = Log::default();
    let mut b = empty();
    let mut target = Fake::new(0, Action::Nothing, &log).unit(100., false);
    target.unit.as_mut().unwrap().dynamic.position = Point { x: 50., y: 80. };
    let id = b.insert_initial(Box::new(target));
    let old = b.insert_initial(Box::new(
        crate::movement::ForcedMove::new(id, Point { x: 50., y: 80. }, Point { x: 0., y: 80. }, 2.)
            .unwrap()
            .with_source(1, "biting_cat"),
    ));
    b.advance(vec![], 0.5);
    let x = b.active[&id].unit().unwrap().dynamic.position.x;
    b.enqueue(Box::new(
        crate::movement::ForcedMove::new(id, Point { x, y: 80. }, Point { x: 100., y: 80. }, 1.)
            .unwrap()
            .with_source(2, "biting_cat"),
    ));
    b.advance(vec![], 0.5);
    assert!(!b.active.contains_key(&old));
    assert!((b.active[&id].unit().unwrap().dynamic.position.x - (x + 100.) / 2.).abs() < 1e-9);
}
#[test]
fn relative_control_rebases_to_position_at_activation() {
    let log = Log::default();
    let mut b = empty();
    let mut target = Fake::new(0, Action::Nothing, &log).unit(100., false);
    target.unit.as_mut().unwrap().dynamic.position = Point { x: 60., y: 80. };
    let id = b.insert_initial(Box::new(target));
    b.insert_initial(Box::new(
        crate::movement::ForcedMove::new(
            id,
            Point { x: 60., y: 80. },
            Point { x: 100., y: 80. },
            2.,
        )
        .unwrap()
        .with_source(1, "old"),
    ));
    b.advance(vec![], 0.5);
    let observed = b.active[&id].unit().unwrap().dynamic.position.x;
    let next = crate::movement::ForcedMove::new(
        id,
        Point {
            x: observed,
            y: 80.,
        },
        Point {
            x: observed - 20.,
            y: 80.,
        },
        1.,
    )
    .unwrap()
    .relative()
    .with_source(2, "new");
    b.advance(vec![], 0.5);
    let actual_start = b.active[&id].unit().unwrap().dynamic.position.x;
    b.enqueue(Box::new(next));
    b.advance(vec![], 0.5);
    assert!((b.active[&id].unit().unwrap().dynamic.position.x - (actual_start - 10.)).abs() < 1e-9);
}
#[test]
fn cat_control_takes_over_from_current_position_after_sand_moves() {
    let log = Log::default();
    let mut b = empty();
    let mut target = Fake::new(0, Action::Nothing, &log).unit(500., false);
    target.unit.as_mut().unwrap().dynamic.position = Point { x: 60., y: 80. };
    let id = b.insert_initial(Box::new(target));
    b.insert_initial(Box::new(
        crate::movement::ForcedMove::new(
            id,
            Point { x: 60., y: 80. },
            Point { x: 116., y: 80. },
            1.,
        )
        .unwrap()
        .relative()
        .with_source(1, "exploding_sand"),
    ));
    b.advance(vec![], 0.25);
    let recorded = b.active[&id].unit().unwrap().dynamic.position;
    let cat = crate::movement::ForcedMove::new(id, recorded, Point { x: 20., y: 80. }, 1.)
        .unwrap()
        .rebase_from_current()
        .with_source(2, "biting_cat");
    b.advance(vec![], 0.25);
    let activation_start = b.active[&id].unit().unwrap().dynamic.position.x;
    b.enqueue(Box::new(cat));
    b.advance(vec![], 0.25);
    assert!(
        (b.active[&id].unit().unwrap().dynamic.position.x
            - (activation_start + (20. - activation_start) * 0.25))
            .abs()
            < 1e-9
    );
}
#[test]
fn cat_and_sand_real_effects_compete_deterministically_without_losing_damage() {
    fn run(reverse: bool) -> (f64, f64) {
        let mut cfg = test_config();
        cfg.player_max_health = 5755.;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(990), 0, Modifier::BlockAttack, false);
        }
        b.active
            .get_mut(&StateId(1))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 120., y: 80. };
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 130., y: 80. };
        let make = |kind: &str| {
            let def = &b.config.card_definitions[kind];
            let mut values = def.parameters.clone();
            if let Some(level) = def.levels.get(&18) {
                values.extend(level.clone());
            }
            if kind == "biting_cat" {
                for (key, value) in [
                    ("hit1", 0.05),
                    ("switch2", 0.1),
                    ("lock2", 0.1),
                    ("hit2", 0.15),
                    ("lock3", 0.15),
                    ("hit3", 0.2),
                ] {
                    values.insert(key.into(), value);
                }
            } else {
                values.insert("delay".into(), 0.2);
            }
            crate::cards::CastContext {
                runtime: crate::cards::CastRuntime::default(),
                kind: kind.into(),
                played_kind: kind.into(),
                instance_id: None,
                target_unit: None,
                effect_id: kind.into(),
                values,
                level: 18,
                source: StateId(1),
                owner: 1,
                team: Team::A,
                target: Point { x: 120., y: 80. },
                origin: Some(Point { x: 120., y: 80. }),
                facing: 0.,
                invocation: crate::cards::Invocation::Effect,
                cost: 0.,
            }
            .separate_runtime()
        };
        let cat = crate::cards::execute(make("biting_cat")).unwrap();
        let sand = crate::cards::execute(make("exploding_sand")).unwrap();
        if reverse {
            b.insert_initial(sand);
            b.insert_initial(cat);
        } else {
            b.insert_initial(cat);
            b.insert_initial(sand);
        }
        for _ in 0..5 {
            b.advance(vec![], 0.05);
        }
        let target = b.active[&StateId(2)].unit().unwrap();
        (target.dynamic.position.x, target.dynamic.health)
    }
    let first = run(false);
    let second = run(true);
    assert_eq!(first, second);
    assert!(first.0 < 130., "cat control should pull: {first:?}");
    assert!(
        first.1 < 5755. - 152.,
        "both effects should damage: {first:?}"
    );
}
#[test]
fn forced_move_stops_at_first_boundary_without_sliding_or_slowing() {
    let log = Log::default();
    let mut b = empty();
    let mut target = Fake::new(0, Action::Nothing, &log).unit(100., false);
    target.unit.as_mut().unwrap().dynamic.position = Point { x: 190., y: 80. };
    let id = b.insert_initial(Box::new(target));
    b.insert_initial(Box::new(
        crate::movement::ForcedMove::new(
            id,
            Point { x: 190., y: 80. },
            Point { x: 230., y: 120. },
            1.,
        )
        .unwrap()
        .relative(),
    ));
    b.advance(vec![], 0.5);
    let position = b.active[&id].unit().unwrap().dynamic.position;
    assert_eq!(position, Point { x: 200., y: 90. });
    b.advance(vec![], 0.5);
    assert_eq!(b.active[&id].unit().unwrap().dynamic.position, position);
}
#[test]
fn grouped_ordinary_speed_does_not_change_forced_trajectory() {
    fn position(multiplier: f64) -> Point {
        let log = Log::default();
        let mut b = empty();
        let mut target = Fake::new(0, Action::Nothing, &log).unit(100., false);
        target.unit.as_mut().unwrap().dynamic.position = Point { x: 50., y: 80. };
        target.unit.as_mut().unwrap().modifiers.register(
            StateId(900),
            0,
            Modifier::GroupedMoveSpeed {
                group: ("test", 0),
                multiplier,
            },
            false,
        );
        let id = b.insert_initial(Box::new(target));
        b.insert_initial(Box::new(
            crate::movement::ForcedMove::new(
                id,
                Point { x: 50., y: 80. },
                Point { x: 90., y: 80. },
                1.,
            )
            .unwrap(),
        ));
        b.advance(vec![], 0.5);
        b.active[&id].unit().unwrap().dynamic.position
    }
    assert_eq!(position(0.4), position(1.5));
    assert_eq!(position(1.5), Point { x: 70., y: 80. });
}
#[test]
fn grouped_speed_expires_during_forced_move_before_normal_movement_resumes() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    b.advance_inputs(vec![move_input(140., 80.)], 0.1);
    let effect = b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(
            StateId(1),
            0,
            Modifier::GroupedMoveSpeed {
                group: ("test", 0),
                multiplier: 1.5,
            },
            false,
        ),
        &log,
    )));
    b.advance(vec![], 0.);
    let start = player(&b).unit.dynamic.position;
    b.insert_initial(Box::new(
        crate::movement::ForcedMove::new(
            StateId(1),
            start,
            Point {
                x: start.x + 10.,
                y: start.y,
            },
            0.2,
        )
        .unwrap(),
    ));
    b.advance(vec![], 0.1);
    assert!((player(&b).unit.dynamic.position.x - start.x - 5.).abs() < 1e-8);
    action(&mut b, effect, Action::Finish);
    b.advance(vec![], 0.1);
    assert_eq!(player(&b).unit.effective().move_speed_multiplier, 1.);
    let end = player(&b).unit.dynamic.position;
    b.advance(vec![], 0.1);
    assert!((player(&b).unit.dynamic.position.x - end.x - 3.5).abs() < 1e-8);
}
#[test]
fn authoritative_level_tables() {
    let cfg = BattleConfig::default();
    let sand = &cfg.card_definitions["exploding_sand"];
    for (i, value) in [
        55., 59., 63., 67., 72., 77., 82., 88., 94., 101., 108., 116., 124., 133., 142., 152.,
        163., 174., 186.,
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(sand.levels[&((i + 3) as u32)]["damage"], *value);
    }
    let renew = &cfg.card_definitions["speed_increasing_spell"];
    for (i, value) in [
        56., 60., 64., 68., 73., 78., 83., 89., 95., 102., 109., 117., 125., 134., 143., 153.,
        164., 175., 187., 200., 214.,
    ]
    .iter()
    .enumerate()
    {
        let level = (i + 1) as u32;
        assert_eq!(renew.levels[&level]["heal"], *value);
        assert_eq!(
            renew.levels[&level]["uses"],
            if level <= 6 {
                7.
            } else if level <= 12 {
                6.
            } else {
                5.
            }
        );
    }
}
#[test]
fn sand_delays_then_damages_and_knocks_back_at_supported_tick_rates() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.player_max_health = 1000.;
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 130., y: 80. };
        let p = player_mut(&mut b);
        p.data.deck[0].kind = "exploding_sand".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 2.;
        let id = p.data.deck[0].id;
        let dt = 1. / hz as f64;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 120., y: 80. },
            }],
            dt,
        );
        for _ in 0..hz {
            b.advance(vec![], dt);
        }
        assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 1000.);
        for _ in 0..hz {
            b.advance(vec![], dt);
        }
        let target = b.active[&StateId(2)].unit().unwrap();
        assert_eq!(target.dynamic.health, 848., "{hz} Hz");
        assert!(
            (target.dynamic.position.x - 186.).abs() < 1e-6,
            "{hz} Hz: {}",
            target.dynamic.position.x
        );
    }
}
#[test]
fn sand_player_knockback_stops_at_own_midline_for_both_teams() {
    for (source, victim, source_team, start, center) in [
        (StateId(1), StateId(2), Team::A, 110., 120.),
        (StateId(2), StateId(1), Team::B, 90., 80.),
    ] {
        let mut cfg = test_config();
        cfg.player_max_health = 1000.;
        let mut b = Battle::new(cfg);
        for id in [source, victim] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        b.active
            .get_mut(&victim)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: start, y: 80. };
        let log = Log::default();
        let mut animal = Fake::new(0, Action::Nothing, &log).unit(500., false);
        animal.unit.as_mut().unwrap().team = if source_team == Team::A {
            Team::B
        } else {
            Team::A
        };
        animal.unit.as_mut().unwrap().dynamic.position = Point { x: start, y: 80. };
        let animal = b.insert_initial(Box::new(animal));
        let def = &b.config.card_definitions["exploding_sand"];
        let mut values = def.parameters.clone();
        values.extend(def.levels[&18].clone());
        values.insert("delay".into(), 0.05);
        let ctx = crate::cards::CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: "exploding_sand".into(),
            played_kind: "exploding_sand".into(),
            instance_id: None,
            target_unit: None,
            effect_id: "exploding_sand".into(),
            values,
            level: 18,
            source,
            owner: source.0 as usize,
            team: source_team,
            target: Point { x: center, y: 80. },
            origin: None,
            facing: 0.,
            invocation: crate::cards::Invocation::Effect,
            cost: 0.,
        }
        .separate_runtime();
        b.enqueue(crate::cards::execute(ctx).unwrap());
        for _ in 0..30 {
            b.advance(vec![], 0.05);
        }
        let unit = b.active[&victim].unit().unwrap();
        assert!(
            (unit.dynamic.position.x - 100.).abs() < 1e-8,
            "team {source_team:?}"
        );
        assert_eq!(unit.dynamic.health, 848.);
        let x = b.active[&animal].unit().unwrap().dynamic.position.x;
        assert!(if source_team == Team::A {
            x < 100.
        } else {
            x > 100.
        });
    }
}
#[test]
fn cheap_spell_caster_echo_enhances_delayed_sand_damage_once() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    let mut battle = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        battle
            .active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    battle
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 130., y: 80. };
    let p = player_mut(&mut battle);
    p.data.echo = Some("cheap_spell_caster".into());
    p.data.deck[0].kind = "exploding_sand".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let id = p.data.deck[0].id;
    battle.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 120., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..120 {
        battle.advance(vec![], 1. / 60.);
    }
    assert!(
        (battle.active[&StateId(2)].unit().unwrap().dynamic.health - (1000. - 213.)).abs() < 1e-8
    );
}
#[test]
fn renew_heals_and_preserves_instance_cost_growth() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.unit.dynamic.health = 500.;
    p.unit
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    p.data.deck[0].kind = "speed_increasing_spell".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    p.data.deck[1].kind = "spell_copy".into();
    p.data.deck[1].level = 18;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 20., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let p = player(&b);
    assert_eq!(p.unit.dynamic.health, 675.);
    let card = p.data.deck.iter().find(|card| card.id == id).unwrap();
    assert_eq!(card.cost, 5.);
    assert_eq!(card.parameters["successful_uses"], 1.);
    assert!(p
        .data
        .deck
        .iter()
        .take(4)
        .all(|c| c.parameters.get("hand_discount") == Some(&1.)));
    let flash = p
        .data
        .deck
        .iter()
        .take(4)
        .find(|c| c.kind == "spell_copy")
        .unwrap();
    assert_eq!(p.data.resolve_card(flash, &b.config).unwrap().cost, 4.);
    let flash_id = flash.id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: flash_id,
            target: Point { x: 20., y: 80. },
        }],
        0.05,
    );
    let p = player(&b);
    let flash = p.data.deck.iter().find(|c| c.id == flash_id).unwrap();
    assert!(!flash.parameters.contains_key("hand_discount"));
    assert_eq!(p.data.resolve_card(flash, &b.config).unwrap().cost, 5.);
    let original = p.data.deck.iter().find(|card| card.id == id).unwrap();
    assert_eq!(original.cost, 5.);
    assert_eq!(original.parameters["successful_uses"], 1.);
    b.advance(vec![], 0.05);
    let p = player(&b);
    assert_eq!(p.unit.dynamic.health, 850.);
    let original = p.data.deck.iter().find(|card| card.id == id).unwrap();
    assert_eq!(original.parameters["successful_uses"], 1.);
    assert_eq!(original.cost, 5.);
}
#[test]
fn cheap_spell_caster_echo_uses_definition_cost_for_real_healing() {
    for (base, paid, expected) in [
        (1., 4., 705.),
        (2., 4., 705.),
        (3., 4., 705.),
        (4., 2., 675.),
    ] {
        let mut cfg = test_config();
        cfg.player_max_health = 1000.;
        cfg.mana_initial = 10.;
        cfg.card_definitions
            .get_mut("speed_increasing_spell")
            .unwrap()
            .base_cost = base;
        let mut battle = Battle::new(cfg);
        let p = player_mut(&mut battle);
        p.data.echo = Some("cheap_spell_caster".into());
        p.unit.dynamic.health = 500.;
        p.unit
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        p.data.deck[0].kind = "speed_increasing_spell".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = paid;
        let id = p.data.deck[0].id;
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 20., y: 80. },
            }],
            0.05,
        );
        battle.advance(vec![], 0.05);
        assert!((player(&battle).unit.dynamic.health - expected).abs() < 1e-9);
    }
}
#[test]
fn card_configuration_cannot_enable_cheap_spell_caster_echo_without_equipping_it() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    cfg.card_definitions
        .get_mut("speed_increasing_spell")
        .unwrap()
        .parameters
        .insert("__cheap_spell_caster_echo".into(), 1.);
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.unit.dynamic.health = 500.;
    p.unit
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    p.data.deck[0].kind = "speed_increasing_spell".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 20., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    assert_eq!(player(&b).unit.dynamic.health, 675.);
}
#[test]
fn expensive_spell_caster_bonus_counts_only_accepted_casts_and_chooses_after_refill() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.echo = Some("expensive_spell_caster".into());
    for card in &mut p.data.deck {
        card.kind = "test_instant".into();
        card.cost = 0.;
    }
    p.data.deck[6].cost = 8.;
    for expected in [1, 2, 0] {
        let id = player(&b).data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 20., y: 80. },
            }],
            0.05,
        );
        assert_eq!(player(&b).data.echo_cast_count, expected);
    }
    let p = player(&b);
    assert_eq!(p.data.deck[0].cost, 8.);
    assert_eq!(
        p.data
            .resolve_card(&p.data.deck[0], &b.config)
            .unwrap()
            .cost,
        4.
    );
    assert!(p.data.snapshot(&b.config).hand[0].expensive_spell_caster_bonus);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: u64::MAX,
            target: Point { x: 20., y: 80. },
        }],
        0.05,
    );
    assert_eq!(player(&b).data.echo_cast_count, 0);
}
#[test]
fn unrepresentable_echo_level_is_rejected_without_spending_or_rotating() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let config = b.config.clone();
    let p = player_mut(&mut b);
    p.data.echo = Some("expensive_spell_caster".into());
    p.data.deck[0].kind = "exploding_sand".into();
    p.data.deck[0].level = 21;
    p.data.deck[0].cost = 2.;
    p.data.deck[0]
        .parameters
        .insert("echo_bonus".into(), 10000.);
    let card = p.data.deck[0].clone();
    assert!(!p.data.snapshot(&config).hand[0].available);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card.id,
            target: Point { x: 100., y: 80. },
        }],
        0.01,
    );
    let p = player(&b);
    assert_eq!(p.data.deck[0], card);
    assert!((p.data.mana - 10.).abs() < 1e-9);
    assert_eq!(p.data.echo_cast_count, 0);
    assert!(p.data.last_spell.is_none());
}
#[test]
fn sand_damages_immune_targets_without_control() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let unit = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    unit.dynamic.position = Point { x: 130., y: 80. };
    unit.modifiers
        .register(StateId(998), 0, Modifier::ControlImmune, false);
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "exploding_sand".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 120., y: 80. },
        }],
        0.05,
    );
    for _ in 0..40 {
        b.advance(vec![], 0.05);
    }
    let unit = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(unit.dynamic.health, 848.);
    assert_eq!(unit.dynamic.position.x, 130.);
}
#[test]
fn sand_damages_broom_rider_without_interrupting_flight() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_max_health = 1000.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(990), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "flying_broomstick".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 100., y: 80. },
        }],
        0.05,
    );
    for _ in 0..10 {
        if player(&b).unit.height == Height::Air {
            break;
        }
        b.advance(vec![], 0.05);
    }
    assert!(player(&b).unit.effective().control_immune);
    let pos = player(&b).unit.dynamic.position;
    let def = &b.config.card_definitions["exploding_sand"];
    let mut values = def.parameters.clone();
    values.extend(def.levels[&18].clone());
    values.insert("delay".into(), 0.05);
    values.insert("radius".into(), 200.);
    let ctx = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "exploding_sand".into(),
        played_kind: "exploding_sand".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "exploding_sand".into(),
        values,
        level: 18,
        source: StateId(2),
        owner: 2,
        team: Team::B,
        target: pos,
        origin: Some(pos),
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    b.enqueue(crate::cards::execute(ctx).unwrap());
    for _ in 0..3 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(player(&b).unit.dynamic.health, 848.);
    assert!(player(&b).unit.effective().control_immune);
    assert!(!b
        .active
        .values()
        .chain(b.pending.values())
        .any(|s| s.as_any().is::<crate::movement::ForcedMove>()));
}
#[test]
fn sand_checks_current_positions_radii_and_ground_and_air_at_explosion() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 190., y: 150. };
    let log = Log::default();
    let mut make = |x: f64, radius: f64, height: Height| {
        let mut f = Fake::new(0, Action::Nothing, &log).unit(500., false);
        let u = f.unit.as_mut().unwrap();
        u.team = Team::B;
        u.dynamic.position = Point { x, y: 80. };
        u.hit_radius = radius;
        u.height = height;
        b.insert_initial(Box::new(f))
    };
    let ground = make(133., 5., Height::Ground);
    let air = make(138., 10., Height::Air);
    let outside = make(134., 5., Height::Ground);
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "exploding_sand".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 100., y: 80. },
        }],
        0.05,
    );
    // The out-of-range target enters before detonation, while the air target stays tangent.
    b.active
        .get_mut(&outside)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position
        .x = 132.;
    for _ in 0..29 {
        b.advance(vec![], 0.05);
    }
    for id in [ground, air, outside] {
        assert_eq!(b.active[&id].unit().unwrap().dynamic.health, 348.);
    }
}
#[test]
fn renew_five_successful_uses_remove_only_that_instance() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "speed_increasing_spell".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let id = p.data.deck[0].id;
    for n in 1..=5 {
        let p = player_mut(&mut b);
        p.data.mana = 10.;
        let index = p.data.deck.iter().position(|c| c.id == id).unwrap();
        p.data.deck.swap(0, index);
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 20., y: 80. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        let card = player(&b).data.deck.iter().find(|c| c.id == id);
        if n < 5 {
            let card = card.unwrap();
            assert_eq!(card.cost, 4. + n as f64);
            assert_eq!(card.parameters["successful_uses"], n as f64);
        } else {
            assert!(card.is_none());
            let snapshot = player(&b).data.snapshot(&b.config);
            assert_eq!(snapshot.hand.len(), 4);
            assert_eq!(
                snapshot.preview.as_ref().map(|v| v.id),
                player(&b).data.deck.get(4).map(|v| v.id)
            );
            assert!(snapshot.hand.iter().all(|v| v.id != id));
            assert_ne!(snapshot.preview.as_ref().map(|v| v.id), Some(id));
        }
    }
}
#[test]
fn renew_discount_is_instance_scoped_and_preview_is_not_discounted() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let original_base = cfg.card_definitions["speed_increasing_spell"].base_cost;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    for c in &mut p.data.deck {
        c.kind = "test_instant".into();
        c.level = 1;
        c.cost = 2.;
    }
    p.data.deck[0].kind = "speed_increasing_spell".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    p.data.deck[1].cost = 1.;
    let cast = p.data.deck[0].id;
    let incoming = p.data.deck[4].id;
    let next = p.data.deck[5].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: cast,
            target: Point { x: 20., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    let p = player(&b);
    let snap = p.data.snapshot(&b.config);
    assert_eq!(snap.hand[0].id, incoming);
    assert_eq!(snap.hand[0].cost, 1.);
    assert_eq!(snap.hand[1].cost, 1.);
    assert_eq!(snap.preview.as_ref().unwrap().id, next);
    assert_eq!(snap.preview.as_ref().unwrap().cost, 2.);
    assert!(!p.data.deck[4].parameters.contains_key("hand_discount"));
    assert_eq!(
        b.config.card_definitions["speed_increasing_spell"].base_cost,
        original_base
    );
    assert_eq!(p.data.deck.iter().find(|c| c.id == cast).unwrap().cost, 5.);
}
#[test]
fn renew_respects_healing_reduction_and_maximum_health() {
    for (health, multiplier, expected) in [(500., 0.4, 570.), (1000., 1., 1000.), (990., 1., 1000.)]
    {
        let mut cfg = test_config();
        cfg.player_max_health = 1000.;
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        let p = player_mut(&mut b);
        p.unit.dynamic.health = health;
        p.unit
            .modifiers
            .register(StateId(998), 0, Modifier::HealingTaken(multiplier), false);
        p.unit
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        p.data.deck[0].kind = "speed_increasing_spell".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        let id = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 20., y: 80. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        assert_eq!(player(&b).unit.dynamic.health, expected);
    }
}
#[test]
fn rejected_renew_does_not_consume_or_change_instance() {
    let mut cfg = test_config();
    cfg.mana_initial = 0.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "speed_increasing_spell".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].clone();
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card.id,
            target: Point { x: 20., y: 80. },
        }],
        0.05,
    );
    let p = player(&b);
    assert_eq!(p.data.deck[0], card);
    assert!((p.data.mana - 0.05 / 1e12).abs() < 1e-18);
    assert!(p.data.last_spell.is_none());
}
#[test]
fn independent_renew_executes_without_player_card_transaction() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 5.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    player_mut(&mut b).unit.dynamic.health = 500.;
    let before = player(&b).data.deck.clone();
    let definition = &b.config.card_definitions["speed_increasing_spell"];
    let mut values = definition.parameters.clone();
    values.extend(definition.levels[&18].clone());
    let context = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "speed_increasing_spell".into(),
        played_kind: "speed_increasing_spell".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "speed_increasing_spell".into(),
        values,
        level: 18,
        source: StateId(1),
        owner: 1,
        team: Team::A,
        target: Point { x: 20., y: 80. },
        origin: None,
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    b.enqueue(crate::cards::execute(context).unwrap());
    b.advance(vec![], 0.05);
    let p = player(&b);
    assert_eq!(p.unit.dynamic.health, 675.);
    assert!((p.data.mana - 5.).abs() < 1e-10);
    assert_eq!(
        p.data.deck.iter().map(|c| c.id).collect::<Vec<_>>(),
        before.iter().map(|c| c.id).collect::<Vec<_>>()
    );
    assert!(!b
        .events
        .iter()
        .any(|event| matches!(event.event, crate::cards::CardEvent::PlayerCardAccepted(..))));
}
#[test]
fn renew_non_player_source_heals_source_and_discounts_only_owner() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 5.;
    let mut b = Battle::new(cfg);
    let log = Log::default();
    let mut unit = Fake::new(0, Action::Nothing, &log).unit(200., false);
    unit.unit.as_mut().unwrap().team = Team::A;
    let source = b.insert_initial(Box::new(unit));
    let owner_before = player(&b)
        .data
        .deck
        .iter()
        .map(|c| c.id)
        .collect::<Vec<_>>();
    let other_before = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck
        .clone();
    let def = &b.config.card_definitions["speed_increasing_spell"];
    let mut values = def.parameters.clone();
    values.extend(def.levels[&18].clone());
    let ctx = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "speed_increasing_spell".into(),
        played_kind: "speed_increasing_spell".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "speed_increasing_spell".into(),
        values,
        level: 18,
        source,
        owner: 1,
        team: Team::A,
        target: Point { x: 20., y: 80. },
        origin: None,
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    b.enqueue(crate::cards::execute(ctx).unwrap());
    b.advance(vec![], 0.05);
    assert_eq!(b.active[&source].unit().unwrap().dynamic.health, 375.);
    assert_eq!(player(&b).unit.dynamic.health, 1000.);
    assert_eq!(
        player(&b)
            .data
            .deck
            .iter()
            .map(|c| c.id)
            .collect::<Vec<_>>(),
        owner_before
    );
    assert!(player(&b)
        .data
        .deck
        .iter()
        .take(4)
        .all(|c| c.parameters.get("hand_discount") == Some(&1.)));
    assert_eq!(
        b.active[&StateId(2)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .deck,
        other_before
    );
}
#[test]
fn spell_copier_copies_renew_at_her_own_level_without_consuming_original() {
    for (echo, level, heal) in [
        ("cheap_spell_caster", 17, 164.),
        ("expensive_spell_caster", 22, 229.),
    ] {
        let mut cfg = test_config();
        cfg.player_max_health = 1000.;
        cfg.mana_initial = 10.;
        cfg.card_definitions
            .get_mut("speed_increasing_spell")
            .unwrap()
            .base_cost = 3.;
        cfg.test_companions = vec!["spell_copier".into()];
        cfg.test_card_levels.insert("spell_copier".into(), level);
        let mut b = Battle::new(cfg);
        let p = player_mut(&mut b);
        p.data.echo = Some(echo.into());
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 30., y: 80. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        let spell_copier = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .unwrap()
            .0;
        b.active
            .get_mut(&spell_copier)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .health = 100.;
        let p = player_mut(&mut b);
        p.unit.dynamic.health = 500.;
        p.data.deck[0].kind = "speed_increasing_spell".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 20., y: 80. },
            }],
            0.05,
        );
        let mut copied = false;
        for _ in 0..50 {
            b.advance(vec![], 0.05);
            copied |= b.events.iter().any(|e| matches!(&e.event, crate::cards::CardEvent::EffectExecuted(c) if c.effect_id == "speed_increasing_spell" && c.invocation == crate::cards::Invocation::Effect && c.source == spell_copier && c.owner == 1 && c.level == level && c.values.get("heal") == Some(&heal)));
        }
        assert!(copied);
        assert!(!b.active[&spell_copier].unit_visual_status().unwrap().1);
        assert_eq!(
            b.active[&spell_copier].unit().unwrap().dynamic.health,
            100. + heal
        );
        let expected = if echo == "cheap_spell_caster" {
            705.
        } else {
            675.
        };
        assert!((player(&b).unit.dynamic.health - expected).abs() < 1e-9);
        if echo == "expensive_spell_caster" {
            assert_eq!(player(&b).data.echo_cast_count, 1);
        }
        assert!(player(&b)
            .data
            .deck
            .iter()
            .take(4)
            .all(|c| c.parameters.get("hand_discount") == Some(&2.)));
        let original = player(&b).data.deck.iter().find(|c| c.id == card).unwrap();
        assert_eq!(original.cost, 5.);
        assert_eq!(original.parameters["successful_uses"], 1.);
    }
}
#[test]
fn renew_same_grade_heal_rescues_from_lethal_damage_before_death_check() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let log = Log::default();
    player_mut(&mut b).unit.dynamic.health = 100.;
    let def = &b.config.card_definitions["speed_increasing_spell"];
    let mut values = def.parameters.clone();
    values.extend(def.levels[&18].clone());
    let ctx = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "speed_increasing_spell".into(),
        played_kind: "speed_increasing_spell".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "speed_increasing_spell".into(),
        values,
        level: 18,
        source: StateId(1),
        owner: 1,
        team: Team::A,
        target: Point { x: 20., y: 80. },
        origin: None,
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    b.insert_initial(crate::cards::execute(ctx).unwrap());
    b.insert_initial(Box::new(Fake::new(2, Action::Hit(StateId(1), 150.), &log)));
    b.advance(vec![], 0.05);
    assert_eq!(player(&b).unit.dynamic.health, 125.);
    assert!(!player(&b).dead);
    assert!(b.result.is_none());
}
#[test]
fn sand_and_renew_preserve_existing_player_movement() {
    for kind in ["exploding_sand", "speed_increasing_spell"] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        let p = player_mut(&mut b);
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = if kind == "exploding_sand" { 2. } else { 4. };
        let id = p.data.deck[0].id;
        b.advance_inputs(
            vec![
                Input::Move(Command {
                    player: 1,
                    target: Point { x: 90., y: 80. },
                }),
                Input::Cast {
                    player: 1,
                    card_id: id,
                    target: Point { x: 120., y: 80. },
                },
            ],
            0.05,
        );
        assert!(player(&b).data.movement.is_some(), "{kind}");
        let before = player(&b).unit.dynamic.position;
        b.advance(vec![], 0.05);
        assert_ne!(player(&b).unit.dynamic.position, before, "{kind}");
    }
}
#[test]
fn thrown_essence_heals_seven_distinct_pulses_after_landing() {
    for echo in [None, Some("cheap_spell_caster")] {
        let mut cfg = test_config();
        cfg.player_max_health = 1000.;
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let p = player_mut(&mut b);
        p.data.echo = echo.map(str::to_string);
        p.unit.dynamic.health = 500.;
        p.data.deck[0].kind = "area_heal".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        let card = p.data.deck[0].id;
        let target = p.unit.dynamic.position;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target,
            }],
            0.05,
        );
        assert_eq!(player(&b).unit.dynamic.health, 500.);
        for _ in 0..150 {
            b.advance(vec![], 0.05);
        }
        let expected = 500. + if echo.is_some() { 377. } else { 325. };
        assert!((player(&b).unit.dynamic.health - expected).abs() < 1e-8);
        let heals = b
            .snapshot()
            .visual_effects
            .iter()
            .filter(|v| v.kind == "heal")
            .count();
        assert_eq!(heals, 7);
    }
}
#[test]
fn mist_heals_both_teams_and_tracks_single_team_invisibility() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        let u = b.active.get_mut(&id).unwrap().unit_mut().unwrap();
        u.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        u.dynamic.health = 500.;
    }
    let center = player(&b).unit.dynamic.position;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point {
        x: center.x + 10.,
        y: center.y,
    };
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "hiding_fog".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: center,
        }],
        0.05,
    );
    for _ in 0..20 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(player(&b).unit.dynamic.health, 537.);
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 537.);
    assert!(!player(&b).unit.effective().invisible);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position
        .x = 150.;
    b.advance(vec![], 0.05);
    assert!(player(&b).unit.effective().invisible);
    let view = BattleView {
        active: &b.active,
        dt: b.dt,
        events: &b.events,
        tick: b.tick,
        grade: Grade(0),
        bounds: b.config.battlefield_bounds(),
        config: &b.config,
    };
    assert!(!crate::targeting::ranked_enemies(
        &view,
        Point { x: 150., y: 80. },
        Team::B,
        1000.,
        |_, _| true,
        |_| 0
    )
    .iter()
    .any(|candidate| candidate.id == StateId(1)));
    player_mut(&mut b).unit.dynamic.position.x = 150.;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = center;
    b.advance(vec![], 0.05);
    assert!(!player(&b).unit.effective().invisible);
    assert!(b.active[&StateId(2)].unit().unwrap().effective().invisible);
}
#[test]
fn mist_damage_reveals_enemy_only_and_restarts_cooldown() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let center = player(&b).unit.dynamic.position;
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "hiding_fog".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 2.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: center,
        }],
        0.05,
    );
    for _ in 0..20 {
        b.advance(vec![], 0.05);
    }
    assert!(player(&b).unit.effective().invisible);
    assert!(b.snapshot().for_player(1).players.iter().any(|p| p.id == 1));
    assert!(!b.snapshot().for_player(2).players.iter().any(|p| p.id == 1));
    // A synthetic ally verifies team-based visibility without adding 2v2.
    let mut team_snapshot = b.snapshot();
    let mut ally = team_snapshot
        .players
        .iter()
        .find(|p| p.id == 1)
        .unwrap()
        .clone();
    ally.id = 3;
    team_snapshot.players.push(ally);
    assert!(team_snapshot
        .for_player(3)
        .players
        .iter()
        .any(|p| p.id == 1));
    let before = player(&b).unit.dynamic.health;
    player_mut(&mut b)
        .unit
        .modifiers
        .grant_shield(StateId(998), 10.);
    let log = Arc::default();
    let source = b.insert_initial(Box::new(Fake::new(2, Action::Hit(StateId(1), 10.), &log)));
    b.advance(vec![], 0.05);
    assert!(!player(&b).unit.effective().invisible);
    assert_eq!(player(&b).unit.dynamic.health, before);
    assert!(b.snapshot().for_player(2).players.iter().any(|p| p.id == 1));
    for _ in 0..20 {
        b.advance(vec![], 0.05);
    }
    b.active.remove(&source);
    for _ in 0..38 {
        b.advance(vec![], 0.05);
    }
    assert!(!player(&b).unit.effective().invisible);
    for _ in 0..3 {
        b.advance(vec![], 0.05);
    }
    assert!(player(&b).unit.effective().invisible);
    player_mut(&mut b).unit.dynamic.position.x = 150.;
    b.advance(vec![], 0.05);
    assert!(!player(&b).unit.effective().invisible);
}
#[test]
fn cheap_spell_caster_rounding_uses_exact_integer_ratios() {
    assert_eq!(echo_amount(1., 140), 1.);
    assert_eq!(echo_amount(5., 140), 7.);
    assert_eq!(echo_amount(15., 117), 18.);
    assert_eq!(echo_amount(50., 117), 59.);
    assert_eq!(echo_amount(175., 117), 205.);
    assert_eq!(echo_amount(152., 140), 213.);
}
#[test]
fn forced_puller_hits_first_player_pulls_without_crossing_midline_and_roots() {
    let mut cfg = test_config();
    cfg.player_max_health = 2000.;
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 50.), (2, 150.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "forced_puller".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 150., y: 80. },
        }],
        0.05,
    );
    assert!((player(&b).data.mana - 6.).abs() < 1e-9);
    for _ in 0..40 {
        b.advance(vec![], 0.05);
    }
    let target = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(target.dynamic.health, 1495.);
    assert!(target.dynamic.position.x >= 100. && target.dynamic.position.x < 120.);
    assert!(target.effective().block_move);
    assert!(!target.effective().block_cast);
    for _ in 0..60 {
        b.advance(vec![], 0.05);
    }
    assert!(!b.active[&StateId(2)].unit().unwrap().effective().block_move);
}
#[test]
fn forced_puller_root_starts_when_pull_reaches_midline() {
    let mut cfg = test_config();
    cfg.player_max_health = 2000.;
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 0.), (2, 180.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "forced_puller".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 180., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..102 {
        b.advance(vec![], 1. / 60.);
    }
    let target = b.active[&StateId(2)].unit().unwrap();
    assert!((target.dynamic.position.x - 100.).abs() < 1e-6);
    assert!(
        target.effective().block_move,
        "root must not wait for an unreachable endpoint"
    );
}
#[test]
fn forced_puller_interrupted_pull_does_not_apply_a_later_root() {
    let mut cfg = test_config();
    cfg.player_max_health = 2000.;
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 0.), (2, 180.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "forced_puller".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 180., y: 80. },
        }],
        0.05,
    );
    for _ in 0..23 {
        b.advance(vec![], 0.05);
    }
    let from = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    assert!(from.x < 180. && from.x > 100., "pull must be underway");
    b.enqueue(Box::new(
        crate::movement::ForcedMove::new(
            StateId(2),
            from,
            Point {
                x: from.x + 10.,
                y: from.y,
            },
            0.25,
        )
        .unwrap()
        .relative()
        .with_priority(1)
        .with_source(9, "test_takeover"),
    ));
    for _ in 0..35 {
        b.advance(vec![], 0.05);
    }
    assert!(!b.active[&StateId(2)].unit().unwrap().effective().block_move);
}
#[test]
fn forced_puller_immunity_during_pull_cancels_old_root() {
    let mut cfg = test_config();
    cfg.player_max_health = 2000.;
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 0.), (2, 180.)] {
        let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
        unit.dynamic.position = Point { x, y: 80. };
        unit.modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "forced_puller".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 180., y: 80. },
        }],
        0.05,
    );
    for _ in 0..23 {
        b.advance(vec![], 0.05);
    }
    let target = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    assert!(target.dynamic.position.x < 180. && target.dynamic.position.x > 100.);
    target
        .modifiers
        .register(StateId(998), 0, Modifier::ControlImmune, false);
    for _ in 0..4 {
        b.advance(vec![], 0.05);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(998));
    for _ in 0..30 {
        b.advance(vec![], 0.05);
    }
    assert!(!b.active[&StateId(2)].unit().unwrap().effective().block_move);
}
#[test]
fn forced_puller_immunity_blocks_control_but_not_damage_and_misses_are_legal() {
    for immune in [false, true] {
        let mut cfg = test_config();
        cfg.player_max_health = 2000.;
        cfg.player_attack_range = 1.;
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 50.), (2, 150.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x, y: 80. };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
            if id == 2 && immune {
                unit.modifiers
                    .register(StateId(998), 0, Modifier::ControlImmune, false);
            }
        }
        let p = player_mut(&mut b);
        p.data.deck[0].kind = "forced_puller".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        let card = p.data.deck[0].id;
        let target = if immune {
            Point { x: 150., y: 80. }
        } else {
            Point { x: 50., y: 130. }
        };
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target,
            }],
            0.05,
        );
        for _ in 0..50 {
            b.advance(vec![], 0.05);
        }
        let target = b.active[&StateId(2)].unit().unwrap();
        assert_eq!(target.dynamic.health, if immune { 1495. } else { 2000. });
        assert!((target.dynamic.position.x - 150.).abs() < 1e-9);
        assert!(!target.effective().block_move);
        assert!(!player(&b).data.deck.iter().take(4).any(|c| c.id == card));
    }
}
#[test]
fn forced_puller_level_table_drives_real_damage() {
    for (level, damage) in [(6, 223.), (9, 274.), (18, 505.), (21, 618.)] {
        let mut cfg = test_config();
        cfg.player_max_health = 2000.;
        cfg.player_attack_range = 1.;
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        for (id, x) in [(1, 50.), (2, 150.)] {
            let unit = b.active.get_mut(&StateId(id)).unwrap().unit_mut().unwrap();
            unit.dynamic.position = Point { x, y: 80. };
            unit.modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let p = player_mut(&mut b);
        p.data.deck[0].kind = "forced_puller".into();
        p.data.deck[0].level = level;
        p.data.deck[0].cost = 4.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 150., y: 80. },
            }],
            0.05,
        );
        for _ in 0..25 {
            b.advance(vec![], 0.05);
        }
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            2000. - damage,
            "level {level}"
        );
    }
}
#[test]
fn forced_puller_strip_stops_at_first_enemy() {
    let mut cfg = test_config();
    cfg.player_attack_range = 1.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 150., y: 150. };
    let log = Log::default();
    let mut enemies = Vec::new();
    for x in [90., 120.] {
        let mut enemy = Fake::new(0, Action::Nothing, &log).unit(1000., false);
        let unit = enemy.unit.as_mut().unwrap();
        unit.team = Team::B;
        unit.base.max_health = 1000.;
        unit.dynamic.position = Point { x, y: 80. };
        enemies.push(b.insert_initial(Box::new(enemy)));
    }
    let p = player_mut(&mut b);
    p.unit.dynamic.position = Point { x: 50., y: 80. };
    p.data.deck[0].kind = "forced_puller".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        0.05,
    );
    for _ in 0..24 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&enemies[0]].unit().unwrap().dynamic.health, 495.);
    assert_eq!(b.active[&enemies[1]].unit().unwrap().dynamic.health, 1000.);
}
#[test]
fn channel_heals_eight_times_and_rejects_invalid_target() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.unit.dynamic.health = 500.;
    p.data.deck[0].kind = "healing_drip".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let id = p.data.deck[0].id;
    let own = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 150., y: 80. },
        }],
        0.05,
    );
    assert_eq!(player(&b).data.deck[0].id, id);
    assert!((player(&b).data.mana - 10.).abs() < 1e-9);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: own,
        }],
        0.05,
    );
    for _ in 0..170 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(player(&b).unit.dynamic.health, 808.);
    assert_eq!(
        b.snapshot()
            .visual_effects
            .iter()
            .filter(|v| v.kind == "heal")
            .count(),
        8
    );
}
#[test]
fn heal_channel_clamps_aim_and_selects_nearest_intersecting_ally() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let mut b = Battle::new(cfg);
    let log = Log::default();
    let mut ids = Vec::new();
    for x in [132., 140.] {
        let mut ally = Fake::new(0, Action::Nothing, &log).unit(100., false);
        let unit = ally.unit.as_mut().unwrap();
        unit.team = Team::A;
        unit.dynamic.position = Point { x, y: 80. };
        ids.push(b.insert_initial(Box::new(ally)));
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "healing_drip".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 195., y: 80. },
        }],
        0.05,
    );
    for _ in 0..20 {
        b.advance(vec![], 0.05);
    }
    assert!(b.active[&ids[0]].unit().unwrap().dynamic.health > 100.);
    assert_eq!(b.active[&ids[1]].unit().unwrap().dynamic.health, 100.);
}
#[test]
fn self_targeted_heal_uses_authoritative_current_position_for_both_players() {
    for id in [1, 2] {
        let mut cfg = test_config();
        cfg.player_max_health = 1000.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut b = Battle::new(cfg);
        for state in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&state)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.health = 500.;
        let stale = p.unit.dynamic.position;
        p.unit.dynamic.position.x += if id == 1 { 10. } else { -10. };
        p.data.deck[0].kind = "healing_drip".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::CastSelf {
                player: id as usize,
                card_id: card,
                target: stale,
            }],
            0.05,
        );
        for _ in 0..170 {
            b.advance(vec![], 0.05);
        }
        let p = b.active[&StateId(id)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert_eq!(p.unit.dynamic.health, 808.);
        assert!(!p.data.deck.iter().take(4).any(|c| c.id == card));
    }
}
#[test]
fn self_target_flag_is_rejected_for_non_friendly_target_card() {
    let mut b = Battle::new(test_config());
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "test_instant".into();
    p.data.deck[0].cost = 0.;
    let card = p.data.deck[0].id;
    let target = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::CastSelf {
            player: 1,
            card_id: card,
            target,
        }],
        0.01,
    );
    assert_eq!(player(&b).data.deck[0].id, card);
}
#[test]
fn queued_self_heal_tracks_caster_after_the_original_pointer_position_is_stale() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.unit.dynamic.health = 500.;
    p.unit
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    p.data.deck[1].kind = "healing_drip".into();
    p.data.deck[1].level = 18;
    p.data.deck[1].cost = 3.;
    let disarm = p.data.deck[0].id;
    let heal = p.data.deck[1].id;
    let stale = p.unit.dynamic.position;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: disarm,
                target: Point { x: 100., y: 80. },
            },
            Input::CastSelf {
                player: 1,
                card_id: heal,
                target: stale,
            },
        ],
        0.05,
    );
    assert!(matches!(
        player(&b).data.queued_casts.front(),
        Some(player::QueuedCast::SelfCard(..))
    ));
    player_mut(&mut b).unit.dynamic.position.x += 10.;
    for _ in 0..60 {
        b.advance(vec![], 0.05);
    }
    assert!(player(&b).data.queued_casts.is_empty());
    assert!(player(&b).unit.dynamic.health > 500.);
    assert!(!player(&b).data.deck.iter().take(4).any(|c| c.id == heal));
}
#[test]
fn channel_tracks_ally_and_stops_after_edge_range_is_exceeded() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let log = Log::default();
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let mut ally = Fake::new(0, Action::Nothing, &log).unit(500., false);
    ally.unit.as_mut().unwrap().base.max_health = 1000.;
    ally.unit.as_mut().unwrap().dynamic.position = Point { x: 100., y: 80. };
    let ally = b.insert_initial(Box::new(ally));
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "healing_drip".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 100., y: 80. },
        }],
        0.05,
    );
    for _ in 0..15 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&ally].unit().unwrap().dynamic.health, 577.);
    b.active
        .get_mut(&ally)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 165., y: 80. };
    for _ in 0..50 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&ally].unit().unwrap().dynamic.health, 577.);
}
#[test]
fn channel_uses_both_collision_radii_at_break_distance() {
    for extra in [0., 0.001] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.player_attack_range = 1.;
        let mut b = Battle::new(cfg);
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        let log = Log::default();
        let mut ally = Fake::new(0, Action::Nothing, &log).unit(500., false);
        let u = ally.unit.as_mut().unwrap();
        u.base.max_health = 1000.;
        u.dynamic.position = Point { x: 70., y: 80. };
        let ally = b.insert_initial(Box::new(ally));
        let caster = player_mut(&mut b);
        caster
            .unit
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
        caster.data.deck[0].kind = "healing_drip".into();
        caster.data.deck[0].level = 18;
        caster.data.deck[0].cost = 3.;
        let card = caster.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 70., y: 80. },
            }],
            0.05,
        );
        for _ in 0..15 {
            b.advance(vec![], 0.05);
        }
        let before = b.active[&ally].unit().unwrap().dynamic.health;
        assert!(before > 500.);
        let caster_position = player(&b).unit.dynamic.position;
        let radius_sum = player(&b).unit.hit_radius + b.active[&ally].unit().unwrap().hit_radius;
        b.active
            .get_mut(&ally)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point {
            x: caster_position.x + 90. + radius_sum + extra,
            y: caster_position.y,
        };
        for _ in 0..30 {
            b.advance(vec![], 0.05);
        }
        let after = b.active[&ally].unit().unwrap().dynamic.health;
        if extra == 0. {
            assert!(after > before, "edge distance 90 must remain connected");
        } else {
            assert_eq!(after, before, "edge distance over 90 must break");
        }
    }
}
#[test]
fn channel_keeps_original_target_when_another_ally_moves_closer() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 1.;
    let mut b = Battle::new(cfg);
    let log = Log::default();
    let mut allies = Vec::new();
    for x in [70., 110.] {
        let mut ally = Fake::new(0, Action::Nothing, &log).unit(500., false);
        let unit = ally.unit.as_mut().unwrap();
        unit.team = Team::A;
        unit.base.max_health = 1000.;
        unit.dynamic.position = Point { x, y: 80. };
        allies.push(b.insert_initial(Box::new(ally)));
    }
    let p = player_mut(&mut b);
    p.unit
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    p.data.deck[0].kind = "healing_drip".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 70., y: 80. },
        }],
        0.05,
    );
    for _ in 0..15 {
        b.advance(vec![], 0.05);
    }
    let first = b.active[&allies[0]].unit().unwrap().dynamic.health;
    assert!(first > 500.);
    b.active
        .get_mut(&allies[1])
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 70., y: 80. };
    for _ in 0..30 {
        b.advance(vec![], 0.05);
    }
    assert!(b.active[&allies[0]].unit().unwrap().dynamic.health > first);
    assert_eq!(b.active[&allies[1]].unit().unwrap().dynamic.health, 500.);
}
#[test]
fn channel_knockback_interrupts_but_immobilize_alone_does_not() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.unit.dynamic.health = 500.;
    p.unit
        .modifiers
        .register(StateId(997), 0, Modifier::BlockMove, true);
    p.unit
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    p.data.deck[0].kind = "healing_drip".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let id = p.data.deck[0].id;
    let pos = p.unit.dynamic.position;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(999), 0, Modifier::BlockAttack, false);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: pos,
        }],
        0.05,
    );
    for _ in 0..15 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(player(&b).unit.dynamic.health, 538.5);
    b.enqueue(Box::new(
        crate::movement::ForcedMove::new(
            StateId(1),
            pos,
            Point {
                x: pos.x + 5.,
                y: pos.y,
            },
            0.3,
        )
        .unwrap(),
    ));
    for _ in 0..40 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(player(&b).unit.dynamic.health, 538.5);
}
#[test]
fn shield_follows_measured_14_and_18_level_decay() {
    for echo in [None, Some("cheap_spell_caster")] {
        for (level, values) in [
            (
                14,
                vec![
                    315., 283., 252., 220., 189., 157., 132., 107., 94., 81., 69., 56., 44., 31.,
                    18., 6., 0.,
                ],
            ),
            (
                18,
                vec![
                    413., 371., 330., 289., 247., 206., 173., 140., 123., 107., 90., 74., 57., 41.,
                    24., 8., 0.,
                ],
            ),
        ] {
            let mut cfg = test_config();
            cfg.mana_initial = 10.;
            let mut b = Battle::new(cfg);
            for id in [StateId(1), StateId(2)] {
                b.active
                    .get_mut(&id)
                    .unwrap()
                    .unit_mut()
                    .unwrap()
                    .modifiers
                    .register(StateId(999), 0, Modifier::BlockAttack, false);
            }
            let p = player_mut(&mut b);
            p.data.echo = echo.map(str::to_string);
            p.data.deck[0].kind = "small_shield".into();
            p.data.deck[0].level = level;
            p.data.deck[0].cost = 3.;
            let card = p.data.deck[0].id;
            let target = p.unit.dynamic.position;
            b.advance_inputs(
                vec![Input::Cast {
                    player: 1,
                    card_id: card,
                    target,
                }],
                0.05,
            );
            for _ in 0..30 {
                if player(&b).unit.modifiers.shield_total() > 0. {
                    break;
                }
                b.advance(vec![], 0.05);
            }
            assert_eq!(player(&b).unit.modifiers.shield_total(), values[0]);
            let times = [
                0.4, 0.8, 1.2, 1.6, 2., 2.5, 3., 3.5, 4., 4.5, 5., 5.5, 6., 6.5, 7., 7.5,
            ];
            let mut ticks = 0;
            for (i, time) in times.iter().enumerate() {
                let goal = (time / 0.05_f64).round() as usize;
                while ticks < goal {
                    b.advance(vec![], 0.05);
                    ticks += 1;
                }
                assert_eq!(
                    player(&b).unit.modifiers.shield_total(),
                    values[i + 1],
                    "level={level}, time={time}"
                );
            }
        }
    }
}
#[test]
fn shield_absorbs_damage_and_does_not_restore_damage_on_decay() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let log = Log::default();
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "small_shield".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let card = p.data.deck[0].id;
    let target = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target,
        }],
        0.05,
    );
    for _ in 0..30 {
        if player(&b).unit.modifiers.shield_total() > 0. {
            break;
        }
        b.advance(vec![], 0.05);
    }
    let attacker = b.insert_initial(Box::new(Fake::new(3, Action::Hit(StateId(1), 100.), &log)));
    b.advance(vec![], 0.05);
    action(&mut b, attacker, Action::Nothing);
    assert_eq!(player(&b).unit.dynamic.health, 100.);
    assert_eq!(player(&b).unit.modifiers.shield_total(), 313.);
    for _ in 0..8 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(player(&b).unit.modifiers.shield_total(), 271.);
}
#[test]
fn shield_is_applied_to_allies_and_not_enemies() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let log = Log::default();
    let mut ally = Fake::new(0, Action::Nothing, &log).unit(100., false);
    ally.unit.as_mut().unwrap().dynamic.position = Point { x: 55., y: 80. };
    let ally = b.insert_initial(Box::new(ally));
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 55., y: 80. };
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "small_shield".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 55., y: 80. },
        }],
        0.05,
    );
    for _ in 0..15 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(player(&b).unit.modifiers.shield_total(), 413.);
    assert_eq!(
        b.active[&ally].unit().unwrap().modifiers.shield_total(),
        413.
    );
    assert_eq!(
        b.active[&StateId(2)]
            .unit()
            .unwrap()
            .modifiers
            .shield_total(),
        0.
    );
}
#[test]
fn dome_decay_uses_rounded_initial_fraction_until_depleted() {
    for (level, initial, decay, steps) in [
        (13, 792., 158., 6),
        (18, 1110., 222., 5),
        (19, 1188., 238., 5),
    ] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let p = player_mut(&mut b);
        p.data.deck[0].kind = "big_shield".into();
        p.data.deck[0].level = level;
        p.data.deck[0].cost = 5.;
        let card = p.data.deck[0].id;
        let target = p.unit.dynamic.position;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target,
            }],
            0.05,
        );
        for _ in 0..30 {
            if b.active.values().any(|s| s.barrier().is_some()) {
                break;
            }
            b.advance(vec![], 0.05);
        }
        assert!(b.active.values().any(|s| s.barrier().is_some()));
        for n in 1..=steps {
            for _ in 0..40 {
                b.advance(vec![], 0.05);
            }
            let hp = b.active.values().find_map(|s| s.barrier().map(|v| v.3));
            let expected = initial - decay * n as f64;
            if n == steps {
                assert!(hp.is_none(), "level {level}");
            } else {
                assert_eq!(hp, Some(expected), "level {level} step {n}");
            }
        }
    }
}
#[test]
fn dome_cast_is_clamped_to_range_and_current_half() {
    for (id, requested) in [
        (1, Point { x: 190., y: 150. }),
        (2, Point { x: 10., y: 150. }),
    ] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        let mut battle = Battle::new(cfg);
        let p = battle
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.data.deck[0].kind = "big_shield".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 5.;
        let card = p.data.deck[0].id;
        let origin = p.unit.dynamic.position;
        battle.advance_inputs(
            vec![Input::Cast {
                player: id as usize,
                card_id: card,
                target: requested,
            }],
            0.05,
        );
        let ctx = &battle.active[&StateId(id)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .casting
            .as_ref()
            .expect("valid clamped cast")
            .context;
        assert!(ctx.target.distance(origin) <= 100. + 1e-9);
        assert!(if id == 1 {
            ctx.target.x <= 100.
        } else {
            ctx.target.x >= 100.
        });
    }
}
#[test]
fn dome_intercepts_outside_enemy_damage_after_spawn() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let log = Log::default();
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "big_shield".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    let target = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target,
        }],
        0.05,
    );
    for _ in 0..30 {
        if b.active.values().any(|s| s.barrier().is_some()) {
            break;
        }
        b.advance(vec![], 0.05);
    }
    let hitter = b.insert_initial(Box::new(Fake::new(
        2,
        Action::HitFrom(StateId(1), 100., StateId(2)),
        &log,
    )));
    b.advance(vec![], 0.05);
    action(&mut b, hitter, Action::Nothing);
    assert_eq!(player(&b).unit.dynamic.health, 100.);
    assert_eq!(
        b.active.values().find_map(|s| s.barrier().map(|v| v.3)),
        Some(1010.)
    );
}
#[test]
fn dome_decay_and_higher_grade_damage_both_commit() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "big_shield".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    let target = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target,
        }],
        0.05,
    );
    while !b.active.values().any(|s| s.barrier().is_some()) {
        b.advance(vec![], 0.05);
    }
    // The dome has not yet run its first Grade 1 step on activation.
    for _ in 0..39 {
        b.advance(vec![], 0.05);
    }
    let log = Log::default();
    b.insert_initial(Box::new(Fake::new(
        2,
        Action::HitFrom(StateId(1), 100., StateId(2)),
        &log,
    )));
    b.advance(vec![], 0.05);
    assert_eq!(
        b.active.values().find_map(|s| s.barrier().map(|v| v.3)),
        Some(788.)
    );
    assert_eq!(player(&b).unit.dynamic.health, 100.);
}
#[test]
fn normal_attack_targets_and_hits_enemy_dome() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_attack_range = 200.;
    cfg.player_attack_damage = 43.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let defender = player_mut(&mut b);
    defender.data.deck[0].kind = "big_shield".into();
    defender.data.deck[0].level = 18;
    defender.data.deck[0].cost = 5.;
    let card = defender.data.deck[0].id;
    let target = defender.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target,
        }],
        0.05,
    );
    for _ in 0..30 {
        if b.active.values().any(|s| s.barrier().is_some()) {
            break;
        }
        b.advance(vec![], 0.05);
    }
    assert_eq!(
        b.active.values().find_map(|s| s.barrier().map(|v| v.3)),
        Some(1110.)
    );
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove(StateId(999), 0);
    for _ in 0..30 {
        b.advance(vec![], 0.05);
        if b.active
            .values()
            .find_map(|s| s.barrier().map(|v| v.3))
            .is_some_and(|hp| hp < 1110.)
        {
            break;
        }
    }
    assert_eq!(
        b.active.values().find_map(|s| s.barrier().map(|v| v.3)),
        Some(1067.)
    );
    assert_eq!(player(&b).unit.dynamic.health, 100.);
}
#[test]
fn spell_copier_attacks_enemy_dome_through_common_target_interface() {
    let mut cfg = test_config();
    cfg.test_companions = vec!["spell_copier".into()];
    cfg.test_card_levels.insert("spell_copier".into(), 18);
    cfg.mana_initial = 10.;
    cfg.card_definitions
        .get_mut("big_shield")
        .unwrap()
        .parameters
        .insert("decay_interval".into(), 100.);
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let defender = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    defender.unit.dynamic.position = Point { x: 115., y: 80. };
    defender.data.deck[0].kind = "big_shield".into();
    defender.data.deck[0].level = 18;
    defender.data.deck[0].cost = 5.;
    let dome = defender.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: dome,
            target: Point { x: 115., y: 80. },
        }],
        0.05,
    );
    for _ in 0..30 {
        if b.active.values().any(|s| s.barrier().is_some()) {
            break;
        }
        b.advance(vec![], 0.05);
    }
    assert_eq!(
        b.active.values().find_map(|s| s.barrier().map(|v| v.3)),
        Some(1110.)
    );
    let attacker = player_mut(&mut b);
    attacker.data.companion_elapsed = attacker.data.companion_duration;
    let companion = attacker.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 70., y: 80. },
        }],
        0.05,
    );
    for _ in 0..90 {
        b.advance(vec![], 0.05);
        if b.active
            .values()
            .find_map(|s| s.barrier().map(|v| v.3))
            .is_some_and(|hp| hp < 1110.)
        {
            break;
        }
    }
    assert_eq!(
        b.active.values().find_map(|s| s.barrier().map(|v| v.3)),
        Some(1047.)
    );
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 100.);
}
#[test]
fn projectile_and_storm_cards_target_enemy_dome() {
    for kind in [
        "circling_birds",
        "bouncing_dart",
        "bouncing_aoe",
        "random_lightning",
    ] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let defender = b
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        defender.unit.dynamic.position = Point { x: 140., y: 80. };
        defender.data.deck[0].kind = "big_shield".into();
        defender.data.deck[0].level = 18;
        defender.data.deck[0].cost = 5.;
        let dome_card = defender.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 2,
                card_id: dome_card,
                target: Point { x: 140., y: 80. },
            }],
            0.05,
        );
        for _ in 0..40 {
            if b.active.values().any(|s| s.barrier().is_some()) {
                break;
            }
            b.advance(vec![], 0.05);
        }
        assert!(
            b.active.values().any(|s| s.barrier().is_some()),
            "dome did not spawn"
        );
        let view = serde_json::to_value(b.snapshot().for_player(1)).unwrap();
        let visible = view["units"]
            .as_array()
            .unwrap()
            .iter()
            .find(|u| u["name"] == "big_shield")
            .unwrap();
        assert_eq!(visible["level"], 18);
        assert_eq!(visible["team"], "b");
        assert_eq!(visible["health"], 1110.);
        assert_eq!(visible["hit_radius"], 20.);
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 180., y: 5. };
        let attacker = player_mut(&mut b);
        attacker.unit.dynamic.position = Point { x: 65., y: 80. };
        attacker.data.deck[0].kind = kind.into();
        attacker.data.deck[0].level = 18;
        attacker.data.deck[0].cost = 5.;
        let card = attacker.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 140., y: 80. },
            }],
            0.05,
        );
        for _ in 0..35 {
            b.advance(vec![], 0.05);
            if b.active
                .values()
                .find_map(|s| s.barrier().map(|v| v.3))
                .is_some_and(|hp| hp < 1110.)
            {
                break;
            }
        }
        let hp = b
            .active
            .values()
            .find_map(|s| s.barrier().map(|v| v.3))
            .expect("dome remains");
        if kind == "bouncing_aoe" {
            assert_eq!(hp, 890., "2.5x shield damage");
        } else {
            assert!(hp < 1110., "{kind} should strike dome");
        }
    }
}
#[test]
fn dome_blocks_enemy_swept_motion_until_destroyed() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.unit.dynamic.position = Point { x: 110., y: 80. };
    p.data.deck[0].kind = "big_shield".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: card,
            target: Point { x: 110., y: 80. },
        }],
        0.05,
    );
    while !b.active.values().any(|s| s.barrier().is_some()) {
        b.advance(vec![], 0.05);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 180., y: 5. };
    player_mut(&mut b).unit.dynamic.position = Point { x: 70., y: 80. };
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 99., y: 80. },
        })],
        1.0,
    );
    let stopped = player(&b).unit.dynamic.position;
    assert!(
        stopped.x <= 85. + 1e-8,
        "enemy moved through boundary: {stopped:?}"
    );
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 99., y: 110. },
        })],
        0.2,
    );
    let slid = player(&b).unit.dynamic.position;
    assert!(slid.y > stopped.y, "tangential motion was lost: {slid:?}");
    assert!(slid.distance(Point { x: 110., y: 80. }) >= 25. - 1e-8);
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 50., y: 80. },
        })],
        0.2,
    );
    let away = player(&b).unit.dynamic.position;
    assert!(away.x < slid.x, "moving away was blocked: {away:?}");
    let shield = *b
        .active
        .iter()
        .find(|(_, s)| s.barrier().is_some())
        .unwrap()
        .0;
    b.active.get_mut(&shield).unwrap().damage_barrier(100.);
    let before = b.active[&shield].barrier().unwrap().3;
    let log = Log::default();
    let healer = b.insert_initial(Box::new(Fake::new(2, Action::Heal(shield, 999.), &log)));
    let modifier = b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(shield, 0, Modifier::MoveSpeed(2.), false),
        &log,
    )));
    b.advance(vec![], 0.01);
    assert_eq!(b.active[&shield].barrier().unwrap().3, before);
    assert_eq!(
        b.active[&shield]
            .combat_target()
            .unwrap()
            .effective()
            .move_speed_multiplier,
        1.
    );
    action(&mut b, healer, Action::Nothing);
    action(&mut b, modifier, Action::Nothing);
    b.active.get_mut(&shield).unwrap().damage_barrier(2000.);
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 1,
            target: Point { x: 99., y: 80. },
        })],
        1.0,
    );
    assert!(player(&b).unit.dynamic.position.x > away.x);
}
#[test]
fn dome_takes_one_area_or_strip_hit_and_protects_player() {
    for kind in ["disarming", "exploding_sand", "explosive_firework"] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.player_max_health = 1000.;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let defender = b
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        defender.unit.dynamic.position = Point { x: 130., y: 80. };
        defender.data.deck[0].kind = "big_shield".into();
        defender.data.deck[0].level = 18;
        defender.data.deck[0].cost = 5.;
        let card = defender.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 2,
                card_id: card,
                target: Point { x: 130., y: 80. },
            }],
            0.05,
        );
        while !b.active.values().any(|s| s.barrier().is_some()) {
            b.advance(vec![], 0.05);
        }
        let attacker = player_mut(&mut b);
        attacker.data.deck[0].kind = kind.into();
        attacker.data.deck[0].level = 18;
        attacker.data.deck[0].cost = 5.;
        let card = attacker.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 130., y: 80. },
            }],
            0.05,
        );
        for _ in 0..39 {
            b.advance(vec![], 0.05);
            if b.active
                .values()
                .find_map(|s| s.barrier().map(|x| x.3))
                .is_some_and(|hp| hp < 1110.)
            {
                break;
            }
        }
        let hp = b
            .active
            .values()
            .find_map(|s| s.barrier().map(|x| x.3))
            .expect("dome survives first hit");
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            1000.,
            "{kind}"
        );
        let expected = match kind {
            "disarming" => 300.,
            "exploding_sand" => b.config.card_definitions[kind].levels[&18]["damage"],
            _ => b.config.card_definitions[kind].levels[&18]["first"],
        };
        assert_eq!(hp, 1110. - expected, "{kind}");
    }
}
#[test]
fn barrier_geometry_allows_friend_and_stops_tunnelling() {
    let barriers = [(Point { x: 100., y: 80. }, Team::A, 20.)];
    let start = Point { x: 50., y: 80. };
    let end = Point { x: 150., y: 80. };
    assert_eq!(
        constrain_barrier_movement(start, end, 5., Team::A, Height::Ground, &barriers),
        end
    );
    assert_eq!(
        constrain_barrier_movement(start, end, 5., Team::B, Height::Ground, &barriers),
        Point { x: 75., y: 80. }
    );
    assert_eq!(
        constrain_barrier_movement(start, end, 5., Team::B, Height::Air, &barriers),
        end
    );
}
#[test]
fn dome_same_grade_exact_depletion_is_insertion_order_independent() {
    for reverse in [false, true] {
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        let mut battle = Battle::new(cfg);
        let log = Log::default();
        for id in [StateId(1), StateId(2)] {
            battle
                .active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let owner = player_mut(&mut battle);
        owner.data.deck[0].kind = "big_shield".into();
        owner.data.deck[0].level = 18;
        owner.data.deck[0].cost = 5.;
        let card = owner.data.deck[0].id;
        let target = owner.unit.dynamic.position;
        battle.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target,
            }],
            0.05,
        );
        for _ in 0..30 {
            if battle
                .active
                .values()
                .any(|state| state.barrier().is_some())
            {
                break;
            }
            battle.advance(vec![], 0.05);
        }
        assert_eq!(
            battle
                .active
                .values()
                .find_map(|state| state.barrier().map(|v| v.3)),
            Some(1110.)
        );
        let amounts = if reverse { [710., 400.] } else { [400., 710.] };
        for amount in amounts {
            battle.insert_initial(Box::new(Fake::new(
                2,
                Action::HitFrom(StateId(1), amount, StateId(2)),
                &log,
            )));
        }
        battle.advance(vec![], 0.05);
        assert_eq!(player(&battle).unit.dynamic.health, 100.);
        assert!(battle
            .active
            .values()
            .all(|state| state.barrier().is_none()));
        let mut damage: Vec<_> = battle
            .snapshot()
            .visual_effects
            .iter()
            .filter(|event| {
                event.kind == "damage" && (event.amount == 400. || event.amount == 710.)
            })
            .map(|event| event.amount as u32)
            .collect();
        damage.sort_unstable();
        assert_eq!(damage, vec![400, 710]);
    }
}
#[test]
fn dome_intercepts_real_projectile_from_outside() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "big_shield".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    let target = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target,
        }],
        0.05,
    );
    for _ in 0..30 {
        if b.active.values().any(|s| s.barrier().is_some()) {
            break;
        }
        b.advance(vec![], 0.05);
    }
    let from = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    b.enqueue(Box::new(
        crate::projectile::Projectile::tracking_with_damage(
            &b.config,
            from,
            target,
            StateId(1),
            Team::B,
            Some(StateId(2)),
            5.,
            Grade(2),
            100.,
            0.,
        ),
    ));
    for _ in 0..20 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(player(&b).unit.dynamic.health, 100.);
    assert_eq!(
        b.active.values().find_map(|s| s.barrier().map(|v| v.3)),
        Some(1010.)
    );
}
#[test]
fn chain_blast_applies_multiplier_to_dome() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_max_health = 1000.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let enemy = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    enemy.data.deck[0].kind = "big_shield".into();
    enemy.data.deck[0].level = 18;
    enemy.data.deck[0].cost = 5.;
    let card = enemy.data.deck[0].id;
    let target = enemy.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: card,
            target,
        }],
        0.05,
    );
    for _ in 0..30 {
        if b.active.values().any(|s| s.barrier().is_some()) {
            break;
        }
        b.advance(vec![], 0.05);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "bouncing_aoe".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let attack = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: attack,
            target,
        }],
        0.05,
    );
    for _ in 0..28 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 1000.);
    assert_eq!(
        b.active.values().find_map(|s| s.barrier().map(|v| v.3)),
        Some(890.)
    );
}
#[test]
fn book_replaces_hand_gifts_preview_and_rejects_displaced_card() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "randomized_book".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let book = p.data.deck[0].id;
    let enemy_preview = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .deck[4]
        .id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: book,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    let old = player(&b).data.deck[..4]
        .iter()
        .map(|c| c.id)
        .collect::<Vec<_>>();
    for _ in 0..70 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(
        player(&b).data.deck[..4]
            .iter()
            .map(|c| c.id)
            .collect::<Vec<_>>(),
        old
    );
    for _ in 0..10 {
        b.advance(vec![], 0.05);
    }
    let p = player(&b);
    assert!(p.data.deck[..4]
        .iter()
        .all(|c| c.flags.get("one_shot") == Some(&true) && c.cost == 2.));
    assert_eq!(
        p.data.deck[4..8].iter().map(|c| c.id).collect::<Vec<_>>(),
        old
    );
    let e = b.active[&StateId(2)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert_eq!(e.data.deck[4].flags.get("one_shot"), Some(&true));
    assert_eq!(e.data.deck[5].id, enemy_preview);
    let gift = &e.data.deck[4].kind;
    let gift_name = &b.config.card_definitions[gift].display_name;
    assert!(p.data.card_notices.back().unwrap().1.contains(gift_name));
    assert!(e.data.card_notices.back().unwrap().1.contains(gift_name));
    let before = p.data.mana;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: old[0],
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    assert!((player(&b).data.mana - before).abs() < 1e-9);
}
#[test]
fn spell_copier_copies_book_but_not_mind_read() {
    for kind in ["randomized_book", "card_stealer"] {
        let mut cfg = test_config();
        cfg.test_companions = vec!["spell_copier".into()];
        cfg.test_card_levels.insert("spell_copier".into(), 18);
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        cfg.player_attack_range = 1.;
        let mut b = Battle::new(cfg);
        let p = player_mut(&mut b);
        p.data.companion_elapsed = p.data.companion_duration;
        let companion = p.data.companions[0].id;
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Companion {
                player: 1,
                card_id: companion,
                target: Point { x: 40., y: 80. },
            }],
            0.05,
        );
        b.advance(vec![], 0.05);
        let spell_copier = *b
            .active
            .iter()
            .find(|(_, s)| s.unit_visual_name() == Some("spell_copier"))
            .unwrap()
            .0;
        assert_eq!(
            crate::cards::spell_copier_can_copy(kind),
            kind == "randomized_book"
        );
        let displayed = b.snapshot().for_player(1).private.unwrap();
        assert_eq!(
            displayed
                .hand
                .iter()
                .find(|c| c.id == card)
                .unwrap()
                .spell_copier_copyable,
            kind == "randomized_book"
        );
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 100., y: 80. },
            }],
            0.05,
        );
        let mut copied = 0;
        for _ in 0..160 {
            b.advance(vec![], 0.05);
            copied += b.events.iter().filter(|e| e.tick + 1 == b.tick && matches!(&e.event, crate::cards::CardEvent::EffectExecuted(c) if c.effect_id == kind && c.source == spell_copier)).count();
        }
        assert_eq!(
            copied,
            usize::from(kind == "randomized_book"),
            "{kind} copied effects"
        );
        let owner = player(&b);
        let enemy = b.active[&StateId(2)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        let expected = if kind == "randomized_book" { 2 } else { 1 };
        assert_eq!(owner.data.card_notices.len(), expected, "{kind} owner");
        assert_eq!(enemy.data.card_notices.len(), expected, "{kind} recipient");
        assert_eq!(
            enemy
                .data
                .card_notices
                .iter()
                .any(|(_, text, _)| text.contains("大敏")),
            kind == "randomized_book",
            "{kind} source identity"
        );
    }
}
#[test]
fn book_flashback_creates_two_independent_replacements() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "randomized_book".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    p.data.deck[1].kind = "spell_copy".into();
    p.data.deck[1].level = 18;
    let book = p.data.deck[0].id;
    let flash = p.data.deck[1].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: book,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: flash,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    for _ in 0..80 {
        if player(&b).data.deck[0].flags.get("one_shot") == Some(&true) {
            break;
        }
        b.advance(vec![], 0.05);
    }
    let first = player(&b).data.deck[..4]
        .iter()
        .map(|c| c.id)
        .collect::<Vec<_>>();
    assert!(player(&b).data.deck[..4]
        .iter()
        .all(|c| c.flags.get("one_shot") == Some(&true)));
    for _ in 0..5 {
        if player(&b).data.deck[0].id != first[0] {
            break;
        }
        b.advance(vec![], 0.05);
    }
    assert_ne!(player(&b).data.deck[0].id, first[0]);
    assert_eq!(
        player(&b).data.deck[4..8]
            .iter()
            .map(|c| c.id)
            .collect::<Vec<_>>(),
        first
    );
    assert_eq!(player(&b).data.card_notices.len(), 2);
    assert_eq!(
        b.active[&StateId(2)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .card_notices
            .len(),
        2
    );
}
#[test]
fn book_generated_card_is_removed_after_successful_use() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.card_definitions
        .retain(|kind, _| kind == "randomized_book" || kind == "exploding_sand");
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "randomized_book".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    for _ in 0..80 {
        b.advance(vec![], 0.05);
    }
    let generated = player(&b).data.deck[0].clone();
    assert_eq!(generated.kind, "exploding_sand");
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: generated.id,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    assert!(!player(&b).data.deck.iter().any(|c| c.id == generated.id));
}
#[test]
fn cheap_spell_caster_echo_applies_to_book_generated_spell_by_original_cost() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.card_definitions
        .retain(|kind, _| kind == "randomized_book" || kind == "exploding_sand");
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 130., y: 80. };
    let p = player_mut(&mut b);
    p.data.echo = Some("cheap_spell_caster".into());
    p.data.deck[0].kind = "randomized_book".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let book = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: book,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    for _ in 0..80 {
        b.advance(vec![], 0.05);
    }
    let generated = player(&b).data.deck[0].clone();
    assert_eq!(generated.kind, "exploding_sand");
    assert_eq!(generated.flags.get("from_book"), Some(&true));
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: generated.id,
            target: Point { x: 120., y: 80. },
        }],
        0.05,
    );
    for _ in 0..40 {
        b.advance(vec![], 0.05);
    }
    assert!((b.active[&StateId(2)].unit().unwrap().dynamic.health - (1000. - 213.)).abs() < 1e-8);
    assert!(!player(&b).data.deck.iter().any(|c| c.id == generated.id));
}
#[test]
fn expensive_spell_caster_bonus_counts_book_generated_spells_and_keeps_instance_state() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.card_definitions
        .retain(|kind, _| kind == "randomized_book" || kind == "exploding_sand");
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.echo = Some("expensive_spell_caster".into());
    p.data.deck[0].kind = "randomized_book".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let book = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: book,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    assert_eq!(player(&b).data.echo_cast_count, 1);
    for _ in 0..80 {
        b.advance(vec![], 0.05);
    }
    let first = player(&b).data.deck[0].clone();
    assert_eq!(first.flags.get("from_book"), Some(&true));
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: first.id,
            target: Point { x: 120., y: 80. },
        }],
        0.05,
    );
    assert_eq!(player(&b).data.echo_cast_count, 2);
    assert!(!player(&b).data.deck.iter().any(|c| c.id == first.id));
    let second = player(&b).data.deck[0].clone();
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: second.id,
            target: Point { x: 120., y: 80. },
        }],
        0.05,
    );
    assert_eq!(player(&b).data.echo_cast_count, 0);
    assert!(player(&b)
        .data
        .deck
        .iter()
        .take(4)
        .any(|c| c.flags.get("expensive_spell_caster") == Some(&true)));
}
#[test]
fn spell_copier_enhanced_hand_instance_survives_delayed_book_replacement() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    cfg.card_definitions
        .retain(|kind, _| kind == "randomized_book" || kind == "exploding_sand");
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.echo = Some("expensive_spell_caster".into());
    p.data.echo_cast_count = 2;
    for card in &mut p.data.deck {
        card.kind = "test_instant".into();
        card.cost = 0.;
    }
    p.data.deck[0].kind = "randomized_book".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    p.data.deck[1].cost = 8.;
    let book = p.data.deck[0].id;
    let enhanced_id = p.data.deck[1].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: book,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    let enhanced = player(&b)
        .data
        .deck
        .iter()
        .find(|c| c.id == enhanced_id)
        .unwrap()
        .clone();
    assert_eq!(enhanced.flags.get("expensive_spell_caster"), Some(&true));
    assert_eq!(
        player(&b)
            .data
            .resolve_card(&enhanced, &b.config)
            .unwrap()
            .cost,
        4.
    );
    for _ in 0..80 {
        b.advance(vec![], 0.05);
    }
    let p = player(&b);
    let position = p
        .data
        .deck
        .iter()
        .position(|c| c.id == enhanced_id)
        .unwrap();
    assert!(position >= 4);
    assert_eq!(p.data.deck[position], enhanced);
    assert_eq!(
        p.data
            .resolve_card(&p.data.deck[position], &b.config)
            .unwrap()
            .cost,
        4.
    );
}
#[test]
fn mind_read_copies_current_hand_cost_and_preserves_opponent_deck() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let enemy = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    for c in enemy.data.deck.iter_mut().take(4) {
        c.kind = "explosive_firework".into();
        c.level = 18;
        c.cost = 7.;
        c.parameters.insert("hand_discount".into(), 1.);
    }
    enemy.data.deck[4].kind = "exploding_sand".into();
    let original = enemy.data.deck.clone();
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "card_stealer".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    for _ in 0..15 {
        b.advance(vec![], 0.05);
    }
    let got = &player(&b).data.deck[4];
    assert_eq!(got.kind, "explosive_firework");
    assert_eq!(got.cost, 0.);
    assert_eq!(got.flags.get("one_shot"), Some(&true));
    assert_eq!(got.flags.get("from_mind_read"), Some(&true));
    let owner_view = serde_json::to_value(b.snapshot().for_player(1)).unwrap();
    let victim_view = serde_json::to_value(b.snapshot().for_player(2)).unwrap();
    assert_eq!(
        owner_view["private"]["steal_notices"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(victim_view["private"]["steal_notices"][0][1], "烟花");
    assert!(owner_view["private"]["card_notices"][0][1]
        .as_str()
        .unwrap()
        .contains("烟花"));
    assert!(victim_view["private"]["card_notices"][0][1]
        .as_str()
        .unwrap()
        .contains("烟花"));
    assert_eq!(
        b.active[&StateId(2)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .deck,
        original
    );
}
#[test]
fn cheap_spell_caster_echo_applies_to_stolen_spell_from_its_original_definition() {
    for echo in ["cheap_spell_caster", "expensive_spell_caster"] {
        let mut cfg = test_config();
        cfg.player_max_health = 1000.;
        cfg.mana_initial = 10.;
        cfg.mana_regen_interval = 1e12;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let enemy = b
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        enemy.unit.dynamic.position = Point { x: 130., y: 80. };
        for c in enemy.data.deck.iter_mut().take(4) {
            c.kind = "exploding_sand".into();
            c.level = 18;
            c.cost = 8.;
        }
        let p = player_mut(&mut b);
        p.data.echo = Some(echo.into());
        p.data.deck[0].kind = "card_stealer".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 4.;
        p.data.deck[1].kind = "test_instant".into();
        p.data.deck[1].cost = 0.;
        let id = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 50., y: 80. },
            }],
            0.05,
        );
        for _ in 0..15 {
            b.advance(vec![], 0.05);
        }
        let generated = player(&b).data.deck[4].clone();
        assert_eq!(generated.kind, "exploding_sand");
        assert_eq!(generated.cost, 2.);
        assert_eq!(generated.flags.get("from_mind_read"), Some(&true));
        let cycle = player(&b).data.deck[1].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: cycle,
                target: Point { x: 20., y: 80. },
            }],
            0.05,
        );
        assert!(player(&b)
            .data
            .deck
            .iter()
            .take(4)
            .any(|c| c.id == generated.id));
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: generated.id,
                target: Point { x: 120., y: 80. },
            }],
            0.05,
        );
        for _ in 0..40 {
            b.advance(vec![], 0.05);
        }
        let expected = 1000.
            - if echo == "cheap_spell_caster" {
                213.
            } else {
                152.
            };
        assert!((b.active[&StateId(2)].unit().unwrap().dynamic.health - expected).abs() < 1e-8);
        if echo == "expensive_spell_caster" {
            assert_eq!(player(&b).data.echo_cast_count, 0);
            assert!(player(&b)
                .data
                .deck
                .iter()
                .take(4)
                .any(|c| c.echo_bonus().unwrap() > 0));
        }
    }
}
#[test]
fn mind_read_invisible_enemy_produces_empty_mind_and_restores_mana_once() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(998), 0, Modifier::Invisible, false);
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "card_stealer".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    for _ in 0..15 {
        b.advance(vec![], 0.05);
    }
    let p = player_mut(&mut b);
    assert_eq!(p.data.deck[4].kind, "empty_mind");
    p.data.deck.swap(0, 4);
    p.data.mana = 5.;
    p.data.deck[0].parameters.insert("hand_discount".into(), 1.);
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    assert!((player(&b).data.mana - 7.).abs() < 1e-8);
    assert!(!player(&b).data.deck.iter().any(|c| c.id == id));
}
#[test]
fn mind_read_cannot_target_player_inside_friendly_dome() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = b
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "big_shield".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let dome = p.data.deck[0].id;
    let target = p.unit.dynamic.position;
    b.advance_inputs(
        vec![Input::Cast {
            player: 2,
            card_id: dome,
            target,
        }],
        0.05,
    );
    for _ in 0..30 {
        if b.active.values().any(|s| s.barrier().is_some()) {
            break;
        }
        b.advance(vec![], 0.05);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "card_stealer".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    for _ in 0..15 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(player(&b).data.deck[4].kind, "empty_mind");
}
#[test]
fn empty_mind_and_flashback_each_restore_mana_once() {
    let mut cfg = test_config();
    cfg.mana_initial = 5.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "empty_mind".into();
    p.data.deck[0].cost = 0.;
    p.data.deck[0].level = 18;
    p.data.deck[0].flags.insert("one_shot".into(), true);
    p.data.deck[1].kind = "spell_copy".into();
    p.data.deck[1].level = 18;
    let empty = p.data.deck[0].id;
    let flash = p.data.deck[1].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: empty,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    b.advance(vec![], 0.05);
    assert!((player(&b).data.mana - 7.).abs() < 1e-8);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: flash,
            target: Point { x: 50., y: 80. },
        }],
        0.05,
    );
    assert!((player(&b).data.mana - 6.).abs() < 1e-8);
    b.advance(vec![], 0.05);
    assert!((player(&b).data.mana - 8.).abs() < 1e-8);
    assert!(!player(&b).data.deck.iter().any(|c| c.id == empty));
}
#[test]
fn chain_spells_bounce_between_targets_without_relocking_current() {
    for (kind, damage, hits) in [("bouncing_dart", 248., 4), ("bouncing_aoe", 88., 8)] {
        for hz in [20, 30, 60] {
            let dt = 1. / hz as f64;
            let mut cfg = test_config();
            cfg.mana_initial = 10.;
            cfg.player_max_health = 5000.;
            let mut b = Battle::new(cfg);
            let log = Log::default();
            for id in [StateId(1), StateId(2)] {
                b.active
                    .get_mut(&id)
                    .unwrap()
                    .unit_mut()
                    .unwrap()
                    .modifiers
                    .register(StateId(999), 0, Modifier::BlockAttack, false);
            }
            b.active
                .get_mut(&StateId(2))
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position = Point { x: 0., y: 160. };
            let mut spawn = |x: f64| {
                let mut f = Fake::new(0, Action::Nothing, &log).unit(5000., false);
                let u = f.unit.as_mut().unwrap();
                u.base.max_health = 5000.;
                u.team = Team::B;
                u.dynamic.position = Point { x, y: 80. };
                b.insert_initial(Box::new(f))
            };
            let a = spawn(80.);
            let c = spawn(160.);
            let p = player_mut(&mut b);
            p.data.deck[0].kind = kind.into();
            p.data.deck[0].level = 18;
            p.data.deck[0].cost = if kind == "bouncing_dart" { 4. } else { 5. };
            let card = p.data.deck[0].id;
            b.advance_inputs(
                vec![Input::Cast {
                    player: 1,
                    card_id: card,
                    target: Point { x: 100., y: 80. },
                }],
                dt,
            );
            for _ in 0..(hz * 10) {
                b.advance(vec![], dt);
            }
            assert_eq!(
                b.active[&a].unit().unwrap().dynamic.health,
                5000. - damage * (hits / 2) as f64,
                "{kind} at {hz} Hz"
            );
            assert_eq!(
                b.active[&c].unit().unwrap().dynamic.health,
                5000. - damage * (hits / 2) as f64,
                "{kind} at {hz} Hz"
            );
        }
    }
}
#[test]
fn chain_bounce_uses_center_distance_at_threshold() {
    for (kind, damage, hits, distance, succeeds) in [
        ("bouncing_dart", 248., 4, 90., true),
        ("bouncing_dart", 248., 4, 91., false),
        ("bouncing_aoe", 88., 8, 80., true),
        ("bouncing_aoe", 88., 8, 81., false),
    ] {
        let dt = 0.05;
        let hz = 20;
        let mut cfg = test_config();
        cfg.mana_initial = 10.;
        cfg.player_max_health = 5000.;
        let mut b = Battle::new(cfg);
        let log = Log::default();
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 0., y: 160. };
        let mut spawn = |x: f64| {
            let mut f = Fake::new(0, Action::Nothing, &log).unit(5000., false);
            let u = f.unit.as_mut().unwrap();
            u.base.max_health = 5000.;
            u.team = Team::B;
            u.dynamic.position = Point { x, y: 80. };
            b.insert_initial(Box::new(f))
        };
        let a = spawn(80.);
        let c = spawn(80. + distance);
        let p = player_mut(&mut b);
        p.data.deck[0].kind = kind.into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = if kind == "bouncing_dart" { 4. } else { 5. };
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 100., y: 80. },
            }],
            dt,
        );
        for _ in 0..(hz * 10) {
            b.advance(vec![], dt);
        }
        assert_eq!(
            b.active[&a].unit().unwrap().dynamic.health,
            5000. - damage * if succeeds { (hits / 2) as f64 } else { 1. },
            "{kind} distance {distance}"
        );
        assert_eq!(
            b.active[&c].unit().unwrap().dynamic.health,
            5000. - damage * if succeeds { (hits / 2) as f64 } else { 0. },
            "{kind} distance {distance}"
        );
    }
}
#[test]
fn chain_blast_applies_shield_multiplier_through_common_damage() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    cfg.player_max_health = 1000.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.dynamic.position = Point { x: 80., y: 80. };
    enemy.modifiers.grant_shield(StateId(777), 1000.);
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "bouncing_aoe".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 100., y: 80. },
        }],
        0.05,
    );
    for _ in 0..60 {
        b.advance(vec![], 0.05);
    }
    let enemy = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(enemy.dynamic.health, 1000.);
    assert_eq!(enemy.modifiers.shield_total(), 780.);
}
#[test]
fn firework_emits_eight_separate_damage_events() {
    let mut cfg = test_config();
    cfg.player_max_health = 10000.;
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    let target = b.active[&StateId(2)].unit().unwrap().dynamic.position;
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "explosive_firework".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 7.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target,
        }],
        0.05,
    );
    for _ in 0..80 {
        b.advance(vec![], 0.05);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 8801.);
    let damages: Vec<_> = b
        .snapshot()
        .visual_effects
        .iter()
        .filter(|v| v.kind == "damage")
        .map(|v| v.amount)
        .collect();
    assert_eq!(
        damages,
        vec![109., 109., 109., 109., 109., 109., 109., 436.]
    );
    let snapshot = b.snapshot();
    let ticks: Vec<_> = snapshot
        .visual_effects
        .iter()
        .filter(|v| v.kind == "damage")
        .map(|v| v.tick)
        .collect();
    for (i, time) in [0., 0.1, 0.3, 0.5, 0.567, 0.9, 1.1, 1.3].iter().enumerate() {
        assert!((((ticks[i] - ticks[0]) as f64) * 0.05 - time).abs() <= 0.05 + 1e-9);
    }
}
#[test]
fn sand_interrupts_only_configured_casts_and_never_immune_casts() {
    for (interruptible, immune, interrupted) in [
        (true, false, true),
        (false, false, false),
        (true, true, false),
    ] {
        let mut cfg = test_config();
        cfg.player_max_health = 1000.;
        cfg.mana_initial = 10.;
        let fallback = player::definition("test_stop", &cfg).unwrap();
        let def = cfg
            .card_definitions
            .entry("test_stop".into())
            .or_insert(fallback);
        def.windup = 3.;
        def.knockback_interruptible = interruptible;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(999), 0, Modifier::BlockAttack, false);
        }
        let enemy = b
            .active
            .get_mut(&StateId(2))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        enemy.unit.dynamic.position = Point { x: 130., y: 80. };
        if immune {
            enemy
                .unit
                .modifiers
                .register(StateId(998), 0, Modifier::ControlImmune, false);
        }
        enemy.data.deck[0].kind = "test_stop".into();
        enemy.data.deck[0].level = 1;
        let enemy_card = enemy.data.deck[0].id;
        let own = player_mut(&mut b);
        own.data.deck[0].kind = "exploding_sand".into();
        own.data.deck[0].level = 18;
        own.data.deck[0].cost = 2.;
        let sand = own.data.deck[0].id;
        b.advance_inputs(
            vec![
                Input::Cast {
                    player: 1,
                    card_id: sand,
                    target: Point { x: 120., y: 80. },
                },
                Input::Cast {
                    player: 2,
                    card_id: enemy_card,
                    target: Point { x: 120., y: 80. },
                },
            ],
            0.05,
        );
        assert!(b.active[&StateId(2)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .casting
            .is_some());
        for _ in 0..30 {
            b.advance(vec![], 0.05);
        }
        let enemy = b.active[&StateId(2)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap();
        assert_eq!(enemy.unit.dynamic.health, 848.);
        assert_eq!(
            enemy.data.casting.is_none(),
            interrupted,
            "interruptible={interruptible}, immune={immune}"
        );
    }
}
#[test]
fn same_grade_earlier_damage_uses_prior_modifiers() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    b.insert_initial(Box::new(Fake::new(2, Action::Hit(target, 20.), &log)));
    b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(target, 0, Modifier::DamageTaken(0.5), false),
        &log,
    )));
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.dynamic.health, 80.);
    assert_eq!(player(&b).unit.effective().damage_taken_multiplier, 0.5);
}
#[test]
fn same_grade_cannot_damage_heal_or_register_on_unit() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    b.insert_initial(Box::new(
        Fake::new(0, Action::Hit(target, 50.), &log).unit(100., false),
    ));
    b.insert_initial(Box::new(
        Fake::new(0, Action::Heal(target, 50.), &log).unit(100., false),
    ));
    b.insert_initial(Box::new(
        Fake::new(
            0,
            Action::Register(target, 0, Modifier::BlockMove, true),
            &log,
        )
        .unit(100., false),
    ));
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.dynamic.health, 100.);
    assert!(!player(&b).unit.effective().block_move);
}
#[test]
fn movement_speed_modifier_affects_movement_on_following_tick() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    b.insert_initial(Box::new(Fake::new(
        2,
        Action::Register(target, 0, Modifier::MoveSpeed(0.5), false),
        &log,
    )));
    b.advance(vec![], 0.);
    b.advance(
        vec![Command {
            player: 1,
            target: Point { x: 100., y: 80. },
        }],
        1.,
    );
    assert_eq!(player(&b).unit.dynamic.position.x, 67.5);
    assert_eq!(player(&b).unit.base.move_speed, 35.);
}
#[test]
fn normal_heal_does_not_revive_dead_player() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    b.active
        .get_mut(&target)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    b.advance(vec![], 0.);
    b.insert_initial(Box::new(Fake::new(2, Action::Heal(target, 50.), &log)));
    b.advance(vec![], 0.);
    assert_eq!(player(&b).unit.dynamic.health, 0.);
    assert!(player(&b).dead);
}
fn player_mut(b: &mut Battle) -> &mut PlayerState {
    b.active
        .values_mut()
        .find_map(|s| s.as_any_mut().downcast_mut::<PlayerState>())
        .unwrap()
}
fn card_kind(b: &mut Battle, kind: &str) -> u64 {
    let p = player_mut(b);
    let index = p.data.deck.iter().position(|c| c.kind == kind).unwrap();
    p.data.deck.swap(0, index);
    p.data.deck[0].id
}
fn move_input(x: f64, y: f64) -> Input {
    Input::Move(Command {
        player: 1,
        target: Point { x, y },
    })
}
#[test]
fn movement_window_retargets_without_reset_and_never_charges_twice() {
    let mut b = Battle::new(test_config());
    b.advance_inputs(vec![move_input(100., 80.)], 0.4);
    assert_eq!(player(&b).data.move_cards, 30);
    b.advance_inputs(vec![move_input(95., 90.)], 0.4);
    assert_eq!(player(&b).data.move_cards, 30);
    b.advance_inputs(vec![move_input(100., 100.)], 0.1);
    assert_eq!(player(&b).data.move_cards, 29);
    b.advance_inputs(vec![], 0.2);
    assert_eq!(player(&b).data.move_cards, 29);
    b.advance_inputs(vec![move_input(100., 120.)], 0.9);
    assert_eq!(player(&b).data.move_cards, 28);
}
#[test]
fn movement_inside_actual_body_does_not_start_or_cancel_a_move() {
    let mut b = Battle::new(test_config());
    player_mut(&mut b).unit.hit_radius = 8.;
    let start = player(&b).unit.dynamic.position;
    let cards = player(&b).data.move_cards;
    b.advance_inputs(vec![move_input(start.x + 8., start.y)], 0.1);
    assert!(player(&b).data.movement.is_none());
    assert_eq!(player(&b).data.move_cards, cards);
    b.advance_inputs(vec![move_input(start.x + 40., start.y)], 0.1);
    let target = player(&b).target;
    let pos = player(&b).unit.dynamic.position;
    b.advance_inputs(vec![move_input(pos.x + 2., pos.y)], 0.1);
    assert_eq!(player(&b).target, target);
    assert!(player(&b).data.movement.is_some());
    assert_eq!(player(&b).data.move_cards, cards);
}
#[test]
fn arrival_termination_and_no_cards_are_respected() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let target = *b.active.keys().next().unwrap();
    b.advance_inputs(vec![move_input(56., 80.)], 0.2);
    assert_eq!(player(&b).data.move_cards, 29);
    b.advance_inputs(vec![move_input(100., 80.)], 0.1);
    b.insert_initial(Box::new(Fake::new(3, Action::Terminate(target), &log)));
    b.advance_inputs(vec![], 0.1);
    assert_eq!(player(&b).data.move_cards, 28);
    assert!(player(&b).data.movement.is_none());
    player_mut(&mut b).data.move_cards = 0;
    let pos = player(&b).unit.dynamic.position;
    b.advance_inputs(vec![move_input(0., 0.)], 0.1);
    assert_eq!(player(&b).unit.dynamic.position, pos);
}
#[test]
fn casting_serial_order_no_refund_and_move_rules() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let card = card_kind(&mut b, "test_stop");
    let target = *b.active.keys().next().unwrap();
    let second = player(&b).data.deck[1].id;
    b.advance_inputs(
        vec![
            move_input(100., 80.),
            Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 50., y: 80. },
            },
            Input::Cast {
                player: 1,
                card_id: second,
                target: Point { x: 50., y: 80. },
            },
        ],
        0.0,
    );
    assert_eq!(player(&b).data.mana, 3.);
    assert_eq!(player(&b).data.move_cards, 29);
    assert!(player(&b).data.casting.is_some());
    assert_ne!(player(&b).data.deck[0].id, card);
    b.insert_initial(Box::new(Fake::new(3, Action::Interrupt(target), &log)));
    b.advance_inputs(vec![], 0.0);
    assert!(player(&b).data.casting.is_none());
    assert_eq!(player(&b).data.mana, 3.);
    assert_ne!(player(&b).data.deck[0].id, card);
    let keep = card_kind(&mut b, "test_keep");
    b.advance_inputs(
        vec![
            move_input(100., 80.),
            Input::Cast {
                player: 1,
                card_id: keep,
                target: Point { x: 50., y: 80. },
            },
        ],
        0.1,
    );
    assert!(player(&b).unit.dynamic.position.x > 50.);
}
#[test]
fn insufficient_mana_and_cast_lock_reject_without_changes() {
    let mut b = Battle::new(test_config());
    let id = card_kind(&mut b, "test_keep");
    player_mut(&mut b).data.mana = 1.;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 50., y: 80. },
        }],
        0.,
    );
    assert_eq!(player(&b).data.deck[0].id, id);
    assert!(player(&b).data.casting.is_none());
    let log = Log::default();
    let target = *b.active.keys().next().unwrap();
    b.insert_initial(Box::new(Fake::new(
        3,
        Action::Register(target, 0, Modifier::BlockCast, false),
        &log,
    )));
    b.advance_inputs(vec![], 0.);
    player_mut(&mut b).data.mana = 5.;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 50., y: 80. },
        }],
        0.,
    );
    assert!(player(&b).data.casting.is_none());
    assert_eq!(player(&b).data.mana, 5.);
}
#[test]
fn independent_execution_has_no_resource_side_effects() {
    let b = Battle::new(test_config());
    let p = player(&b);
    let card = p.data.deck[0].clone();
    let before = p.data.mana;
    let first = p.data.deck[0].id;
    let _ = crate::cards::execute(
        crate::cards::CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: card.kind.clone(),
            played_kind: String::new(),
            instance_id: None,
            target_unit: None,
            effect_id: "virtual".into(),
            values: Default::default(),
            level: card.level,
            source: StateId(1),
            owner: 1,
            team: Team::A,
            target: Point { x: 0., y: 0. },
            origin: None,
            facing: 0.,
            invocation: crate::cards::Invocation::Effect,
            cost: card.cost,
        }
        .separate_runtime(),
    );
    assert_eq!(player(&b).data.mana, before);
    assert_eq!(player(&b).data.deck[0].id, first);
}
#[test]
fn paid_move_continues_with_zero_cards_and_repeating_same_target_is_free() {
    let mut b = Battle::new(test_config());
    player_mut(&mut b).data.move_cards = 1;
    b.advance_inputs(vec![move_input(100., 80.)], 0.9);
    assert_eq!(player(&b).data.move_cards, 0);
    let pos = player(&b).unit.dynamic.position.x;
    b.advance_inputs(vec![move_input(100., 80.), move_input(0., 0.)], 0.1);
    assert!(player(&b).unit.dynamic.position.x > pos);
    assert_eq!(player(&b).target, Point { x: 100., y: 80. });
    assert_eq!(player(&b).data.move_cards, 0);
}
#[test]
fn no_windup_card_does_not_block_next_legal_same_tick_cast() {
    let mut b = Battle::new(test_config());
    let first = card_kind(&mut b, "test_instant");
    let second = player(&b).data.deck[1].id;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: first,
                target: Point { x: 10., y: 10. },
            },
            Input::Cast {
                player: 1,
                card_id: second,
                target: Point { x: 10., y: 10. },
            },
        ],
        0.0,
    );
    assert_eq!(player(&b).data.mana, 1.0);
    assert!(b.pending.len() >= 1);
}
#[test]
fn move_window_and_windup_tick_discretization_is_consistent() {
    for hz in [20, 30, 60] {
        let mut b = Battle::new(test_config());
        let card = card_kind(&mut b, "test_keep");
        b.advance_inputs(
            vec![
                move_input(100., 80.),
                Input::Cast {
                    player: 1,
                    card_id: card,
                    target: Point { x: 50., y: 80. },
                },
            ],
            1.0 / hz as f64,
        );
        for _ in 1..hz {
            b.advance_inputs(vec![], 1.0 / hz as f64);
        }
        assert_eq!(player(&b).data.move_cards, 29, "{hz} Hz");
        assert!(player(&b).data.casting.is_none(), "{hz} Hz");
    }
}
#[test]
fn late_healing_uses_configured_multiplier() {
    let log = Log::default();
    let mut b = empty();
    let target = b.insert_initial(Box::new(
        Fake::new(0, Action::Nothing, &log).unit(100., false),
    ));
    b.insert_initial(Box::new(Fake::new(2, Action::Heal(target, 20.), &log)));
    b.elapsed = 179.;
    b.advance(vec![], 0.5);
    assert_eq!(fake(&b, target).unit.as_ref().unwrap().dynamic.health, 120.);
    b.elapsed = 180.;
    b.advance(vec![], 0.5);
    assert_eq!(fake(&b, target).unit.as_ref().unwrap().dynamic.health, 130.);
    b.config.late_healing_multiplier = 0.25;
    b.advance(vec![], 0.5);
    assert_eq!(fake(&b, target).unit.as_ref().unwrap().dynamic.health, 135.);
    b.config.late_healing_enabled = false;
    b.advance(vec![], 0.5);
    assert_eq!(fake(&b, target).unit.as_ref().unwrap().dynamic.health, 155.);
}
#[test]
fn disarm_resolves_on_fixed_tick_windup_boundary() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        if hz == 20 {
            let legacy = cfg.card_definitions.get_mut("disarming").unwrap();
            legacy.run_during_windup = None;
            legacy.queue_during_windup = None;
            assert!(legacy.runs_during_windup() && legacy.queues_during_windup());
        }
        cfg.player_max_health = 5755.;
        let mut b = Battle::new(cfg);
        let p = player_mut(&mut b);
        p.data.deck[0].kind = "disarming".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 3.;
        let card = p.data.deck[0].id;
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 110., y: 80. };
        let dt = 1. / hz as f64;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 190., y: 80. },
            }],
            dt,
        );
        assert_eq!(b.snapshot().cast_visuals.len(), 1);
        for _ in 1..hz - 1 {
            b.advance(vec![], dt);
        }
        assert_eq!(b.snapshot().cast_visuals.len(), 1);
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            5755.,
            "{hz}"
        );
        b.advance(vec![], dt);
        assert!(b.snapshot().cast_visuals.is_empty());
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            5455.,
            "{hz}"
        );
    }
}
#[test]
fn interrupted_disarm_removes_cast_visual_without_damage() {
    let log = Log::default();
    let mut b = Battle::new(test_config());
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 150., y: 80. },
        }],
        0.01,
    );
    assert_eq!(b.snapshot().cast_visuals.len(), 1);
    b.insert_initial(Box::new(Fake::new(2, Action::Interrupt(StateId(1)), &log)));
    b.advance(vec![], 0.01);
    assert!(b.snapshot().cast_visuals.is_empty());
    assert!(b.snapshot().visual_effects.is_empty());
}
#[test]
fn disarm_on_player_blocks_cast_and_attack_but_not_move_until_expiry() {
    let mut cfg = test_config();
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let id = p.data.deck[0].id;
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 110., y: 80. };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 150., y: 80. },
        }],
        0.1,
    );
    for _ in 0..9 {
        b.advance(vec![], 0.1);
    }
    let victim = b.active[&StateId(2)].unit().unwrap();
    assert_eq!(victim.dynamic.health, 5455.);
    assert!(victim.effective().block_cast && victim.effective().block_attack);
    assert!(!victim.effective().block_move);
    b.advance(
        vec![Command {
            player: 2,
            target: Point { x: 190., y: 80. },
        }],
        0.1,
    );
    assert!(b.active[&StateId(2)].unit().unwrap().dynamic.position.x > 110.);
    for _ in 0..15 {
        b.advance(vec![], 0.1);
    }
    assert!(b.active[&StateId(2)].unit().unwrap().effective().block_cast);
    b.advance(vec![], 0.1);
    assert!(!b.active[&StateId(2)].unit().unwrap().effective().block_cast);
}
#[test]
fn disarm_windup_stops_and_rejects_normal_movement() {
    let mut b = Battle::new(test_config());
    b.advance_inputs(vec![move_input(100., 80.)], 0.1);
    assert!(player(&b).data.movement.is_some());
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 150., y: 80. },
            },
            move_input(100., 80.),
        ],
        0.1,
    );
    let pos = player(&b).unit.dynamic.position;
    assert!(player(&b).data.movement.is_none());
    b.advance_inputs(vec![move_input(100., 80.)], 0.5);
    assert_eq!(player(&b).unit.dynamic.position, pos);
    assert!(player(&b).data.movement.is_none());
}
#[test]
fn saturated_cast_queue_reports_rejection_without_overwriting() {
    let mut cfg = test_config();
    cfg.cast_queue_limit = 1;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let first = p.data.deck[0].id;
    let later = p.data.deck[1].id;
    let input = |card_id| Input::Cast {
        player: 1,
        card_id,
        target: Point { x: 100., y: 80. },
    };
    b.advance_inputs(vec![input(first), input(later), input(later)], 0.1);
    assert_eq!(player(&b).data.queued_casts.len(), 1);
    assert_eq!(player(&b).data.cast_queue_rejections, 1);
    assert_eq!(
        b.snapshot()
            .for_player(1)
            .private
            .unwrap()
            .cast_queue_rejections,
        1
    );
}
#[test]
fn disarm_windup_queues_later_card_without_premature_cost() {
    let mut b = Battle::new(test_config());
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 1000.;
    let p = player_mut(&mut b);
    let test = p
        .data
        .deck
        .iter()
        .position(|c| c.kind == "test_instant")
        .unwrap();
    p.data.deck.swap(1, test);
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    p.data.mana = 10.;
    let first = p.data.deck[0].id;
    let second = p.data.deck[1].id;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: first,
                target: Point { x: 100., y: 80. },
            },
            Input::Cast {
                player: 1,
                card_id: second,
                target: Point { x: 100., y: 80. },
            },
        ],
        0.1,
    );
    assert_eq!(player(&b).data.queued_casts.len(), 1);
    assert!(player(&b).data.deck.iter().take(4).any(|c| c.id == second));
    assert!(player(&b).data.mana > 6.99);
    b.advance(vec![], 0.9);
    assert_eq!(player(&b).data.queued_casts.len(), 1);
    b.advance(vec![], 0.01);
    assert!(player(&b).data.queued_casts.is_empty());
    assert!(!player(&b).data.deck.iter().take(4).any(|c| c.id == second));
}
#[derive(Debug)]
struct TestCopyDiscount;
impl player::CostModifier for TestCopyDiscount {
    fn apply(&self, ctx: &crate::cards::formulas::CopyCostContext<'_>, cost: f64) -> f64 {
        if ctx.played_kind == "spell_copy" && ctx.effect_kind == "disarming" {
            cost / 2.0
        } else {
            cost
        }
    }
}
#[test]
fn companion_and_virtual_summon_do_not_overwrite_spell_history() {
    let mut cfg = test_config();
    let mut def = player::definition("test_instant", &cfg).unwrap();
    def.kind = "summon_test".into();
    def.category = "summon".into();
    cfg.card_definitions.insert("summon_test".into(), def);
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.last_spell = Some(player::SpellRecord {
        kind: "disarming".into(),
        level: 18,
        base_cost: 3.,
        echo_bonus: 0,
    });
    p.data.deck[0].kind = "summon_test".into();
    p.data.deck[0].cost = 0.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 100., y: 80. },
        }],
        0.01,
    );
    assert_eq!(
        player(&b).data.last_spell.as_ref().unwrap().kind,
        "disarming"
    );
    let p = player_mut(&mut b);
    p.data.companion_elapsed = p.data.companion_duration;
    let companion = p.data.companions[0].id;
    b.advance_inputs(
        vec![Input::Companion {
            player: 1,
            card_id: companion,
            target: Point { x: 100., y: 80. },
        }],
        0.01,
    );
    assert_eq!(
        player(&b).data.last_spell.as_ref().unwrap().kind,
        "disarming"
    );
}
#[test]
fn repeated_flashback_keeps_original_identity_without_recursion() {
    let mut cfg = test_config();
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    for card in p.data.deck.iter_mut().take(2) {
        card.kind = "spell_copy".into();
        card.level = 18;
        card.cost = 0.;
    }
    p.data.last_spell = Some(player::SpellRecord {
        kind: "disarming".into(),
        level: 18,
        base_cost: 3.,
        echo_bonus: 0,
    });
    p.data.mana = 10.;
    let first = p.data.deck[0].id;
    let second = p.data.deck[1].id;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: first,
                target: Point { x: 190., y: 80. },
            },
            Input::Cast {
                player: 1,
                card_id: second,
                target: Point { x: 190., y: 80. },
            },
        ],
        0.1,
    );
    assert_eq!(player(&b).data.queued_casts.len(), 1);
    for _ in 0..9 {
        b.advance(vec![], 0.1);
    }
    assert_eq!(b.events.iter().filter(|e| matches!(&e.event,crate::cards::CardEvent::EffectExecuted(c) if c.kind=="disarming" && c.played_kind=="spell_copy")).count(),1);
    b.advance(vec![], 0.01);
    let p = player(&b);
    assert!(p.data.queued_casts.is_empty());
    assert_eq!(p.data.last_spell.as_ref().unwrap().kind, "disarming");
    assert_eq!(p.data.casting.as_ref().unwrap().context.kind, "disarming");
    assert_eq!(
        p.data.casting.as_ref().unwrap().context.played_kind,
        "spell_copy"
    );
    assert!(p.data.mana < 3.);
}
#[test]
fn flashback_uses_original_base_cost_after_discounted_spell() {
    let mut b = Battle::new(test_config());
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 1.;
    p.data.deck[1].kind = "spell_copy".into();
    p.data.deck[1].level = 18;
    p.data.deck[1].cost = 0.;
    let id = p.data.deck[0].id;
    let flash = p.data.deck[1].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 100., y: 80. },
        }],
        0.01,
    );
    let p = player(&b);
    assert_eq!(p.data.last_spell.as_ref().unwrap().base_cost, 3.);
    let card = p.data.deck.iter().find(|c| c.id == flash).unwrap();
    assert_eq!(p.data.resolve_card(card, &b.config).unwrap().cost, 4.);
}
#[test]
fn cheap_spell_caster_echo_flashback_uses_copied_spell_base_cost() {
    let mut cfg = test_config();
    cfg.player_max_health = 1000.;
    cfg.mana_initial = 10.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(999), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 100., y: 80. };
    let p = player_mut(&mut b);
    p.data.echo = Some("cheap_spell_caster".into());
    p.data.last_spell = Some(player::SpellRecord {
        kind: "disarming".into(),
        level: 18,
        base_cost: 3.,
        echo_bonus: 0,
    });
    p.data.deck[0].kind = "spell_copy".into();
    p.data.deck[0].level = 18;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 150., y: 80. },
        }],
        0.05,
    );
    assert_eq!(player(&b).data.casting.as_ref().unwrap().context.cost, 4.);
    for _ in 0..25 {
        b.advance(vec![], 0.05);
    }
    assert!((b.active[&StateId(2)].unit().unwrap().dynamic.health - 580.).abs() < 1e-8);
}
#[test]
fn expensive_spell_caster_bonus_counts_flashback_and_excludes_failed_requests() {
    let mut cfg = test_config();
    cfg.mana_initial = 10.;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.echo = Some("expensive_spell_caster".into());
    p.data.deck[0].kind = "spell_copy".into();
    p.data.deck[0].level = 18;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 100., y: 80. },
        }],
        0.01,
    );
    assert_eq!(player(&b).data.echo_cast_count, 0);
    player_mut(&mut b).data.last_spell = Some(player::SpellRecord {
        kind: "disarming".into(),
        level: 18,
        base_cost: 3.,
        echo_bonus: 0,
    });
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 100., y: 80. },
        }],
        0.01,
    );
    assert_eq!(player(&b).data.echo_cast_count, 1);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 100., y: 80. },
        }],
        0.01,
    );
    assert_eq!(player(&b).data.echo_cast_count, 1);
}
#[test]
fn flashback_cost_modifier_controls_snapshot_and_actual_payment() {
    let mut b = Battle::new(test_config());
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "spell_copy".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 0.;
    p.data.mana = 10.;
    let id = p.data.deck[0].id;
    p.data.last_spell = Some(player::SpellRecord {
        kind: "disarming".into(),
        level: 18,
        base_cost: 3.,
        echo_bonus: 0,
    });
    p.data
        .cost_modifiers
        .insert((StateId(900), 0), std::sync::Arc::new(TestCopyDiscount));
    assert_eq!(player(&b).data.snapshot(&b.config).hand[0].cost, 2.);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 100., y: 80. },
        }],
        0.01,
    );
    assert!(player(&b).data.mana >= 8. && player(&b).data.mana < 8.01);
}
#[test]
fn flashback_requires_history_then_reuses_disarm_and_charges_once() {
    let mut b = Battle::new(test_config());
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "spell_copy".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 0.;
    p.data.mana = 10.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 100., y: 80. },
        }],
        0.01,
    );
    assert_eq!(player(&b).data.mana, 10.);
    assert!(b.snapshot().cast_visuals.is_empty());
    assert_eq!(player(&b).data.deck[0].id, id);
    player_mut(&mut b).data.last_spell = Some(player::SpellRecord {
        kind: "disarming".into(),
        level: 18,
        base_cost: 3.,
        echo_bonus: 0,
    });
    let before = player(&b).data.snapshot(&b.config);
    assert_eq!(before.hand[0].cost, 4.);
    assert_eq!(before.hand[0].effect_kind.as_deref(), Some("disarming"));
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 100., y: 80. },
        }],
        0.01,
    );
    assert!(player(&b).data.mana < 6.01 && player(&b).data.mana >= 6.);
    assert_ne!(player(&b).data.deck[0].id, id);
    let cast = player(&b).data.casting.as_ref().unwrap();
    assert_eq!(cast.context.kind, "disarming");
    assert_eq!(cast.context.played_kind, "spell_copy");
    assert_eq!(cast.context.level, 18);
    assert_eq!(
        player(&b).data.last_spell.as_ref().unwrap().kind,
        "disarming"
    );
    assert_eq!(b.events.iter().filter(|e| matches!(&e.event,crate::cards::CardEvent::PlayerCardAccepted(c, _) if c.played_kind=="spell_copy")).count(),1);
}
#[test]
fn disarm_windup_hits_when_windup_ends() {
    let mut b = Battle::new(test_config());
    let p = player_mut(&mut b);
    p.data.deck[0].kind = "disarming".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.0;
    let card = p.data.deck[0].id;
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.dynamic.position = Point { x: 80., y: 80. };
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 100., y: 80. },
        }],
        0.5,
    );
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 100.0);
    b.advance(vec![], 0.5);
    assert!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health < 100.0,
        "damage must settle at windup completion"
    );
}
#[test]
fn consecutive_damage_and_heal_emit_distinct_settled_numbers() {
    let log = Log::default();
    let mut b = empty();
    let victim = b.insert_initial(Box::new(
        Fake::new(0, Action::Nothing, &log).unit(100., false),
    ));
    b.insert_initial(Box::new(Fake::new(2, Action::Hit(victim, 7.), &log)));
    b.insert_initial(Box::new(Fake::new(2, Action::Hit(victim, 13.), &log)));
    b.insert_initial(Box::new(Fake::new(2, Action::Heal(victim, 20.), &log)));
    b.advance(vec![], 0.01);
    let snap = b.snapshot();
    let values: Vec<_> = snap
        .visual_effects
        .iter()
        .map(|e| (e.kind, e.amount))
        .collect();
    assert_eq!(values, vec![("damage", 7.), ("damage", 13.), ("heal", 20.)]);
    assert_eq!(
        snap.visual_effects
            .iter()
            .map(|e| e.id)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
    assert_eq!(fake(&b, victim).unit.as_ref().unwrap().dynamic.health, 100.);
}
fn bird_context(source: StateId) -> crate::cards::CastContext {
    let cfg = BattleConfig::default();
    let def = cfg.card_definitions.get("circling_birds").unwrap();
    crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "circling_birds".into(),
        played_kind: "circling_birds".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "circling_birds".into(),
        values: def.parameters.clone(),
        level: 18,
        source,
        owner: 1,
        team: Team::A,
        target: Point { x: 0., y: 0. },
        origin: None,
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime()
}
#[test]
fn bird_tracking_survives_source_and_handles_lost_immune_and_expiry() {
    for mode in 0..4 {
        let log = Log::default();
        let mut b = empty();
        let source = b.insert_initial(Box::new(
            Fake::new(0, Action::Nothing, &log).unit(500., false),
        ));
        let mut e = Fake::new(0, Action::Nothing, &log).unit(500., false);
        let u = e.unit.as_mut().unwrap();
        u.team = Team::B;
        u.dynamic.position = Point { x: 39., y: 0. };
        let target = b.insert_initial(Box::new(e));
        let mut context = bird_context(source);
        context.values.insert("count".into(), 1.);
        if mode == 3 {
            context.values.insert("lifetime".into(), 0.2);
        }
        b.enqueue(crate::cards::execute(context).unwrap());
        b.advance(vec![], 0.1);
        b.advance(vec![], 0.1);
        assert_eq!(b.snapshot().projectiles.len(), 1);
        if mode == 0 {
            b.finish(source);
        }
        if mode == 1 {
            b.active
                .get_mut(&target)
                .unwrap()
                .as_any_mut()
                .downcast_mut::<Fake>()
                .unwrap()
                .tracking_available = false;
        }
        if mode == 2 {
            b.active
                .get_mut(&target)
                .unwrap()
                .as_any_mut()
                .downcast_mut::<Fake>()
                .unwrap()
                .projectile_contact = false;
        }
        b.advance(vec![], 0.1);
        assert!(b.snapshot().projectiles.is_empty(), "mode {mode}");
        assert_eq!(
            fake(&b, target).unit.as_ref().unwrap().dynamic.health,
            if mode == 0 { 449. } else { 500. },
            "mode {mode}"
        );
    }
}
#[test]
fn locked_bird_uses_configured_tracking_speed() {
    for speed in [40.0, 80.0] {
        let log = Log::default();
        let mut b = empty();
        let source = b.insert_initial(Box::new(
            Fake::new(0, Action::Nothing, &log).unit(500., false),
        ));
        let mut e = Fake::new(0, Action::Nothing, &log).unit(500., false);
        let u = e.unit.as_mut().unwrap();
        u.team = Team::B;
        u.dynamic.position = Point { x: 70., y: 0. };
        let target = b.insert_initial(Box::new(e));
        let mut context = bird_context(source);
        context.values.insert("count".into(), 1.);
        context.values.insert("speed".into(), speed);
        b.enqueue(crate::cards::execute(context).unwrap());
        b.advance(vec![], 0.1);
        b.advance(vec![], 0.1);
        let before = b.snapshot().projectiles[0].position;
        b.active
            .get_mut(&target)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position
            .x = 80.;
        b.advance(vec![], 0.1);
        let after = b.snapshot().projectiles[0].position;
        assert!((before.distance(after) - speed * 0.1).abs() < 1e-9);
    }
}
#[test]
fn cat_all_hits_occur_on_configured_ticks_at_supported_rates() {
    for hz in [20, 30, 60] {
        let mut cfg = test_config();
        cfg.player_max_health = 5755.;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(900), 0, Modifier::BlockAttack, false);
        }
        b.active
            .get_mut(&StateId(2))
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 80., y: 80. };
        let p = player_mut(&mut b);
        p.data.mana = 10.;
        p.data.deck[0].kind = "biting_cat".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 7.;
        let id = p.data.deck[0].id;
        let dt = 1. / hz as f64;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 70., y: 80. },
            }],
            dt,
        );
        for _ in 1..(19 * hz / 10 - 1) {
            b.advance(vec![], dt);
        }
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            5755.,
            "{hz}"
        );
        b.advance(vec![], dt);
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            5438.,
            "{hz}"
        );
        for _ in 0..(3 * hz - 1) {
            b.advance(vec![], dt);
        }
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            5438.,
            "{hz}"
        );
        b.advance(vec![], dt);
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            5121.,
            "{hz}"
        );
        for _ in 0..(3 * hz - 1) {
            b.advance(vec![], dt);
        }
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            5121.,
            "{hz}"
        );
        b.advance(vec![], dt);
        assert_eq!(
            b.active[&StateId(2)].unit().unwrap().dynamic.health,
            4503.,
            "{hz}"
        );
    }
}
#[test]
fn locked_bird_expires_at_fifteen_seconds_and_can_be_cleared() {
    let log = Log::default();
    for clear in [false, true] {
        let mut b = empty();
        let source = b.insert_initial(Box::new(
            Fake::new(0, Action::Nothing, &log).unit(500., false),
        ));
        let mut e = Fake::new(0, Action::Nothing, &log).unit(500., false);
        let u = e.unit.as_mut().unwrap();
        u.team = Team::B;
        u.dynamic.position = Point { x: 70., y: 0. };
        let target = b.insert_initial(Box::new(e));
        let mut context = bird_context(source);
        context.values.insert("count".into(), 1.);
        b.enqueue(crate::cards::execute(context).unwrap());
        b.advance(vec![], 0.1);
        b.advance(vec![], 0.1);
        let id = StateId(b.snapshot().projectiles[0].id);
        b.active
            .get_mut(&target)
            .unwrap()
            .unit_mut()
            .unwrap()
            .dynamic
            .position = Point { x: 3000., y: 0. };
        if clear {
            b.insert_initial(Box::new(Fake::new(3, Action::Clear(id), &log)));
            b.advance(vec![], 0.1);
        } else {
            for _ in 0..150 {
                b.advance(vec![], 0.1);
            }
        }
        assert!(b.snapshot().projectiles.is_empty());
        assert_eq!(fake(&b, target).unit.as_ref().unwrap().dynamic.health, 500.);
    }
}
#[test]
fn bird_independent_targets_are_selected_per_position() {
    let log = Log::default();
    let mut b = empty();
    let source = b.insert_initial(Box::new(
        Fake::new(0, Action::Nothing, &log).unit(500., false),
    ));
    let mut ids = Vec::new();
    for x in [-36., 36.] {
        let mut e = Fake::new(0, Action::Nothing, &log).unit(500., false);
        let u = e.unit.as_mut().unwrap();
        u.team = Team::B;
        u.dynamic.position = Point { x, y: 0. };
        ids.push(b.insert_initial(Box::new(e)));
    }
    b.enqueue(crate::cards::execute(bird_context(source)).unwrap());
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(ids
        .iter()
        .all(|id| fake(&b, *id).unit.as_ref().unwrap().dynamic.health < 500.));
}
#[test]
fn birds_and_cat_use_normal_rotation_and_flashback_identity() {
    let mut cfg = test_config();
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    for (i, kind, cost) in [
        (0, "circling_birds", 2.),
        (1, "biting_cat", 7.),
        (2, "spell_copy", 0.),
    ] {
        p.data.deck[i].kind = kind.into();
        p.data.deck[i].level = 18;
        p.data.deck[i].cost = cost;
    }
    let birds = p.data.deck[0].id;
    let cat = p.data.deck[1].id;
    let copy = p.data.deck[2].id;
    b.advance_inputs(
        vec![
            Input::Cast {
                player: 1,
                card_id: birds,
                target: Point { x: 50., y: 80. },
            },
            Input::Cast {
                player: 1,
                card_id: cat,
                target: Point { x: 70., y: 80. },
            },
        ],
        0.01,
    );
    let p = player(&b);
    assert!((p.data.mana - 11.).abs() < 1e-6);
    assert!(!p
        .data
        .deck
        .iter()
        .take(4)
        .any(|c| c.id == birds || c.id == cat));
    assert_eq!(p.data.last_spell.as_ref().unwrap().kind, "biting_cat");
    let card = p.data.deck.iter().find(|c| c.id == copy).unwrap();
    let resolved = p.data.resolve_card(card, &b.config).unwrap();
    assert_eq!(resolved.definition.kind, "biting_cat");
    assert_eq!(resolved.cost, 8.);
    assert_eq!(resolved.level, 18);
}
#[test]
fn cats_run_independently_with_unlimited_cast_range() {
    let mut cfg = test_config();
    cfg.player_max_health = 5755.;
    cfg.mana_initial = 20.;
    cfg.mana_max = 20.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(900), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
    let p = player_mut(&mut b);
    for c in &mut p.data.deck[0..2] {
        c.kind = "biting_cat".into();
        c.level = 18;
        c.cost = 7.;
    }
    let first = p.data.deck[0].id;
    let second = p.data.deck[1].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: first,
            target: Point { x: 90., y: 80. },
        }],
        0.01,
    );
    assert_ne!(player(&b).data.deck[0].id, first);
    assert!((player(&b).data.mana - 13.).abs() < 1e-6);
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: second,
            target: Point { x: 70., y: 80. },
        }],
        0.01,
    );
    b.advance(vec![], 0.01);
    assert_eq!(b.snapshot().area_visuals.len(), 2);
    for _ in 0..820 {
        b.advance(vec![], 0.01);
    }
    let numbers = b.snapshot().visual_effects;
    assert_eq!(
        numbers
            .iter()
            .filter(|e| e.kind == "damage" && e.amount == 317.)
            .count(),
        4
    );
    assert_eq!(
        numbers
            .iter()
            .filter(|e| e.kind == "damage" && e.amount == 618.)
            .count(),
        2
    );
    assert_eq!(player(&b).data.move_cards, 34);
    assert!((player(&b).data.mana - 8.).abs() < 1e-6);
}
#[test]
fn cat_and_orbiting_birds_continue_after_source_is_destroyed() {
    let log = Log::default();
    let mut b = empty();
    let mut source_state = Fake::new(0, Action::Nothing, &log).unit(500., false);
    source_state.unit.as_mut().unwrap().dynamic.position = Point { x: 50., y: 80. };
    let source = b.insert_initial(Box::new(source_state));
    let mut enemy = Fake::new(0, Action::Nothing, &log).unit(3000., false);
    let u = enemy.unit.as_mut().unwrap();
    u.team = Team::B;
    u.dynamic.position = Point { x: 70., y: 80. };
    let target = b.insert_initial(Box::new(enemy));
    let cfg = BattleConfig::default();
    let def = cfg.card_definitions.get("biting_cat").unwrap();
    let ctx = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "biting_cat".into(),
        played_kind: "biting_cat".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "biting_cat".into(),
        values: def.parameters.clone(),
        level: 18,
        source,
        owner: 1,
        team: Team::A,
        target: Point { x: 70., y: 80. },
        origin: Some(Point { x: 50., y: 80. }),
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    b.enqueue(crate::cards::execute(ctx).unwrap());
    for _ in 0..200 {
        b.advance(vec![], 0.01);
    }
    b.finish(source);
    for _ in 0..620 {
        b.advance(vec![], 0.01);
    }
    let amounts = b
        .snapshot()
        .visual_effects
        .iter()
        .filter(|v| v.kind == "damage")
        .map(|v| v.amount)
        .collect::<Vec<_>>();
    assert_eq!(amounts, vec![317., 317., 618.]);
    assert_eq!(
        fake(&b, target).unit.as_ref().unwrap().dynamic.health,
        1748.
    );
    let mut b = empty();
    let source = b.insert_initial(Box::new(
        Fake::new(0, Action::Nothing, &log).unit(500., false),
    ));
    b.enqueue(crate::cards::execute(bird_context(source)).unwrap());
    b.advance(vec![], 0.1);
    b.advance(vec![], 0.1);
    b.finish(source);
    b.advance(vec![], 0.1);
    assert_eq!(b.snapshot().projectiles.len(), 6);
}
#[test]
fn cat_third_stage_switch_tracks_configured_second_hit() {
    let mut cfg = test_config();
    let p = &mut cfg
        .card_definitions
        .get_mut("biting_cat")
        .unwrap()
        .parameters;
    p.insert("hit2".into(), 4.7);
    p.insert("lock2".into(), 4.4);
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.mana = 10.;
    p.data.deck[0].kind = "biting_cat".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 7.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 70., y: 80. },
        }],
        0.1,
    );
    while b.elapsed < 4.6 - 1e-8 {
        b.advance(vec![], 0.1);
    }
    assert_eq!(b.snapshot().area_visuals[0].radius, 30.);
    b.advance(vec![], 0.1);
    assert_eq!(b.snapshot().area_visuals[0].radius, 40.);
}
#[test]
fn cat_area_center_is_clamped_while_ring_can_extend_outside() {
    let log = Log::default();
    let mut b = empty();
    let mut caster = Fake::new(0, Action::Nothing, &log).unit(500., false);
    caster.unit.as_mut().unwrap().dynamic.position = Point { x: 190., y: 150. };
    let source = b.insert_initial(Box::new(caster));
    let mut enemy = Fake::new(0, Action::Nothing, &log).unit(3000., false);
    let u = enemy.unit.as_mut().unwrap();
    u.team = Team::B;
    u.dynamic.position = Point { x: 165., y: 160. };
    let target = b.insert_initial(Box::new(enemy));
    let cfg = BattleConfig::default();
    let def = cfg.card_definitions.get("biting_cat").unwrap();
    let ctx = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "biting_cat".into(),
        played_kind: "biting_cat".into(),
        instance_id: None,
        target_unit: None,
        effect_id: "biting_cat".into(),
        values: def.parameters.clone(),
        level: 18,
        source,
        owner: 1,
        team: Team::A,
        target: Point { x: 200., y: 160. },
        origin: Some(Point { x: 190., y: 150. }),
        facing: 0.,
        invocation: crate::cards::Invocation::Effect,
        cost: 0.,
    }
    .separate_runtime();
    b.enqueue(crate::cards::execute(ctx).unwrap());
    for _ in 0..20 {
        b.advance(vec![], 0.1);
    }
    b.active
        .get_mut(&source)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 200., y: 160. };
    for _ in 0..11 {
        b.advance(vec![], 0.1);
    }
    let area = &b.snapshot().area_visuals[0];
    assert_eq!(area.center, Point { x: 200., y: 160. });
    assert!(area.center.x + area.radius > 200. && area.center.y + area.radius > 160.);
    for _ in 0..20 {
        b.advance(vec![], 0.1);
    }
    assert_eq!(
        fake(&b, target).unit.as_ref().unwrap().dynamic.health,
        2366.
    );
}
#[test]
fn terminal_result_continues_existing_cat_and_rejects_new_commands() {
    let log = Log::default();
    let mut cfg = test_config();
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(900), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
    let p = player_mut(&mut b);
    p.data.mana = 10.;
    p.data.deck[0].kind = "biting_cat".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 7.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 70., y: 80. },
        }],
        0.01,
    );
    for _ in 0..100 {
        b.advance(vec![], 0.01);
    }
    let killer = b.insert_initial(Box::new(Fake::new(
        3,
        Action::Hit(StateId(1), 10000.),
        &log,
    )));
    b.advance(vec![], 0.01);
    assert_eq!(b.result, Some(BattleResult::Winner { player_id: 2 }));
    action(&mut b, killer, Action::Nothing);
    assert_eq!(b.snapshot().area_visuals.len(), 1);
    let prior = player(&b).target;
    b.advance(
        vec![Command {
            player: 1,
            target: Point { x: 99., y: 80. },
        }],
        0.01,
    );
    assert_eq!(player(&b).target, prior);
    for _ in 0..100 {
        b.advance(vec![], 0.01);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, 5438.);
    assert_eq!(b.result, Some(BattleResult::Winner { player_id: 2 }));
}
#[test]
fn cat_area_switches_tracks_and_locks_on_battle_time() {
    let mut cfg = test_config();
    cfg.player_max_health = 5755.;
    let mut b = Battle::new(cfg);
    let p = player_mut(&mut b);
    p.data.mana = 10.;
    p.data.deck[0].kind = "biting_cat".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 7.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 70., y: 80. },
        }],
        0.1,
    );
    while b.elapsed < 1.5 - 1e-8 {
        b.advance(vec![], 0.1);
    }
    assert!((b.snapshot().area_visuals[0].center.x - 70.).abs() < 1e-9);
    player_mut(&mut b).unit.dynamic.position.x = 60.;
    while b.elapsed < 2.9 - 1e-8 {
        b.advance(vec![], 0.1);
    }
    assert!((b.snapshot().area_visuals[0].center.x - 70.).abs() < 1e-9);
    while b.elapsed < 3.1 - 1e-8 {
        b.advance(vec![], 0.1);
    }
    assert!((b.snapshot().area_visuals[0].center.x - 80.).abs() < 1e-9);
    while b.elapsed < 4.6 - 1e-8 {
        b.advance(vec![], 0.1);
    }
    player_mut(&mut b).unit.dynamic.position.x = 65.;
    b.advance(vec![], 0.1);
    assert!((b.snapshot().area_visuals[0].center.x - 80.).abs() < 1e-9);
    while b.elapsed < 5.0 - 1e-8 {
        b.advance(vec![], 0.1);
    }
    assert!((b.snapshot().area_visuals[0].center.x - 65.).abs() < 1e-9);
    while b.elapsed < 7.6 - 1e-8 {
        b.advance(vec![], 0.1);
    }
    player_mut(&mut b).unit.dynamic.position.x = 75.;
    b.advance(vec![], 0.1);
    assert!((b.snapshot().area_visuals[0].center.x - 65.).abs() < 1e-9);
}
#[test]
fn cat_three_stages_rewards_damage_and_forced_movement() {
    for hits in 0..=2 {
        let mut cfg = test_config();
        cfg.player_max_health = 5755.;
        cfg.mana_regen_interval = 1e12;
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(900), 0, Modifier::BlockAttack, false);
        }
        let p = player_mut(&mut b);
        p.data.mana = 10.;
        p.data.deck[0].kind = "biting_cat".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 7.;
        let card = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: card,
                target: Point { x: 70., y: 80. },
            }],
            0.01,
        );
        assert_ne!(player(&b).data.deck[0].id, card);
        assert!((player(&b).data.mana - 3.).abs() < 1e-6);
        for i in 0..830 {
            let near = if i < 200 {
                hits >= 1
            } else if i < 510 {
                hits >= 2
            } else if i < 760 {
                false
            } else {
                true
            };
            b.active
                .get_mut(&StateId(2))
                .unwrap()
                .unit_mut()
                .unwrap()
                .dynamic
                .position = Point {
                x: if near { 70. } else { 150. },
                y: 80.,
            };
            b.advance(vec![], 0.01);
        }
        let snap = b.snapshot();
        let damage = match hits {
            0 => 475.,
            1 => 546.,
            _ => 618.,
        };
        assert!(
            snap.visual_effects
                .iter()
                .any(|v| v.kind == "damage" && v.amount == damage),
            "{hits}: {:?}",
            snap.visual_effects
                .iter()
                .map(|v| v.amount)
                .collect::<Vec<_>>()
        );
        assert_eq!(player(&b).data.move_cards, 30 + hits as u32);
        assert!((player(&b).data.mana - 4.).abs() < 1e-6);
    }
}
#[test]
fn cat_reward_parameters_apply_on_actual_hits() {
    let mut cfg = test_config();
    cfg.player_max_health = 5755.;
    cfg.mana_regen_interval = 1e12;
    let p = &mut cfg
        .card_definitions
        .get_mut("biting_cat")
        .unwrap()
        .parameters;
    p.insert("move_reward".into(), 2.);
    p.insert("mana_reward".into(), 2.);
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(900), 0, Modifier::BlockAttack, false);
    }
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 80., y: 80. };
    let p = player_mut(&mut b);
    p.data.mana = 10.;
    p.data.deck[0].kind = "biting_cat".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 7.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 70., y: 80. },
        }],
        0.01,
    );
    for _ in 0..820 {
        b.advance(vec![], 0.01);
    }
    assert_eq!(player(&b).data.move_cards, 34);
    assert!((player(&b).data.mana - 5.).abs() < 1e-6);
}
#[test]
fn cat_pulls_air_unit_over_configured_duration_unless_control_immune() {
    for immune in [false, true] {
        let mut cfg = test_config();
        cfg.player_max_health = 5755.;
        cfg.card_definitions
            .get_mut("biting_cat")
            .unwrap()
            .parameters
            .insert("pull_duration".into(), 0.4);
        let mut b = Battle::new(cfg);
        for id in [StateId(1), StateId(2)] {
            b.active
                .get_mut(&id)
                .unwrap()
                .unit_mut()
                .unwrap()
                .modifiers
                .register(StateId(900), 0, Modifier::BlockAttack, false);
        }
        {
            let u = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
            u.height = Height::Air;
            u.dynamic.position = Point { x: 120., y: 80. };
            if immune {
                u.modifiers
                    .register(StateId(901), 0, Modifier::ControlImmune, false);
            }
        }
        let p = player_mut(&mut b);
        p.unit.dynamic.position.x = 80.;
        p.data.mana = 10.;
        p.data.deck[0].kind = "biting_cat".into();
        p.data.deck[0].level = 18;
        p.data.deck[0].cost = 7.;
        let id = p.data.deck[0].id;
        b.advance_inputs(
            vec![Input::Cast {
                player: 1,
                card_id: id,
                target: Point { x: 100., y: 80. },
            }],
            0.01,
        );
        while b.elapsed < 8.1 - 1e-8 {
            b.advance(vec![], 0.01);
        }
        let mid = b.active[&StateId(2)].unit().unwrap().dynamic.position.x;
        if immune {
            assert!((mid - 120.).abs() < 1e-8);
        } else {
            assert!(mid > 100. && mid < 120., "{mid}");
        }
        while b.elapsed < 8.5 - 1e-8 {
            b.advance(vec![], 0.01);
        }
        let end = b.active[&StateId(2)].unit().unwrap().dynamic.position.x;
        assert!(
            (end - if immune { 120. } else { 100. }).abs() < 1e-8,
            "{end}"
        );
        assert!(b.snapshot().visual_effects.iter().any(|e| e.amount == 618.));
    }
}
#[test]
fn half_field_forced_movement_stops_at_midline_for_both_teams() {
    for (team, from, to, midpoint) in [(Team::A, 80., 140., 90.), (Team::B, 120., 60., 110.)] {
        let log = Log::default();
        let mut b = empty();
        let mut target = Fake::new(0, Action::Nothing, &log).unit(100., false);
        target.unit.as_mut().unwrap().team = team;
        target.unit.as_mut().unwrap().dynamic.position = Point { x: from, y: 80. };
        let id = b.insert_initial(Box::new(target));
        let movement = crate::movement::ForcedMove::new(
            id,
            Point { x: from, y: 80. },
            Point { x: to, y: 80. },
            0.2,
        )
        .unwrap()
        .within_own_half();
        b.enqueue(Box::new(movement));
        b.advance(vec![], 0.1);
        assert!((fake(&b, id).unit.as_ref().unwrap().dynamic.position.x - midpoint).abs() < 1e-9);
        b.advance(vec![], 0.1);
        assert!((fake(&b, id).unit.as_ref().unwrap().dynamic.position.x - 100.).abs() < 1e-9);
    }
}
#[test]
fn air_units_can_be_pulled_and_position_is_clamped_to_field() {
    let log = Log::default();
    let mut b = empty();
    let mut target = Fake::new(0, Action::Nothing, &log).unit(100., false);
    {
        let u = target.unit.as_mut().unwrap();
        u.height = Height::Air;
        u.dynamic.position = Point { x: 190., y: 150. };
    }
    let id = b.insert_initial(Box::new(target));
    b.enqueue(Box::new(
        crate::movement::ForcedMove::new(
            id,
            Point { x: 190., y: 150. },
            Point { x: 250., y: 200. },
            0.2,
        )
        .unwrap(),
    ));
    b.advance(vec![], 0.2);
    assert_eq!(
        fake(&b, id).unit.as_ref().unwrap().dynamic.position,
        Point { x: 200., y: 160. }
    );
}
#[test]
fn multiple_animals_grant_one_stack_but_no_player_resource() {
    let log = Log::default();
    let mut cfg = test_config();
    cfg.player_max_health = 5755.;
    cfg.mana_regen_interval = 1e12;
    let mut b = Battle::new(cfg);
    for id in [StateId(1), StateId(2)] {
        b.active
            .get_mut(&id)
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(900), 0, Modifier::BlockAttack, false);
    }
    let p = player_mut(&mut b);
    p.data.mana = 10.;
    p.data.deck[0].kind = "biting_cat".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 7.;
    let id = p.data.deck[0].id;
    for y in [75., 85.] {
        let mut enemy = Fake::new(0, Action::Nothing, &log).unit(3000., false);
        let u = enemy.unit.as_mut().unwrap();
        u.team = Team::B;
        u.height = Height::Air;
        u.dynamic.position = Point { x: 70., y };
        b.insert_initial(Box::new(enemy));
    }
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 70., y: 80. },
        }],
        0.01,
    );
    for _ in 0..830 {
        b.advance(vec![], 0.01);
    }
    // Two affected animals count as one successful stage and do not grant resources.
    assert_eq!(player(&b).data.move_cards, 30);
    assert!((player(&b).data.mana - 3.).abs() < 1e-6);
    let amounts = b
        .snapshot()
        .visual_effects
        .iter()
        .filter(|e| e.kind == "damage")
        .map(|e| e.amount)
        .collect::<Vec<_>>();
    assert_eq!(amounts.iter().filter(|v| **v == 317.).count(), 4);
    assert_eq!(amounts.iter().filter(|v| **v == 618.).count(), 2);
}
#[test]
fn forced_move_reaches_center_and_respects_control_immunity() {
    let log = Log::default();
    let mut b = empty();
    let mut target = Fake::new(0, Action::Nothing, &log).unit(100., false);
    target.unit.as_mut().unwrap().dynamic.position = Point { x: 50., y: 50. };
    let id = b.insert_initial(Box::new(target));
    b.enqueue(Box::new(
        crate::movement::ForcedMove::new(
            id,
            Point { x: 50., y: 50. },
            Point { x: 70., y: 50. },
            0.2,
        )
        .unwrap(),
    ));
    b.advance(vec![], 0.1);
    assert_eq!(fake(&b, id).unit.as_ref().unwrap().dynamic.position.x, 60.);
    b.advance(vec![], 0.1);
    assert_eq!(fake(&b, id).unit.as_ref().unwrap().dynamic.position.x, 70.);
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(99), 0, Modifier::ControlImmune, false);
    b.enqueue(Box::new(
        crate::movement::ForcedMove::new(
            id,
            Point { x: 70., y: 50. },
            Point { x: 90., y: 50. },
            0.2,
        )
        .unwrap(),
    ));
    b.advance(vec![], 0.2);
    assert_eq!(fake(&b, id).unit.as_ref().unwrap().dynamic.position.x, 70.);
}
#[test]
fn birds_spawn_evenly_and_move_with_source() {
    let mut parameters = bird_context(StateId(1)).values;
    parameters.insert("phase".into(), -1.0);
    assert!(crate::cards::valid_parameters(
        "circling_birds",
        &parameters
    ));
    let log = Log::default();
    let mut b = empty();
    let source = b.insert_initial(Box::new(
        Fake::new(0, Action::Nothing, &log).unit(500., false),
    ));
    b.enqueue(crate::cards::execute(bird_context(source)).unwrap());
    b.advance(vec![], 0.01);
    assert_eq!(b.pending.len(), 6);
    b.advance(vec![], 0.01);
    let shots = b.snapshot().projectiles;
    assert_eq!(shots.len(), 6);
    for shot in &shots {
        assert!((shot.position.length() - 18.).abs() < 1e-9);
    }
    assert!(
        shots[0].position.y < 0.0,
        "home view must rotate counterclockwise"
    );
    for pair in shots.windows(2) {
        assert!((pair[0].position.distance(pair[1].position) - 18.).abs() < 1e-8);
    }
    b.active
        .get_mut(&source)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position = Point { x: 7., y: 4. };
    b.advance(vec![], 0.5);
    let shots = b.snapshot().projectiles;
    for shot in &shots {
        assert!((shot.position.distance(Point { x: 7., y: 4. }) - 18.).abs() < 1e-8);
    }
}
#[test]
fn six_birds_damage_independently_and_timeout() {
    let log = Log::default();
    for enhanced in [false, true] {
        let mut b = empty();
        let source = b.insert_initial(Box::new(
            Fake::new(0, Action::Nothing, &log).unit(500., false),
        ));
        let mut enemy = Fake::new(0, Action::Nothing, &log).unit(500., false);
        enemy.unit.as_mut().unwrap().team = Team::B;
        enemy.unit.as_mut().unwrap().dynamic.position = Point { x: 40., y: 0. };
        let target = b.insert_initial(Box::new(enemy));
        let mut context = bird_context(source);
        if enhanced {
            context.invocation = crate::cards::Invocation::PlayerCard;
            context.runtime.cheap_spell_caster_echo = true;
        }
        b.enqueue(crate::cards::execute(context).unwrap());
        for _ in 0..180 {
            b.advance(vec![], 1. / 60.);
        }
        let amount = if enhanced { 71. } else { 51. };
        assert!(
            (fake(&b, target).unit.as_ref().unwrap().dynamic.health - (500. - 6. * amount)).abs()
                < 1e-8
        );
        assert_eq!(
            b.snapshot()
                .visual_effects
                .iter()
                .filter(|e| e.kind == "damage" && (e.amount - amount).abs() < 1e-8)
                .count(),
            6
        );
        assert!(b.snapshot().projectiles.is_empty());
    }
    let mut b = empty();
    let source = b.insert_initial(Box::new(
        Fake::new(0, Action::Nothing, &log).unit(500., false),
    ));
    b.enqueue(crate::cards::execute(bird_context(source)).unwrap());
    b.advance(vec![], 0.01);
    for _ in 0..16 {
        b.advance(vec![], 1.0);
    }
    assert!(b.snapshot().projectiles.is_empty());
}
#[test]
fn nearest_friendly_summon_selection_and_fallback() {
    use crate::auto_target::{resolve, Selection, Strategy};
    let log = Log::default();
    let mut b = empty();
    let mut source = Fake::new(0, Action::Nothing, &log).unit(100., false);
    source.unit.as_mut().unwrap().kind = UnitKind::Player;
    source.unit.as_mut().unwrap().dynamic.position = Point { x: 40., y: 50. };
    let source = b.insert_initial(Box::new(source));
    let mut ally = Fake::new(0, Action::Nothing, &log).unit(100., false);
    ally.unit.as_mut().unwrap().dynamic.position = Point { x: 80., y: 50. };
    let ally = b.insert_initial(Box::new(ally));
    let mut enemy = Fake::new(0, Action::Nothing, &log).unit(100., false);
    enemy.unit.as_mut().unwrap().team = Team::B;
    enemy.unit.as_mut().unwrap().dynamic.position = Point { x: 45., y: 50. };
    b.insert_initial(Box::new(enemy));
    let mut def = b.config.card_definitions["disarming"].clone();
    def.target_range = Some(20.);
    let pick = |battle: &Battle| {
        let view = BattleView {
            dt: 0.1,
            active: &battle.active,
            events: &battle.events,
            tick: 0,
            grade: Grade(2),
            bounds: battle.config.battlefield_bounds(),
            config: &battle.config,
        };
        resolve(
            &view,
            source,
            Team::A,
            Strategy::NearestFriendlySummonOrSelf,
            &def,
        )
    };
    assert_eq!(
        pick(&b),
        Some(Selection::Position(Point { x: 60., y: 50. }))
    );
    b.active
        .get_mut(&ally)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.;
    assert_eq!(
        pick(&b),
        Some(Selection::Position(Point { x: 40., y: 50. }))
    );
}
#[test]
fn channel_selection_circle_selects_closest_eligible_unit() {
    let log = Log::default();
    let mut b = empty();
    let mut ids = Vec::new();
    for (team, x, health) in [
        (Team::A, 10., 100.),
        (Team::B, 11., 100.),
        (Team::B, 13., 100.),
        (Team::B, 10.5, 0.),
    ] {
        let mut state = Fake::new(0, Action::Nothing, &log).unit(health, false);
        let unit = state.unit.as_mut().unwrap();
        unit.team = team;
        unit.dynamic.position = Point { x, y: 0. };
        unit.hit_radius = 1.;
        ids.push(b.insert_initial(Box::new(state)));
    }
    let view = BattleView {
        dt: 0.1,
        active: &b.active,
        events: &b.events,
        tick: 0,
        grade: Grade(2),
        bounds: b.config.battlefield_bounds(),
        config: &b.config,
    };
    let selected = crate::targeting::nearest_unit_in_circle(
        &view,
        Point { x: 10., y: 0. },
        2.,
        |_, state, unit| unit.team == Team::B && !state.is_dead() && unit.dynamic.health > 0.,
    );
    assert_eq!(selected, Some(ids[1]));
    let on_edge =
        crate::targeting::nearest_unit_in_circle(&view, Point { x: 10., y: 0. }, 2., |id, _, _| {
            id == ids[2]
        });
    assert_eq!(on_edge, Some(ids[2]));
}
#[test]
fn target_query_filters_teams_height_range_and_uses_policy() {
    let log = Log::default();
    let mut b = empty();
    for (team, kind, height, x, radius) in [
        (Team::B, UnitKind::Player, Height::Ground, 10., 1.),
        (Team::B, UnitKind::Companion, Height::Air, 55., 5.),
        (Team::B, UnitKind::Companion, Height::Ground, 57., 5.),
        (Team::A, UnitKind::Companion, Height::Ground, 1., 1.),
        (Team::B, UnitKind::Animal, Height::Ground, 20., 1.),
    ] {
        let mut f = Fake::new(0, Action::Nothing, &log).unit(100., false);
        let u = f.unit.as_mut().unwrap();
        u.team = team;
        u.kind = kind;
        u.height = height;
        u.dynamic.position = Point { x, y: 0. };
        u.hit_radius = radius;
        b.insert_initial(Box::new(f));
    }
    let view = BattleView {
        dt: 0.1,
        active: &b.active,
        events: &b.events,
        tick: 0,
        grade: Grade(2),
        bounds: b.config.battlefield_bounds(),
        config: &b.config,
    };
    let ranked = crate::targeting::ranked_enemies(
        &view,
        Point { x: 0., y: 0. },
        Team::A,
        50.,
        |_, _| true,
        |kind| match kind {
            UnitKind::Companion => 0,
            UnitKind::Animal => 1,
            UnitKind::Clone => 2,
            UnitKind::Structure => 1,
            UnitKind::Player => 3,
        },
    );
    assert_eq!(
        ranked.iter().map(|v| v.id.0).collect::<Vec<_>>(),
        vec![2, 5, 1]
    );
    let ground = crate::targeting::ranked_enemies(
        &view,
        Point { x: 0., y: 0. },
        Team::A,
        50.,
        |_, h| h == Height::Ground,
        |_| 0,
    );
    assert_eq!(
        ground.iter().map(|v| v.id.0).collect::<Vec<_>>(),
        vec![1, 5]
    );
}
#[test]
fn disarm_first_target_does_not_depend_on_insertion_order() {
    for order in [[0, 1], [1, 0]] {
        let log = Log::default();
        let mut b = empty();
        let source = b.insert_initial(Box::new(
            Fake::new(0, Action::Nothing, &log).unit(500., false),
        ));
        let mut ids = [StateId(0); 2];
        for i in order {
            let mut state = Fake::new(0, Action::Nothing, &log).unit(500., false);
            let u = state.unit.as_mut().unwrap();
            u.team = Team::B;
            if i == 0 {
                u.dynamic.position = Point { x: 40., y: -8. };
                u.hit_radius = 5.;
            } else {
                u.dynamic.position = Point { x: 42.5, y: 9. };
                u.hit_radius = 10.;
            }
            ids[i] = b.insert_initial(Box::new(state));
        }
        let values = [
            ("base_level", 6.),
            ("base_damage", 134.),
            ("growth_numerator", 107.),
            ("growth_denominator", 100.),
            ("half_width", 10.),
            ("first_multiplier", 1.),
            ("secondary_multiplier", 0.75),
            ("duration", 2.8),
            ("wizard_reduction", 0.4),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let context = crate::cards::CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: "disarming".into(),
            played_kind: "disarming".into(),
            instance_id: None,
            target_unit: None,
            effect_id: "disarming".into(),
            values,
            level: 18,
            source,
            owner: 1,
            team: Team::A,
            target: Point { x: 50., y: 0. },
            origin: None,
            facing: 0.,
            invocation: crate::cards::Invocation::Effect,
            cost: 0.,
        }
        .separate_runtime();
        b.enqueue(crate::cards::execute(context).unwrap());
        b.advance(vec![], 0.01);
        assert_eq!(fake(&b, ids[0]).unit.as_ref().unwrap().dynamic.health, 275.);
        assert_eq!(fake(&b, ids[1]).unit.as_ref().unwrap().dynamic.health, 200.);
        let numbers = &b.snapshot().visual_effects;
        assert_eq!(numbers.len(), 2);
        assert!(numbers
            .iter()
            .any(|v| v.kind == "damage" && v.amount == 225. && v.origin.x == 40.));
        assert!(numbers
            .iter()
            .any(|v| v.kind == "damage" && v.amount == 300. && v.origin.x == 42.5));
    }
}
#[test]
fn disarm_effect_applies_ranked_damage_and_expires() {
    let log = Log::default();
    let mut b = empty();
    let mut caster = Fake::new(0, Action::Nothing, &log).unit(500., false);
    caster.unit.as_mut().unwrap().dynamic.position = Point { x: 0., y: 0. };
    let source = b.insert_initial(Box::new(caster));
    let mut first = Fake::new(0, Action::Nothing, &log).unit(500., false);
    {
        let u = first.unit.as_mut().unwrap();
        u.team = Team::B;
        u.dynamic.position = Point { x: 40., y: -8. };
        u.hit_radius = 5.;
    }
    let mut second = Fake::new(0, Action::Nothing, &log).unit(500., false);
    {
        let u = second.unit.as_mut().unwrap();
        u.team = Team::B;
        u.dynamic.position = Point { x: 42.5, y: 9. };
        u.hit_radius = 10.;
    }
    let a = b.insert_initial(Box::new(first));
    let c = b.insert_initial(Box::new(second));
    let values = [
        ("base_level", 6.),
        ("base_damage", 134.),
        ("growth_numerator", 107.),
        ("growth_denominator", 100.),
        ("half_width", 10.),
        ("first_multiplier", 1.),
        ("secondary_multiplier", 0.75),
        ("duration", 2.8),
        ("wizard_reduction", 0.4),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let context = crate::cards::CastContext {
        runtime: crate::cards::CastRuntime::default(),
        kind: "disarming".into(),
        played_kind: String::new(),
        instance_id: None,
        target_unit: None,
        effect_id: "disarming".into(),
        values,
        level: 18,
        source,
        owner: 1,
        team: Team::A,
        target: Point { x: 50., y: 0. },
        origin: None,
        facing: 0.,
        invocation: crate::cards::Invocation::PlayerCard,
        cost: 3.,
    }
    .separate_runtime();
    b.enqueue(crate::cards::execute(context).unwrap());
    b.advance(vec![], 0.01);
    assert_eq!(fake(&b, c).unit.as_ref().unwrap().dynamic.health, 200.);
    assert_eq!(fake(&b, a).unit.as_ref().unwrap().dynamic.health, 275.);
    assert!(fake(&b, c).unit.as_ref().unwrap().effective().block_attack);
    assert!(!fake(&b, c).unit.as_ref().unwrap().effective().block_move);
    b.advance(vec![], 2.8);
    assert!(!fake(&b, c).unit.as_ref().unwrap().effective().block_attack);
}
#[test]
fn strip_equal_entry_is_tied_by_state_id() {
    let log = Log::default();
    let mut b = empty();
    let mut ids = vec![];
    for _ in 0..2 {
        let mut state = Fake::new(0, Action::Nothing, &log).unit(100., false);
        let unit = state.unit.as_mut().unwrap();
        unit.team = Team::B;
        unit.dynamic.position = Point { x: 40., y: 0. };
        unit.hit_radius = 5.;
        ids.push(b.insert_initial(Box::new(state)));
    }
    let view = BattleView {
        active: &b.active,
        dt: 0.,
        events: &b.events,
        tick: b.tick,
        grade: Grade(2),
        bounds: b.config.battlefield_bounds(),
        config: &b.config,
    };
    assert_eq!(
        view.enemy_units_in_strip(Point { x: 0., y: 0. }, Point { x: 1., y: 0. }, 10., Team::A)
            .iter()
            .map(|hit| hit.0)
            .collect::<Vec<_>>(),
        ids
    );
}
#[test]
fn forward_strip_query_orders_by_entry_and_filters_allies() {
    let log = Log::default();
    let mut b = empty();
    let mut first = Fake::new(0, Action::Nothing, &log).unit(100., false);
    {
        let u = first.unit.as_mut().unwrap();
        u.team = Team::B;
        u.dynamic.position = Point { x: 40., y: -8. };
        u.hit_radius = 5.;
    }
    let mut second = Fake::new(0, Action::Nothing, &log).unit(100., false);
    {
        let u = second.unit.as_mut().unwrap();
        u.team = Team::B;
        u.dynamic.position = Point { x: 42.5, y: 9. };
        u.hit_radius = 10.;
        u.height = Height::Air;
    }
    let a = b.insert_initial(Box::new(first));
    let c = b.insert_initial(Box::new(second));
    let ally = b.insert_initial(Box::new(
        Fake::new(0, Action::Nothing, &log).unit(100., false),
    ));
    let view = BattleView {
        active: &b.active,
        dt: 0.,
        events: &b.events,
        tick: b.tick,
        grade: Grade(2),
        bounds: b.config.battlefield_bounds(),
        config: &b.config,
    };
    let hits =
        view.enemy_units_in_strip(Point { x: 0., y: 0. }, Point { x: 1., y: 0. }, 10., Team::A);
    assert_eq!(hits.iter().map(|h| h.0).collect::<Vec<_>>(), vec![c, a]);
    assert!(!hits.iter().any(|h| h.0 == ally));
    let shifted = view.enemy_units_in_strip(
        Point { x: 0., y: -8. },
        Point { x: 1., y: 0. },
        10.,
        Team::A,
    );
    assert_eq!(shifted.iter().map(|h| h.0).collect::<Vec<_>>(), vec![a, c]);
}
#[test]
fn spell_history_changes_only_after_accepted_spell_and_records_base_cost() {
    let mut b = Battle::new(test_config());
    let index = player(&b)
        .data
        .deck
        .iter()
        .position(|c| c.kind == "test_stop")
        .unwrap();
    player_mut(&mut b).data.deck.swap(0, index);
    player_mut(&mut b).data.deck[0].cost = 1.0;
    let id = player(&b).data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: 999999,
            target: Point { x: 0., y: 0. },
        }],
        0.01,
    );
    assert!(player(&b).data.last_spell.is_none());
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 0., y: 0. },
        }],
        0.01,
    );
    let record = player(&b).data.last_spell.as_ref().unwrap();
    assert_eq!(record.kind, "test_stop");
    assert_eq!(record.base_cost, b.config.test_stop_cost);
}
#[test]
fn card_effect_operations_use_existing_grade_commit() {
    let mut battle = Battle::new(test_config());
    for amount in [3.0, 8.0] {
        let mut values = BTreeMap::new();
        values.insert("amount".into(), amount);
        let context = crate::cards::CastContext {
            runtime: crate::cards::CastRuntime::default(),
            kind: "probe".into(),
            played_kind: String::new(),
            instance_id: None,
            target_unit: None,
            effect_id: "probe_damage".into(),
            values,
            level: 1,
            source: StateId(1),
            owner: 1,
            team: Team::A,
            target: Point { x: 0., y: 0. },
            origin: None,
            facing: 0.,
            invocation: crate::cards::Invocation::Effect,
            cost: 0.,
        }
        .separate_runtime();
        battle.enqueue(crate::cards::execute(context).unwrap());
    }
    assert_eq!(player(&battle).unit.dynamic.health, 100.0);
    battle.advance(vec![], 0.01);
    assert_eq!(player(&battle).unit.dynamic.health, 89.0);
}
#[test]
fn grades_descend_and_high_changes_are_visible_to_lower() {
    let log = Log::default();
    let mut b = empty();
    let animal = b.insert_initial(Box::new(
        Fake::new(0, Action::ObserveOwnHealth, &log).unit(100., false),
    ));
    b.insert_initial(Box::new(Fake::new(3, Action::Hit(animal, 20.), &log)));
    b.insert_initial(Box::new(Fake::new(2, Action::Nothing, &log)));
    b.advance(vec![], 0.);
    assert_eq!(
        log.lock().unwrap().iter().map(|x| x.0).collect::<Vec<_>>(),
        vec![3, 2, 0]
    );
    assert_eq!(fake(&b, animal).unit.as_ref().unwrap().dynamic.health, 80.);
    assert_eq!(log.lock().unwrap().last(), Some(&(0, 80)));
}
#[test]
fn same_grade_reads_old_self_and_peer_updates_until_commit() {
    let log = Log::default();
    let mut b = empty();
    let first = b.insert_initial(Box::new(Fake::new(2, Action::Nothing, &log)));
    let second = b.insert_initial(Box::new(Fake::new(2, Action::Observe(first), &log)));
    b.advance(vec![], 0.);
    assert_eq!(*log.lock().unwrap(), vec![(2, 0), (2, 0)]);
    assert_eq!(fake(&b, first).value, 1);
    assert_eq!(fake(&b, second).value, 1);
}
#[test]
fn damage_accumulates_and_illegal_grade_modifications_are_ignored() {
    let log = Log::default();
    let mut b = empty();
    let victim = b.insert_initial(Box::new(
        Fake::new(0, Action::Nothing, &log).unit(500., false),
    ));
    let high = b.insert_initial(Box::new(Fake::new(2, Action::Hit(victim, 100.), &log)));
    b.insert_initial(Box::new(Fake::new(2, Action::Hit(victim, 200.), &log)));
    b.insert_initial(Box::new(Fake::new(2, Action::Clear(high), &log)));
    b.insert_initial(Box::new(Fake::new(1, Action::Clear(high), &log)));
    b.advance(vec![], 0.);
    assert_eq!(fake(&b, victim).unit.as_ref().unwrap().dynamic.health, 200.);
    assert!(b.active.contains_key(&high));
}
#[test]
fn spawn_is_deferred_and_end_does_not_remove_independent_state() {
    let log = Log::default();
    let mut b = empty();
    let source = b.insert_initial(Box::new(Fake::new(3, Action::Spawn, &log)));
    b.advance(vec![], 0.);
    assert!(!b.active.contains_key(&source));
    assert_eq!(b.pending.len(), 1);
    assert_eq!(log.lock().unwrap().len(), 1);
    b.advance(vec![], 0.);
    assert_eq!(log.lock().unwrap().len(), 2);
    assert_eq!(b.active.len(), 1);
}
#[test]
fn end_hook_spawns_deferred_and_independent_state_handles_missing_source() {
    let log = Log::default();
    let mut b = empty();
    let source = b.insert_initial(Box::new(Fake::new(3, Action::FinishSpawn, &log)));
    b.insert_initial(Box::new(Fake::new(2, Action::Observe(source), &log)));
    b.advance(vec![], 0.0);
    assert!(!b.active.contains_key(&source));
    assert_eq!(b.pending.len(), 1);
    assert_eq!(log.lock().unwrap().last(), Some(&(2, -1)));
    b.advance(vec![], 0.0);
    assert_eq!(log.lock().unwrap().last().unwrap().0, 1);
}
#[test]
fn duplicate_clear_runs_end_once() {
    let log = Log::default();
    let mut b = empty();
    let target = Fake::new(1, Action::Nothing, &log);
    let ends = target.ends.clone();
    let id = b.insert_initial(Box::new(target));
    b.insert_initial(Box::new(Fake::new(3, Action::Clear(id), &log)));
    b.insert_initial(Box::new(Fake::new(3, Action::Clear(id), &log)));
    b.advance(vec![], 0.);
    assert_eq!(*ends.lock().unwrap(), 1);
    assert!(!b.active.contains_key(&id));
}
#[test]
fn deaths_are_current_tick_and_players_survive_without_repeated_death() {
    let log = Log::default();
    let mut b = empty();
    let animal = Fake::new(0, Action::Nothing, &log).unit(5., false);
    let animal_deaths = animal.deaths.clone();
    let animal_id = b.insert_initial(Box::new(animal));
    let player = Fake::new(0, Action::Nothing, &log).unit(5., true);
    let player_deaths = player.deaths.clone();
    let player_id = b.insert_initial(Box::new(player));
    b.insert_initial(Box::new(Fake::new(2, Action::Hit(animal_id, 10.), &log)));
    b.insert_initial(Box::new(Fake::new(2, Action::Hit(player_id, 10.), &log)));
    b.advance(vec![], 0.);
    assert!(!b.active.contains_key(&animal_id));
    assert!(fake(&b, player_id).dead);
    assert_eq!(*animal_deaths.lock().unwrap(), 1);
    assert_eq!(*player_deaths.lock().unwrap(), 1);
    b.advance(vec![], 0.);
    assert_eq!(*player_deaths.lock().unwrap(), 1);
}
#[test]
fn lethal_damage_then_healing_in_same_tick_saves_unit() {
    let log = Log::default();
    let mut b = empty();
    let id = b.insert_initial(Box::new(
        Fake::new(0, Action::Nothing, &log).unit(5., false),
    ));
    b.insert_initial(Box::new(Fake::new(2, Action::Hit(id, 10.), &log)));
    b.insert_initial(Box::new(Fake::new(2, Action::Heal(id, 6.), &log)));
    b.advance(vec![], 0.);
    assert_eq!(fake(&b, id).unit.as_ref().unwrap().dynamic.health, 1.);
    assert!(!fake(&b, id).dead);
}
#[test]
fn state_ids_are_never_reused_and_self_finish_is_removed() {
    let log = Log::default();
    let mut b = empty();
    let first = b.insert_initial(Box::new(Fake::new(3, Action::Finish, &log)));
    b.advance(vec![], 0.);
    let next = b.insert_initial(Box::new(Fake::new(3, Action::Nothing, &log)));
    assert_ne!(first, next);
    assert!(!b.active.contains_key(&first));
}
#[test]
fn actual_player_state_survives_death_without_repeating_it() {
    let mut b = Battle::new(test_config());
    let id = *b.active.keys().next().unwrap();
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.0;
    b.advance(vec![], 0.0);
    let player = b.active[&id]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    assert!(player.dead);
    b.advance(vec![], 0.0);
    assert!(
        b.active[&id]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .dead
    );
}
#[test]
fn death_settles_unpaid_movement_once_and_clears_target() {
    let mut b = Battle::new(test_config());
    let id = *b.active.keys().next().unwrap();
    b.advance(
        vec![Command {
            player: 1,
            target: Point { x: 95.0, y: 80.0 },
        }],
        0.1,
    );
    let before = player(&b).data.move_cards;
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.0;
    b.advance(vec![], 0.0);
    assert_eq!(player(&b).data.move_cards, before - 1);
    assert!(player(&b).data.movement.is_none());
    assert_eq!(player(&b).target, player(&b).unit.dynamic.position);
    b.advance(vec![], 1.0);
    assert_eq!(player(&b).data.move_cards, before - 1);
}
#[test]
fn private_snapshot_tracks_move_window_without_reset_on_retarget() {
    let mut b = Battle::new(test_config());
    b.advance(
        vec![Command {
            player: 1,
            target: Point { x: 100., y: 80. },
        }],
        0.2,
    );
    let a = serde_json::to_value(b.snapshot().for_player(1)).unwrap();
    assert_eq!(a["private"]["move_active"], true);
    assert_eq!(a["private"]["move_window_active"], true);
    b.advance(
        vec![Command {
            player: 1,
            target: Point { x: 95., y: 90. },
        }],
        0.2,
    );
    let b1 = serde_json::to_value(b.snapshot().for_player(1)).unwrap();
    assert!(
        b1["private"]["move_window_remaining"].as_f64().unwrap()
            < a["private"]["move_window_remaining"].as_f64().unwrap()
    );
    let opponent = serde_json::to_value(b.snapshot().for_player(2)).unwrap();
    assert_eq!(opponent["private"]["move_active"], false);
    b.advance(vec![], 0.6);
    let done = serde_json::to_value(b.snapshot().for_player(1)).unwrap();
    assert_eq!(done["private"]["move_active"], true);
    assert_eq!(done["private"]["move_window_active"], false);
    b.advance(vec![], 1.0);
    let arrived = serde_json::to_value(b.snapshot().for_player(1)).unwrap();
    assert_eq!(arrived["private"]["move_active"], false);
}
#[test]
fn death_does_not_charge_an_already_paid_move_twice() {
    let mut b = Battle::new(test_config());
    let id = *b.active.keys().next().unwrap();
    b.advance(
        vec![Command {
            player: 1,
            target: Point { x: 100.0, y: 80.0 },
        }],
        1.0,
    );
    let cards = player(&b).data.move_cards;
    assert!(player(&b).data.movement.as_ref().unwrap().charged);
    b.active
        .get_mut(&id)
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .health = 0.0;
    b.advance(vec![], 0.0);
    b.advance(vec![], 1.0);
    assert_eq!(player(&b).data.move_cards, cards);
    assert!(player(&b).data.movement.is_none());
}
#[test]
fn half_field_projection_and_edges_apply_to_centers_only() {
    let mut b = Battle::new(test_config());
    b.advance(
        vec![
            Command {
                player: 1,
                target: Point { x: 500., y: -20. },
            },
            Command {
                player: 2,
                target: Point { x: -10., y: 500. },
            },
        ],
        100.,
    );
    let s = b.snapshot();
    assert_eq!(s.players[0].target, Point { x: 100., y: 0. });
    assert_eq!(s.players[1].target, Point { x: 100., y: 160. });
    assert_eq!(s.players[0].position, s.players[0].target);
    assert_eq!(s.players[1].position, s.players[1].target);
    assert!(s.players[0].position.x + s.players[0].hit_radius > 100.);
    assert!(s.players[0].position.y - s.players[0].hit_radius < 0.);
    b.advance(
        vec![
            Command {
                player: 1,
                target: Point { x: -5., y: 160. },
            },
            Command {
                player: 2,
                target: Point { x: 250., y: 0. },
            },
        ],
        100.,
    );
    let s = b.snapshot();
    assert_eq!(s.players[0].position, Point { x: 0., y: 160. });
    assert_eq!(s.players[1].position, Point { x: 200., y: 0. });
}
#[test]
fn diagonal_short_movement_and_facing_are_independent() {
    let (position, facing) = move_towards(Point { x: 0., y: 0. }, Point { x: 3., y: 4. }, 2., 1.);
    assert!((position.distance(Point { x: 0., y: 0. }) - 2.).abs() < 1e-12);
    assert!((facing.unwrap() - 4_f64.atan2(3.)).abs() < 1e-12);
    assert_eq!(
        move_towards(Point { x: 0., y: 0. }, Point { x: 0.3, y: 0.4 }, 10., 1.).0,
        Point { x: 0.3, y: 0.4 }
    );
    let mut b = Battle::new(test_config());
    b.advance(
        vec![Command {
            player: 1,
            target: Point { x: 50., y: 100. },
        }],
        1.,
    );
    let before = b.snapshot().players[0].facing;
    b.advance(vec![], 1.);
    assert_eq!(b.snapshot().players[0].facing, before);
    assert!((before - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
}
#[test]
fn movement_order_and_speed_across_rates() {
    for hz in [20, 30, 60] {
        let mut b = Battle::new(test_config());
        let command = Command {
            player: 1,
            target: Point { x: 100., y: 80. },
        };
        b.advance(vec![command], 1. / hz as f64);
        for _ in 1..hz {
            b.advance(vec![], 1. / hz as f64);
        }
        assert!((b.snapshot().players[0].position.x - 85.).abs() < 1e-8);
    }
    let mut b = Battle::new(test_config());
    b.advance(
        vec![
            Command {
                player: 1,
                target: Point { x: 0., y: 80. },
            },
            Command {
                player: 1,
                target: Point { x: 100., y: 80. },
            },
        ],
        1. / 20.,
    );
    assert!((b.snapshot().players[0].position.x - 51.75).abs() < 1e-10);
}

#[test]
fn grouped_battle_configuration_rejects_ambiguous_or_unknown_fields() {
    let valid = serde_json::json!({"arena": {"width": 200}, "wizard": {"player_speed": 35}, "echoes": {"three_colored": {"damage_multiplier": 1.25}}});
    let flat = BattleConfig::normalize_groups(valid).unwrap();
    assert_eq!(flat["width"], 200);
    assert_eq!(flat["player_speed"], 35);
    assert_eq!(flat["three_colored"]["damage_multiplier"], 1.25);
    assert!(
        BattleConfig::normalize_groups(serde_json::json!({"width": 1, "arena": {"width": 2}}))
            .is_err()
    );
    assert!(BattleConfig::normalize_groups(serde_json::json!({"arena": {"widht": 200}})).is_err());
    assert!(BattleConfig::normalize_groups(serde_json::json!({"wizard": 1})).is_err());
    assert!(serde_json::from_str::<UniqueConfigValue>(r#"{"width":1,"width":2}"#).is_err());
    assert!(
        serde_json::from_str::<UniqueConfigValue>(r#"{"arena":{"width":1,"width":2}}"#).is_err()
    );
}
