use super::*;
use crate::attributes::Modifier;
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 70.)] {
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
fn cast(b: &mut Battle) {
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "attack_adding_cone".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 3.;
    let id = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 130., y: 80. },
        }],
        1. / 60.,
    );
}
#[test]
fn heat_deals_ten_ticks_then_gives_primary_attack_bonus() {
    let mut b = setup();
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b);
    for _ in 0..315 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        280.
    );
    let source = b.active[&StateId(1)].unit().unwrap();
    assert_eq!(source.effective().primary_attack_bonus, 32.);
    assert!(!source.effective().cold_immune);
    assert!(!source.effective().block_attack);
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .base
        .attack_range = 200.;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < hp {
            break;
        }
    }
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        75.
    );
}
#[test]
fn heat_immune_to_cold_but_not_other_controls_and_interruption_grants_full_bonus() {
    let mut b = setup();
    let u = b.active.get_mut(&StateId(1)).unwrap().unit_mut().unwrap();
    u.modifiers
        .register(StateId(9001), 0, Modifier::MoveSpeed(0.5), true);
    u.modifiers
        .register(StateId(9002), 0, Modifier::FrozenMove, true);
    cast(&mut b);
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let source = b.active[&StateId(1)].unit().unwrap();
    assert!(source.effective().cold_immune);
    assert_eq!(source.effective().move_speed_multiplier, 1.);
    assert!(!source.effective().block_move);
    b.insert_initial(Box::new(crate::cards::freezing_zone::IceStun::new(
        StateId(1),
        2.,
    )));
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(!b.active[&StateId(1)].unit().unwrap().effective().block_cast);
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(9003), 0, Modifier::BlockCast, true);
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let effective = b.active[&StateId(1)].unit().unwrap().effective();
    assert!(effective.block_cast);
    assert!(!effective.cold_immune);
    assert_eq!(effective.primary_attack_bonus, 32.);
}

#[test]
fn primary_attack_bonus_is_evaluated_when_projectile_hits() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 200.;
    cfg.player_attack_period = 100.;
    cfg.test_projectile_speed = 10.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 60.)] {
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
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .base
        .attack_range = 0.;
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(9900), 0, Modifier::PrimaryAttackBonus(32.), false);
    let hp = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
    let mut shot_seen = false;
    for _ in 0..120 {
        battle.advance(vec![], 1. / 60.);
        if battle.active.values().any(|s| {
            s.moving_visual()
                .is_some_and(|(_, _, v)| v == "normal_blue")
        }) {
            shot_seen = true;
            break;
        }
    }
    assert!(shot_seen);
    battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .remove_source(StateId(9900));
    for _ in 0..240 {
        battle.advance(vec![], 1. / 60.);
        if battle.active[&StateId(2)].unit().unwrap().dynamic.health < hp {
            break;
        }
    }
    assert_eq!(
        hp - battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        43.
    );
}

#[test]
fn primary_bonus_applies_to_normal_attack_striker_first_hit_but_not_ricochet() {
    for bounced in [false, true] {
        let mut battle = setup();
        battle
            .active
            .get_mut(&StateId(1))
            .unwrap()
            .unit_mut()
            .unwrap()
            .modifiers
            .register(StateId(9900), 0, Modifier::PrimaryAttackBonus(32.), false);
        let hp = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
        battle.insert_initial(Box::new(crate::cards::normal_attack_striker::Shot {
            position: Point { x: 40., y: 80. },
            target: StateId(2),
            source: StateId(1),
            team: Team::A,
            damage: 100.,
            speed: 300.,
            bounce_speed: 300.,
            bounce_range: 50.,
            remaining: 5.,
            bounced,
            seed: 0,
        }));
        for _ in 0..20 {
            battle.advance(vec![], 1. / 60.);
        }
        let actual = hp - battle.active[&StateId(2)].unit().unwrap().dynamic.health;
        assert_eq!(actual, if bounced { 100. } else { 132. });
    }
}

#[test]
fn casting_another_card_interrupts_heat_without_suppressing_new_cast() {
    let mut b = setup();
    cast(&mut b);
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
    }
    let before = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let player = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    player.data.deck[0].kind = "test_instant".into();
    player.data.deck[0].cost = 2.;
    let id = player.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 100., y: 80. },
        }],
        1. / 60.,
    );
    assert!(b.events.iter().any(|e|matches!(&e.event,crate::cards::CardEvent::PlayerCardAccepted(ctx,_) if ctx.instance_id==Some(id))));
    for _ in 0..100 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&StateId(2)].unit().unwrap().dynamic.health, before);
    assert_eq!(
        b.active[&StateId(1)]
            .unit()
            .unwrap()
            .effective()
            .primary_attack_bonus,
        32.
    );
}

#[test]
fn simultaneous_channel_and_freeze_use_grade_snapshot_immunity() {
    for freeze_first in [true, false] {
        let mut b = setup();
        if freeze_first {
            b.insert_initial(Box::new(crate::cards::freezing_zone::IceStun::new(
                StateId(1),
                2.,
            )));
        }
        cast(&mut b);
        if !freeze_first {
            b.insert_initial(Box::new(crate::cards::freezing_zone::IceStun::new(
                StateId(1),
                2.,
            )));
        }
        for _ in 0..6 {
            b.advance(vec![], 1. / 60.);
        }
        let e = b.active[&StateId(1)].unit().unwrap().effective();
        assert!(e.cold_immune, "freeze_first={freeze_first}");
        assert!(
            !e.block_cast && !e.block_move,
            "freeze_first={freeze_first}"
        );
    }
}

#[test]
fn primary_attack_bonus_does_not_leak_into_crystal_projectiles() {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 200.;
    cfg.player_attack_period = 100.;
    let mut battle = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 70.)] {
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
        .active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .base
        .attack_range = 0.;
    let player = battle
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .unit_mut()
        .unwrap();
    player
        .modifiers
        .register(StateId(9900), 0, Modifier::PrimaryAttackBonus(32.), false);
    player
        .modifiers
        .crystal_groups
        .push(crate::cards::crystal_ball::CrystalGroup {
            level: 1,
            base_multiplier: 1.,
            multiplier_per_level: 0.,
            speed: 300.,
            count: 2,
            throw_lock: 0.1,
            damage_scale: 1.,
        });
    let hp = battle.active[&StateId(2)].unit().unwrap().dynamic.health;
    for _ in 0..120 {
        battle.advance(vec![], 1. / 60.);
        if battle.active[&StateId(2)].unit().unwrap().dynamic.health < hp {
            break;
        }
    }
    assert_eq!(
        hp - battle.active[&StateId(2)].unit().unwrap().dynamic.health,
        86.
    );
}

#[test]
fn heat_area_carries_effective_authoritative_half_angle() {
    let mut b = setup();
    b.config
        .card_definitions
        .get_mut("attack_adding_cone")
        .unwrap()
        .parameters
        .insert("half_angle".into(), 0.6);
    cast(&mut b);
    for _ in 0..5 {
        b.advance(vec![], 1. / 60.);
    }
    let area = b
        .snapshot()
        .area_visuals
        .into_iter()
        .find(|a| a.visual == "heat_channel")
        .unwrap();
    assert_eq!(area.half_angle, Some(0.6));
}
