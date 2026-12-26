use super::*;
use std::any::Any;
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
fn setup() -> Battle {
    let mut cfg = BattleConfig::default();
    cfg.player_attack_range = 0.;
    cfg.mana_initial = 30.;
    cfg.mana_max = 30.;
    let mut b = Battle::new(cfg);
    for (id, x) in [(1, 30.), (2, 100.)] {
        let p = b
            .active
            .get_mut(&StateId(id))
            .unwrap()
            .as_any_mut()
            .downcast_mut::<PlayerState>()
            .unwrap();
        p.unit.dynamic.position = Point { x, y: 80. };
        p.target = p.unit.dynamic.position;
    }
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.deck[0].kind = "charging_pig".into();
    p.data.deck[0].level = 18;
    p.data.deck[0].cost = 4.;
    b
}

fn source_move(b: &mut Battle, source: MoveSource, target: Point) {
    b.advance_inputs(
        vec![Input::MoveWithSource {
            command: Command { player: 1, target },
            source,
        }],
        1. / 60.,
    );
}
fn charging(b: &Battle) -> bool {
    b.snapshot()
        .area_visuals
        .iter()
        .any(|a| a.visual == "boar_charge")
}

#[test]
fn boar_card_aim_changes_direction_without_spending_or_interrupting() {
    let mut b = setup();
    cast(&mut b);
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    let moves = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap()
        .data
        .move_cards;
    let origin = b.active[&StateId(1)].unit().unwrap().dynamic.position;
    source_move(
        &mut b,
        MoveSource::CardAim,
        Point {
            x: origin.x,
            y: 140.,
        },
    );
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(charging(&b));
    assert_eq!(
        b.active[&StateId(1)].unit().unwrap().dynamic.position,
        origin
    );
    assert_eq!(
        b.active[&StateId(1)]
            .as_any()
            .downcast_ref::<PlayerState>()
            .unwrap()
            .data
            .move_cards,
        moves
    );
    let a = b
        .snapshot()
        .area_visuals
        .into_iter()
        .find(|a| a.visual == "boar_charge")
        .unwrap();
    assert!((a.source.unwrap().x - a.center.x).abs() < 1e-8);
    source_move(
        &mut b,
        MoveSource::CardDrag,
        Point {
            x: origin.x,
            y: 140.,
        },
    );
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    assert!(charging(&b), "movement-card drag must not submit the rush");
}

#[test]
fn boar_card_aim_without_a_move_card_is_rejected() {
    let mut b = setup();
    cast(&mut b);
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    b.active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap()
        .data
        .move_cards = 0;
    source_move(&mut b, MoveSource::CardAim, Point { x: 30., y: 140. });
    let a = b
        .snapshot()
        .area_visuals
        .into_iter()
        .find(|a| a.visual == "boar_charge")
        .unwrap();
    assert!((a.source.unwrap().y - a.center.y).abs() < 1e-8);
}

#[test]
fn boar_ground_click_submits_and_uses_post_teleport_position() {
    let mut b = setup();
    let p = b
        .active
        .get_mut(&StateId(1))
        .unwrap()
        .as_any_mut()
        .downcast_mut::<PlayerState>()
        .unwrap();
    p.data.echo = Some("teleporter".into());
    p.data.teleporter_next_apparition = true;
    cast(&mut b);
    for _ in 0..10 {
        b.advance(vec![], 1. / 60.);
    }
    source_move(&mut b, MoveSource::GroundClick, Point { x: 60., y: 80. });
    let mut launch = None;
    for _ in 0..12 {
        b.advance(vec![], 1. / 60.);
        if let Some(p) = b.active.values().find_map(|s| {
            s.moving_visual()
                .and_then(|(p, _, kind)| (kind == "boar_rush").then_some(p))
        }) {
            launch = Some(p);
            break;
        }
    }
    assert!(
        launch.expect("ground click should submit the rush").x >= 60. - 1e-8,
        "rush must start at the committed teleport position"
    );
    assert!(!charging(&b));
}
fn cast(b: &mut Battle) -> u64 {
    let p = b.active[&StateId(1)]
        .as_any()
        .downcast_ref::<PlayerState>()
        .unwrap();
    let id = p.data.deck[0].id;
    let next = p.data.deck[1].id;
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: id,
            target: Point { x: 190., y: 80. },
        }],
        1. / 60.,
    );
    next
}
#[test]
fn boar_full_charge_hits_two_ground_targets_once_and_pushes() {
    let mut b = setup();
    let u = Unit {
        base: crate::attributes::BaseAttributes {
            max_health: 2000.,
            move_speed: 0.,
            attack_speed: 1.,
            attack_damage: 0.,
            attack_range: 0.,
        },
        dynamic: UnitDynamic {
            position: Point { x: 145., y: 80. },
            facing: 0.,
            health: 2000.,
        },
        modifiers: Default::default(),
        team: Team::B,
        kind: UnitKind::Animal,
        height: Height::Ground,
        hit_radius: 5.,
    };
    let target = b.enqueue(Box::new(Dummy(u)));
    for _ in 0..3 {
        b.advance(vec![], 1. / 60.);
    }
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    cast(&mut b);
    for _ in 0..190 {
        b.advance(vec![], 1. / 60.);
    }
    assert_eq!(
        hp - b.active[&StateId(2)].unit().unwrap().dynamic.health,
        624.
    );
    assert_eq!(
        2000. - b.active[&target].unit().unwrap().dynamic.health,
        468.
    );
    assert!(b.active[&target].unit().unwrap().dynamic.position.x > 145.);
}
#[test]
fn boar_other_accepted_spell_submits_charge_early() {
    let mut b = setup();
    let hp = b.active[&StateId(2)].unit().unwrap().dynamic.health;
    let next = cast(&mut b);
    for _ in 0..18 {
        b.advance(vec![], 1. / 60.);
    }
    b.advance_inputs(
        vec![Input::Cast {
            player: 1,
            card_id: next,
            target: Point { x: 30., y: 80. },
        }],
        1. / 60.,
    );
    for _ in 0..70 {
        b.advance(vec![], 1. / 60.);
    }
    let damage = hp - b.active[&StateId(2)].unit().unwrap().dynamic.health;
    assert!(
        (208. ..624.).contains(&damage),
        "early rush should deal partial charged damage, got {damage}"
    );
}
