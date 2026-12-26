use super::*;
use crate::attack::AttackPhase;
use crate::projectile::Projectile;
fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}
fn init() -> (Battle, StateId, StateId) {
    let b = Battle::new(test_config());
    let ids: Vec<_> = b.active.keys().copied().collect();
    (b, ids[0], ids[1])
}
fn unit(b: &mut Battle, id: StateId) -> &mut Unit {
    b.active.get_mut(&id).unwrap().unit_mut().unwrap()
}
fn player(b: &Battle, id: StateId) -> &PlayerState {
    b.active[&id].as_any().downcast_ref().unwrap()
}
fn player_mut(b: &mut Battle, id: StateId) -> &mut PlayerState {
    b.active
        .get_mut(&id)
        .unwrap()
        .as_any_mut()
        .downcast_mut()
        .unwrap()
}
fn shots(b: &Battle, source: StateId) -> usize {
    b.pending
        .values()
        .filter_map(|s| s.as_any().downcast_ref::<Projectile>())
        .filter(|p| p.source == Some(source))
        .count()
}
struct Dummy {
    unit: Unit,
    dead: bool,
    selectable: bool,
}
impl State for Dummy {
    fn collision_profile(
        &self,
        _: crate::collision::Parameters,
    ) -> Option<crate::collision::Profile> {
        None
    }
    fn grade(&self) -> Grade {
        UNIT_GRADE
    }
    fn unit(&self) -> Option<&Unit> {
        Some(&self.unit)
    }
    fn unit_mut(&mut self) -> Option<&mut Unit> {
        Some(&mut self.unit)
    }
    fn is_dead(&self) -> bool {
        self.dead
    }
    fn can_be_auto_target(&self) -> bool {
        self.selectable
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
fn add_target(b: &mut Battle, x: f64, y: f64, team: Team) -> StateId {
    let base = b.active.values().find_map(|s| s.unit()).unwrap().base;
    let unit = Unit {
        base,
        dynamic: UnitDynamic {
            position: pt(x, y),
            facing: 0.,
            health: 100.,
        },
        modifiers: Modifiers::default(),
        team,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    };
    b.insert_initial(Box::new(Dummy {
        unit,
        dead: false,
        selectable: true,
    }))
}
#[test]
fn range_uses_only_target_radius_and_filters_allies() {
    let (mut b, a, enemy) = init();
    unit(&mut b, a).hit_radius = 100.;
    unit(&mut b, enemy).dynamic.position = pt(105.001, 80.);
    let ally = add_target(&mut b, 51., 80., Team::A);
    b.advance(vec![], 0.01);
    assert_eq!(player(&b, a).attack.target, None);
    unit(&mut b, enemy).dynamic.position = pt(105., 80.);
    b.advance(vec![], 0.01);
    assert_eq!(player(&b, a).attack.target, Some(enemy));
    assert_ne!(player(&b, a).attack.target, Some(ally));
}
#[test]
fn nearest_tie_persistent_lock_and_invalidation() {
    let (mut b, a, original) = init();
    unit(&mut b, original).dynamic.position = pt(90., 80.);
    let other = add_target(&mut b, 90., 80., Team::B);
    b.advance(vec![], 0.01);
    assert_eq!(player(&b, a).attack.target, Some(original));
    unit(&mut b, other).dynamic.position = pt(60., 80.);
    b.advance(vec![], 0.01);
    assert_eq!(player(&b, a).attack.target, Some(original));
    unit(&mut b, original)
        .modifiers
        .register(StateId(999), 1, Modifier::Invisible, false);
    b.advance(vec![], 0.01);
    assert_eq!(player(&b, a).attack.target, Some(other));
    unit(&mut b, original).modifiers.remove_source(StateId(999));
    b.advance(vec![], 0.01);
    assert_eq!(player(&b, a).attack.target, Some(other));
    unit(&mut b, other).dynamic.position = pt(200., 80.);
    b.advance(vec![], 0.01);
    assert_eq!(player(&b, a).attack.target, Some(original));
    b.active.remove(&original);
    b.advance(vec![], 0.01);
    assert_eq!(player(&b, a).attack.target, None);
}
#[test]
fn target_dead_or_not_selectable_is_skipped() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(70., 80.);
    unit(&mut b, enemy).dynamic.health = 0.;
    let dummy = add_target(&mut b, 80., 80., Team::B);
    b.active
        .get_mut(&dummy)
        .unwrap()
        .as_any_mut()
        .downcast_mut::<Dummy>()
        .unwrap()
        .selectable = false;
    b.advance(vec![], 0.01);
    assert_eq!(player(&b, a).attack.target, None);
}
#[test]
fn windup_then_new_projectile_activates_next_tick() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    b.advance(vec![], 0.24);
    assert_eq!(shots(&b, a), 0);
    b.advance(vec![], 0.01);
    assert_eq!(shots(&b, a), 1);
    let shot = b
        .pending
        .values()
        .find_map(|s| s.as_any().downcast_ref::<Projectile>())
        .unwrap();
    assert_eq!(shot.source, Some(a));
    assert_eq!(shot.damage, 10.);
    assert_eq!(shot.unit_radius, 0.);
}
#[test]
fn cycle_and_attack_speed_are_consistent_across_tick_rates() {
    for (hz, mult) in [(20, 1.0), (30, 1.0), (60, 1.0), (60, 1.4), (60, 2.0)] {
        let (mut b, a, enemy) = init();
        unit(&mut b, enemy).dynamic.position = pt(100., 80.);
        unit(&mut b, a)
            .modifiers
            .register(StateId(900), 1, Modifier::AttackSpeed(mult), false);
        unit(&mut b, enemy)
            .modifiers
            .register(StateId(901), 1, Modifier::BlockAttack, false);
        let dt = 1.0 / hz as f64;
        let mut emission = Vec::new();
        for t in 1..=(hz * 3) {
            b.advance(vec![], dt);
            if shots(&b, a) > 0 {
                emission.push(t as f64 * dt);
            }
        }
        assert!(emission.len() >= 2, "{hz} {mult}: {emission:?}");
        assert!(
            (emission[1] - emission[0] - (0.4 + 0.7 / mult)).abs() <= dt + 1e-8,
            "{hz} {mult}: {emission:?}"
        );
    }
}
#[test]
fn cooldown_continues_without_target_and_does_not_accumulate() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    b.advance(vec![], 0.25);
    assert_eq!(shots(&b, a), 1);
    unit(&mut b, enemy).dynamic.position = pt(180., 80.);
    b.advance(vec![], 1.5);
    assert!(matches!(player(&b, a).attack.phase, AttackPhase::Ready));
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    b.advance(vec![], 0.24);
    assert_eq!(shots(&b, a), 0);
    b.advance(vec![], 0.01);
    assert_eq!(shots(&b, a), 1);
}
#[test]
fn attack_speed_changes_preserve_progress() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    b.advance(vec![], 0.1);
    unit(&mut b, a)
        .modifiers
        .register(StateId(900), 1, Modifier::AttackSpeed(2.), false);
    b.advance(vec![], 0.074);
    assert_eq!(shots(&b, a), 0);
    b.advance(vec![], 0.001);
    assert_eq!(shots(&b, a), 1);
    b.advance(vec![], 0.2);
    unit(&mut b, a).modifiers.remove_source(StateId(900));
    b.advance(vec![], 0.449);
    assert_eq!(shots(&b, a), 0);
    b.advance(vec![], 0.001);
    assert_eq!(shots(&b, a), 0);
    b.advance(vec![], 0.25);
    assert_eq!(shots(&b, a), 0);
    b.advance(vec![], 0.2);
    assert_eq!(shots(&b, a), 1);
}
#[test]
fn control_cancels_windup_cooldown_runs_and_move_cast_blocks_are_distinct() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    b.advance(vec![], 0.1);
    unit(&mut b, a)
        .modifiers
        .register(StateId(900), 1, Modifier::BlockAttack, false);
    b.advance(vec![], 0.2);
    assert!(matches!(player(&b, a).attack.phase, AttackPhase::Ready));
    assert_eq!(shots(&b, a), 0);
    unit(&mut b, a).modifiers.remove_source(StateId(900));
    unit(&mut b, a)
        .modifiers
        .register(StateId(901), 1, Modifier::BlockMove, false);
    unit(&mut b, a)
        .modifiers
        .register(StateId(902), 1, Modifier::BlockCast, false);
    b.advance(vec![], 0.24);
    assert_eq!(shots(&b, a), 0);
    b.advance(vec![], 0.01);
    assert_eq!(shots(&b, a), 1);
    unit(&mut b, a)
        .modifiers
        .register(StateId(903), 1, Modifier::BlockAttack, false);
    b.advance(vec![], 1.0);
    assert!(matches!(player(&b, a).attack.phase, AttackPhase::Ready));
    unit(&mut b, a).modifiers.remove_source(StateId(903));
    b.advance(vec![], 0.24);
    assert_eq!(shots(&b, a), 0);
    b.advance(vec![], 0.01);
    assert_eq!(shots(&b, a), 1);
}
#[test]
fn attacking_and_casting_override_movement_facing() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 100.);
    b.advance(
        vec![Command {
            player: 1,
            target: pt(80., 80.),
        }],
        0.1,
    );
    assert!(player(&b, a).unit.dynamic.facing > 0.0);
    assert!(player(&b, a).data.movement.is_some());
    let id = player(&b, a)
        .data
        .deck
        .iter()
        .position(|c| c.kind == "test_keep")
        .unwrap();
    player_mut(&mut b, a).data.deck.swap(0, id);
    let card = player(&b, a).data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: pt(90., 80.),
        }],
        0.1,
    );
    assert!(matches!(player(&b, a).attack.phase, AttackPhase::Ready));
    assert!(player(&b, a).unit.dynamic.facing.abs() < 1e-9);
    assert_eq!(shots(&b, a), 0);
    assert!(player(&b, a).data.movement.is_some());
}
#[test]
fn cooldown_keeps_facing_target_then_movement_resumes_on_loss() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 100.);
    b.advance(
        vec![Command {
            player: 1,
            target: pt(50., 140.),
        }],
        0.25,
    );
    assert!(matches!(
        player(&b, a).attack.phase,
        AttackPhase::Cooldown { .. } | AttackPhase::FixedCooldown { .. }
    ));
    b.advance(vec![], 0.1);
    let p = player(&b, a);
    let delta = pt(100., 100.) - p.unit.dynamic.position;
    assert!((p.unit.dynamic.facing - delta.y.atan2(delta.x)).abs() < 1e-9);
    unit(&mut b, enemy).dynamic.position = pt(190., 80.);
    b.advance(vec![], 0.1);
    assert!((player(&b, a).unit.dynamic.facing - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
}
#[test]
fn moving_completes_attack_without_stopping_move() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    unit(&mut b, enemy)
        .modifiers
        .register(StateId(991), 1, Modifier::BlockAttack, false);
    b.advance(
        vec![Command {
            player: 1,
            target: pt(100., 80.),
        }],
        0.1,
    );
    let position = player(&b, a).unit.dynamic.position.x;
    b.advance(vec![], 0.15);
    assert_eq!(shots(&b, a), 1);
    assert!(player(&b, a).unit.dynamic.position.x > position);
    assert!(player(&b, a).data.movement.is_some());
}
#[test]
fn fired_projectile_does_not_hold_facing_after_target_leaves_range() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    unit(&mut b, enemy)
        .modifiers
        .register(StateId(991), 1, Modifier::BlockAttack, false);
    b.advance(vec![], 0.25);
    assert_eq!(shots(&b, a), 1);
    unit(&mut b, enemy).dynamic.position = pt(150., 80.);
    b.advance(
        vec![Command {
            player: 1,
            target: pt(50., 120.),
        }],
        0.01,
    );
    assert!((player(&b, a).unit.dynamic.facing - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    assert!(b.active.values().any(|s| s.as_any().is::<Projectile>()));
}
#[test]
fn configured_player_attack_emits_actual_43_damage() {
    for echo in [None, Some("cheap_spell_caster")] {
        assert_eq!(BattleConfig::default().player_attack_damage, 43.0);
        let mut cfg = test_config();
        cfg.player_attack_damage = BattleConfig::default().player_attack_damage;
        let mut b = Battle::new(cfg);
        let ids: Vec<_> = b.active.keys().copied().collect();
        let (a, enemy) = (ids[0], ids[1]);
        player_mut(&mut b, a).data.echo = echo.map(str::to_string);
        unit(&mut b, enemy).dynamic.position = pt(100., 80.);
        unit(&mut b, enemy)
            .modifiers
            .register(StateId(991), 1, Modifier::BlockAttack, false);
        b.advance(vec![], 0.25);
        assert_eq!(shots(&b, a), 1);
        b.advance(vec![], 0.3);
        assert_eq!(b.active[&enemy].unit().unwrap().dynamic.health, 57.);
        assert!(b
            .snapshot()
            .visual_effects
            .iter()
            .any(|e| e.kind == "damage" && e.amount == 43.0 && e.origin.x == 100.));
    }
}
#[test]
fn fired_projectile_survives_disarm_on_source() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    unit(&mut b, enemy)
        .modifiers
        .register(StateId(991), 1, Modifier::BlockAttack, false);
    b.advance(vec![], 0.25);
    assert_eq!(shots(&b, a), 1);
    unit(&mut b, a)
        .modifiers
        .register(StateId(992), 0, Modifier::BlockAttack, true);
    unit(&mut b, a)
        .modifiers
        .register(StateId(992), 1, Modifier::BlockCast, true);
    b.advance(vec![], 0.3);
    assert_eq!(b.active[&enemy].unit().unwrap().dynamic.health, 90.);
}
#[test]
fn generated_bullet_survives_later_source_death_and_target_invisibility() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    unit(&mut b, enemy)
        .modifiers
        .register(StateId(991), 1, Modifier::BlockAttack, false);
    b.advance(vec![], 0.25);
    assert_eq!(shots(&b, a), 1);
    player_mut(&mut b, a).dead = true;
    unit(&mut b, enemy)
        .modifiers
        .register(StateId(992), 1, Modifier::Invisible, false);
    b.advance(vec![], 0.3);
    assert_eq!(b.active[&enemy].unit().unwrap().dynamic.health, 90.);
}
#[test]
fn automatic_player_projectiles_cancel_via_existing_resolver() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    b.advance(vec![], 0.25);
    assert_eq!(shots(&b, a), 1);
    assert_eq!(shots(&b, enemy), 1);
    b.advance(vec![], 0.11);
    assert_eq!(b.active[&a].unit().unwrap().dynamic.health, 100.);
    assert_eq!(b.active[&enemy].unit().unwrap().dynamic.health, 100.);
    assert!(!b.active.values().any(|s| s.as_any().is::<Projectile>()));
}
#[test]
fn cast_does_not_pause_existing_cooldown() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    unit(&mut b, enemy)
        .modifiers
        .register(StateId(991), 1, Modifier::BlockAttack, false);
    b.advance(vec![], 0.25);
    assert_eq!(shots(&b, a), 1);
    let index = player(&b, a)
        .data
        .deck
        .iter()
        .position(|c| c.kind == "test_keep")
        .unwrap();
    player_mut(&mut b, a).data.deck.swap(0, index);
    let card = player(&b, a).data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: pt(90., 80.),
        }],
        0.5,
    );
    assert!(
        matches!(player(&b,a).attack.phase,AttackPhase::Cooldown{remaining} if (remaining-0.35).abs()<1e-9)
    );
    b.advance(vec![], 0.35);
    assert!(
        matches!(player(&b,a).attack.phase,AttackPhase::Windup{remaining,..} if (remaining-0.25).abs()<1e-9)
    );
}
#[test]
fn target_invisibility_cancels_windup_and_reacquires_from_start() {
    let (mut b, a, enemy) = init();
    unit(&mut b, enemy).dynamic.position = pt(100., 80.);
    b.advance(vec![], 0.2);
    unit(&mut b, enemy)
        .modifiers
        .register(StateId(999), 1, Modifier::Invisible, false);
    b.advance(vec![], 0.1);
    assert_eq!(shots(&b, a), 0);
    assert_eq!(player(&b, a).attack.target, None);
    unit(&mut b, enemy).modifiers.remove_source(StateId(999));
    b.advance(vec![], 0.24);
    assert_eq!(shots(&b, a), 0);
    b.advance(vec![], 0.01);
    assert_eq!(shots(&b, a), 1);
}
