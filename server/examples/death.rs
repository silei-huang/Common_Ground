#![allow(dead_code)]
#[path = "../src/attack.rs"]
mod attack;
#[path = "../src/attributes.rs"]
mod attributes;
#[path = "../src/auto_target.rs"]
mod auto_target;
#[path = "../src/battle.rs"]
mod battle;
#[path = "../src/cards/mod.rs"]
mod cards;
#[path = "../src/collision.rs"]
mod collision;
#[path = "../src/geometry.rs"]
mod geometry;
#[path = "../src/movement.rs"]
mod movement;
#[path = "../src/player.rs"]
mod player;
#[path = "../src/projectile.rs"]
mod projectile;
#[path = "../src/targeting.rs"]
mod targeting;
use battle::{
    Battle, BattleConfig, BattleView, Command, Grade, Modification, Outcome, State, StateId,
    TargetOperation, Team,
};
use geometry::Point;
use std::any::Any;
struct Hit;
impl State for Hit {
    fn grade(&self) -> Grade {
        Grade(3)
    }
    fn step(&self, _: StateId, view: &BattleView<'_>) -> Outcome {
        let target = view
            .iter()
            .find(|(_, s)| s.unit().is_some_and(|u| u.team == Team::A))
            .unwrap()
            .0;
        Outcome {
            operations: vec![TargetOperation {
                target,
                operation: Modification::Damage {
                    amount: 1000.,
                    source: None,
                },
            }],
            finish: true,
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
fn main() {
    let mut b = Battle::new(BattleConfig::default());
    b.insert_initial(Box::new(Hit));
    b.advance(
        vec![Command {
            player: 1,
            target: Point { x: 90., y: 80. },
        }],
        1. / 60.,
    );
    let first = serde_json::to_value(b.snapshot().for_player(1)).unwrap();
    for _ in 0..120 {
        b.advance(vec![], 1. / 60.);
    }
    let last = serde_json::to_value(b.snapshot().for_player(1)).unwrap();
    println!("{{\"initial_health\":{},\"initial_cards\":{},\"final_health\":{},\"final_cards\":{},\"tick_elapsed\":120,\"target\":{}}}",first["players"][0]["health"],first["private"]["move_cards"],last["players"][0]["health"],last["private"]["move_cards"],last["players"][0]["target"]);
}
