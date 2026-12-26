use super::*;
use crate::attributes::Modifier;
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 40.), (2, 150.)] {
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
fn cast(b: &mut Battle) -> StateId {
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "exploding_rhino".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 5.;
    let card = p.data.deck[0].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: card,
            target: Point { x: 70., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
        if let Some(id) = b.active.iter().find_map(|(&id, s)| {
            s.effect_context()
                .is_some_and(|c| c.effect_id == "exploding_rhino")
                .then_some(id)
        }) {
            return id;
        }
    }
    panic!("rhino did not spawn")
}
#[test]
fn rhino_timeout_deals_one_self_hit_then_enters_normal_ai() {
    let mut b = setup();
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(9999), 0, Modifier::Invisible, false);
    let rhino = cast(&mut b);
    for _ in 0..370 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(b.active[&rhino].unit().unwrap().dynamic.health, 468.);
    let pos = b.active[&rhino].unit().unwrap().dynamic.position;
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.modifiers.remove_source(StateId(9999));
    enemy.dynamic.position = Point {
        x: pos.x + 24.,
        y: pos.y,
    };
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        if b.active[&StateId(2)].unit().unwrap().dynamic.health < hp {
            break;
        }
    }
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        126.
    );
    assert_eq!(b.active[&rhino].unit().unwrap().dynamic.health, 468.);
}
#[test]
fn rhino_contact_explosion_damages_self_once_and_stuns_enemy() {
    let mut b = setup();
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .dynamic
        .position
        .x = 130.;
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let rhino = cast(&mut b);
    let mut observed = None;
    for _ in 0..180 {
        b.advance(vec![], 1. / 60.);
        let hit = hp - b.active[&StateId(2)].unit().unwrap().dynamic.health;
        if hit > 0. {
            observed = Some(hit);
            break;
        }
    }
    let damage = observed.expect("charge should contact and explode");
    assert!((189. ..=416.).contains(&damage));
    assert_eq!(
        884. - b.active[&rhino].unit().unwrap().dynamic.health,
        damage
    );
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(b.active[&StateId(2)].unit().unwrap().effective().block_cast);
}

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
    fn apply_update(&mut self, _: Box<dyn std::any::Any + Send>) {}
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
#[test]
fn rhino_prioritizes_visible_enemy_wizard_over_nearer_summon() {
    let mut b = setup();
    let rhino = cast(&mut b);
    let pos = b.active[&rhino].unit().unwrap().dynamic.position;
    let dummy = Unit {
        base: crate::attributes::BaseAttributes {
            max_health: 1000.,
            move_speed: 0.,
            attack_speed: 0.,
            attack_damage: 0.,
            attack_range: 0.,
        },
        dynamic: UnitDynamic {
            position: Point {
                x: pos.x,
                y: pos.y + 20.,
            },
            facing: 0.,
            health: 1000.,
        },
        modifiers: crate::attributes::Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    };
    b.insert_initial(Box::new(Dummy(dummy)));
    for _ in 0..12 {
        b.advance(vec![], 1. / 60.);
    }
    let now = b.active[&rhino].unit().unwrap().dynamic.position;
    assert!(
        now.x > pos.x + 2.,
        "the closer summon must not displace wizard target priority"
    );
    assert!((now.y - pos.y).abs() < 0.2);
}
#[test]
fn rhino_does_not_explode_on_a_wizard_moving_out_of_contact() {
    let mut b = setup();
    let rhino = cast(&mut b);
    let pos = b.active[&rhino].unit().unwrap().dynamic.position;
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.dynamic.position = Point {
        x: pos.x + 15.5,
        y: pos.y,
    };
    enemy.base.move_speed = 100.;
    let hp = enemy.dynamic.health;
    b.advance_inputs(
        vec![Input::Move(Command {
            player: 2,
            target: Point { x: 190., y: pos.y },
        })],
        1. / 60.,
    );
    for _ in 0..4 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&StateId(2)].unit().unwrap().dynamic.health,
        hp,
        "moving-away target never contacted"
    );
    assert_eq!(b.active[&rhino].unit().unwrap().dynamic.health, 884.);
}

#[test]
fn rhino_normal_ai_keeps_wizard_priority_over_near_summon() {
    let mut b = setup();
    b.active
        .get_mut(&StateId(2))
        .unwrap()
        .unit_mut()
        .unwrap()
        .modifiers
        .register(StateId(9999), 0, Modifier::Invisible, false);
    let rhino = cast(&mut b);
    for _ in 0..370 {
        b.advance(vec![], 1. / 60.);
    }
    let pos = b.active[&rhino].unit().unwrap().dynamic.position;
    let enemy = b.active.get_mut(&StateId(2)).unwrap().unit_mut().unwrap();
    enemy.modifiers.remove_source(StateId(9999));
    enemy.dynamic.position = Point {
        x: pos.x + 45.,
        y: pos.y,
    };
    let dummy = Unit {
        base: crate::attributes::BaseAttributes {
            max_health: 1000.,
            move_speed: 0.,
            attack_speed: 0.,
            attack_damage: 0.,
            attack_range: 0.,
        },
        dynamic: UnitDynamic {
            position: Point {
                x: pos.x + 20.,
                y: pos.y,
            },
            facing: 0.,
            health: 1000.,
        },
        modifiers: crate::attributes::Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    };
    let target = b.insert_initial(Box::new(Dummy(dummy)));
    for _ in 0..90 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        b.active[&target].unit().unwrap().dynamic.health,
        1000.,
        "nearer in-range summon must not replace a visible wizard target"
    );
}

#[test]
fn rhino_navigation_prioritizes_wizard_but_explodes_on_intervening_enemy() {
    let mut b = setup();
    let rhino = cast(&mut b);
    let pos = b.active[&rhino].unit().unwrap().dynamic.position;
    let dummy = Unit {
        base: crate::attributes::BaseAttributes {
            max_health: 1000.,
            move_speed: 0.,
            attack_speed: 0.,
            attack_damage: 0.,
            attack_range: 0.,
        },
        dynamic: UnitDynamic {
            position: Point {
                x: pos.x + 20.,
                y: pos.y,
            },
            facing: 0.,
            health: 1000.,
        },
        modifiers: crate::attributes::Modifiers::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    };
    let target = b.insert_initial(Box::new(Dummy(dummy)));
    for _ in 0..40 {
        b.advance(vec![], 1. / 60.);
        if b.active[&target].unit().unwrap().dynamic.health < 1000. {
            break;
        }
    }
    let dealt = 1000. - b.active[&target].unit().unwrap().dynamic.health;
    assert!(
        dealt >= 189.,
        "collision with the intervening enemy must trigger explosion"
    );
    assert_eq!(
        884. - b.active[&rhino].unit().unwrap().dynamic.health,
        dealt
    );
}
