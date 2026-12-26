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
use std::time::Instant;
fn stats(name: &str, mut v: Vec<f64>) {
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    println!(
        "{name},{n},{:.6},{:.6},{:.6},{:.6},{:.6}",
        v.iter().sum::<f64>() / n as f64,
        v[n / 2],
        v[n * 95 / 100],
        v[n * 99 / 100],
        v[n - 1]
    );
}
fn main() {
    let b = battle::Battle::new(battle::BattleConfig::default());
    let (mut a, mut c, mut s) = (vec![], vec![], vec![]);
    let mut bytes = 0;
    for _ in 0..10000 {
        let t = Instant::now();
        let snap = b.snapshot();
        a.push(t.elapsed().as_secs_f64() * 1e6);
        let t = Instant::now();
        let own = snap.for_player(1);
        c.push(t.elapsed().as_secs_f64() * 1e6);
        let t = Instant::now();
        let msg = serde_json::to_string(&own).unwrap();
        s.push(t.elapsed().as_secs_f64() * 1e6);
        bytes = msg.len();
        std::hint::black_box(msg);
    }
    println!("bytes,{bytes}");
    stats("construct_us", a);
    stats("clone_filter_us", c);
    stats("json_us", s);
}
