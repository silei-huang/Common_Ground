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
use battle::{Battle, BattleConfig, Command};
use geometry::Point;
fn main() {
    let c = BattleConfig::default();
    for hz in [20, 30, 60] {
        let mut p = player::PlayerData::new(&c, 1);
        p.mana = 0.;
        for i in 0..(hz * 24 / 5) {
            p.update_resources(1. / hz as f64, i as f64 / hz as f64, 1., &c);
        }
        let mana = p.mana;
        let accepted = p.spend_mana(2., &c);
        p.update_resources(1. / hz as f64, 4.8, 1., &c);
        let next = p.spend_mana(2., &c);
        println!("{{\"case\":\"mana\",\"hz\":{hz},\"value\":{mana:.17},\"accepted\":{accepted},\"next_tick\":{next}}}");
    }
    for hz in [20, 30, 60] {
        let mut b = Battle::new(c.clone());
        let mut times = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut command = Some(vec![
            Command {
                player: 1,
                target: Point { x: 75., y: 80. },
            },
            Command {
                player: 2,
                target: Point { x: 125., y: 80. },
            },
        ]);
        for i in 0..(hz * 180) {
            b.advance(command.take().unwrap_or_default(), 1. / hz as f64);
            let s = serde_json::to_value(b.snapshot()).unwrap();
            let mut any = false;
            for shot in s["projectiles"].as_array().unwrap() {
                let id = shot["id"].as_u64().unwrap();
                if seen.insert(id) {
                    any = true;
                }
            }
            if any {
                times.push(i);
            }
        }
        eprintln!(
            "end hz={} snapshot={}",
            hz,
            serde_json::to_string(&b.snapshot()).unwrap()
        );
        let intervals: Vec<_> = times
            .windows(2)
            .map(|p| (p[1] - p[0]) as f64 / hz as f64)
            .collect();
        let mean = intervals.iter().sum::<f64>() / intervals.len().max(1) as f64;
        println!("{{\"case\":\"attacks\",\"hz\":{hz},\"duration_simulated_seconds\":180,\"shots_observed\":{},\"interval_mean\":{},\"first_tick\":{},\"last_tick\":{}}}",times.len(),mean,times.first().copied().unwrap_or(0),times.last().copied().unwrap_or(0));
    }
}
