use super::*;
use crate::{
    battle::{Command, Input},
    geometry::Point,
};
fn input(player: usize) -> Input {
    Input::Move(Command {
        player,
        target: Point { x: 1., y: 1. },
    })
}
#[test]
fn rtt_probe_rejects_mismatched_and_duplicate_pongs() {
    let now = Instant::now();
    let mut p = RttProbe::default();
    let id = p.start(now, Duration::from_secs(15)).unwrap();
    assert!(p.start(now, Duration::from_secs(15)).is_none());
    assert!(!p.pong(&[0; 7], now));
    assert!(p.pong(&id, now + Duration::from_millis(20)));
    assert!(!p.pong(&id, now));
    let next = p.start(now, Duration::from_secs(15)).unwrap();
    assert!(p.pong(&next, now + Duration::from_millis(30)));
    assert_eq!(p.samples, 2);
    assert!((p.jitter_sum_ms - 10.).abs() < 0.001);
    let old = p.start(now, Duration::from_secs(1)).unwrap();
    let replacement = p
        .start(now + Duration::from_secs(2), Duration::from_secs(1))
        .unwrap();
    assert!(!p.pong(&old, now + Duration::from_secs(2)));
    assert!(p.pong(&replacement, now + Duration::from_secs(2)));
}
#[test]
fn bounded_fair_and_fifo() {
    let c = NetworkConfig {
        per_player_queue: 2,
        total_queue: 4,
        snapshot_window: 8,
        ack_timeout_ms: 1000,
    };
    let mut q = Commands::default();
    assert!(q.push(0, input(1), &c));
    assert!(q.push(0, input(1), &c));
    assert!(!q.push(0, input(1), &c));
    assert!(q.push(1, input(2), &c));
    let v = q.take();
    assert_eq!(v.len(), 3);
    assert!(matches!(&v[0],Input::Move(c) if c.player==1));
    assert!(matches!(&v[2],Input::Move(c) if c.player==2));
    assert_eq!(q.per_player, [0, 0, 0, 0]);
}
#[test]
fn ack_only_sent_and_cumulative() {
    let mut w = AckWindow::default();
    let (_, first) = w.record();
    let (_, second) = w.record();
    assert!(!w.ack(2, "forged"));
    assert!(!w.ack(1, "forged"));
    assert_eq!(w.pending.len(), 2);
    assert!(w.ack(1, &second));
    assert_eq!(w.pending.len(), 0);
    assert!(!w.ack(1, &second));
    assert!(!w.ack(0, &first));
}

#[test]
fn ack_timeout_boundary_without_wall_clock_wait() {
    let timeout = Duration::from_secs(15);
    let mut w = AckWindow::default();
    assert!(!w.stalled(timeout));
    w.record();
    w.pending.front_mut().unwrap().2 = Instant::now() - Duration::from_secs(14);
    assert!(!w.stalled(timeout));
    w.pending.front_mut().unwrap().2 = Instant::now() - timeout;
    assert!(w.stalled(timeout));
    let (seq, token, _) = w.pending.front().unwrap().clone();
    assert!(w.ack(seq, &token));
    assert!(!w.stalled(timeout));
}
