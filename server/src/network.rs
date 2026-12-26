//! Bounded command admission and per-connection snapshot flow control.
use crate::battle::Input;
use serde::Deserialize;
use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkConfig {
    pub per_player_queue: usize,
    pub total_queue: usize,
    pub snapshot_window: usize,
    pub ack_timeout_ms: u64,
}
impl NetworkConfig {
    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        let path = std::env::var_os("CG_NETWORK_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let p = PathBuf::from("server/config/network.json");
                if p.exists() {
                    p
                } else if PathBuf::from("config/network.json").exists() {
                    "config/network.json".into()
                } else {
                    std::env::current_exe()
                        .ok()
                        .and_then(|p| p.parent().map(|p| p.join("config/network.json")))
                        .unwrap_or_else(|| "config/network.json".into())
                }
            });
        let c: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        if c.per_player_queue == 0
            || c.total_queue < c.per_player_queue.saturating_mul(2)
            || c.snapshot_window < 2
            || c.snapshot_window > 4096
            || c.ack_timeout_ms < 100
        {
            return Err("invalid network configuration".into());
        }
        Ok(c)
    }
}
pub struct Item {
    pub input: Input,
    pub at: Instant,
}
#[derive(Default)]
pub struct Commands {
    pub entries: VecDeque<(usize, Item)>,
    pub per_player: [usize; 4],
    pub peak: usize,
    pub rejected: u64,
    pub disconnects: u64,
    pub processed: u64,
    pub wait_sum_ms: f64,
    pub wait_max_ms: f64,
}
impl Commands {
    pub fn push(&mut self, slot: usize, input: Input, c: &NetworkConfig) -> bool {
        if slot >= self.per_player.len()
            || self.per_player[slot] >= c.per_player_queue
            || self.entries.len() >= c.total_queue
        {
            self.rejected += 1;
            self.disconnects += 1;
            return false;
        }
        self.entries.push_back((
            slot,
            Item {
                input,
                at: Instant::now(),
            },
        ));
        self.per_player[slot] += 1;
        self.peak = self.peak.max(self.entries.len());
        true
    }
    pub fn take(&mut self) -> Vec<Input> {
        let now = Instant::now();
        let entries = std::mem::take(&mut self.entries);
        self.per_player = [0; 4];
        self.processed += entries.len() as u64;
        entries
            .into_iter()
            .map(|(_, item)| {
                let ms = now.duration_since(item.at).as_secs_f64() * 1000.;
                self.wait_sum_ms += ms;
                self.wait_max_ms = self.wait_max_ms.max(ms);
                item.input
            })
            .collect()
    }
}
#[derive(Default)]
pub struct AckWindow {
    pub pending: VecDeque<(u64, String, Instant)>,
    pub next: u64,
    pub last_ack: Option<u64>,
    pub peak: usize,
    pub sent: u64,
    pub acked: u64,
    pub ack_ms_sum: f64,
    pub ack_ms_max: f64,
}

/// One outstanding WebSocket control ping per connection; no battle state.
#[derive(Default)]
pub struct RttProbe {
    next: u64,
    pending: Option<(u64, Instant)>,
    pub samples: u64,
    pub sum_ms: f64,
    pub max_ms: f64,
    pub jitter_sum_ms: f64,
    pub jitter_samples: u64,
    previous_ms: Option<f64>,
}
impl RttProbe {
    pub fn start(&mut self, now: Instant, timeout: Duration) -> Option<[u8; 8]> {
        if self
            .pending
            .is_some_and(|(_, at)| now.duration_since(at) < timeout)
        {
            return None;
        }
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        self.pending = Some((id, now));
        Some(id.to_be_bytes())
    }
    pub fn pong(&mut self, payload: &[u8], now: Instant) -> bool {
        let Some((id, sent)) = self.pending else {
            return false;
        };
        if payload != id.to_be_bytes() {
            return false;
        }
        self.pending = None;
        let ms = now.duration_since(sent).as_secs_f64() * 1000.;
        self.samples += 1;
        self.sum_ms += ms;
        self.max_ms = self.max_ms.max(ms);
        if let Some(previous) = self.previous_ms {
            self.jitter_sum_ms += (ms - previous).abs();
            self.jitter_samples += 1;
        }
        self.previous_ms = Some(ms);
        true
    }
}
impl AckWindow {
    pub fn record(&mut self) -> (u64, String) {
        let seq = self.next;
        self.next = self
            .next
            .checked_add(1)
            .expect("snapshot sequence exhausted");
        let token = format!(
            "{:016x}{:016x}",
            rand::random::<u64>(),
            rand::random::<u64>()
        );
        self.pending.push_back((seq, token.clone(), Instant::now()));
        self.peak = self.peak.max(self.pending.len());
        (seq, token)
    }
    pub fn ack(&mut self, seq: u64, token: &str) -> bool {
        if self.last_ack.is_some_and(|last| seq <= last)
            || !self
                .pending
                .iter()
                .any(|(sent, key, _)| *sent == seq && key == token)
        {
            return false;
        }
        let now = Instant::now();
        while self.pending.front().is_some_and(|(n, _, _)| *n <= seq) {
            let (_, _, at) = self.pending.pop_front().unwrap();
            let ms = now.duration_since(at).as_secs_f64() * 1000.;
            self.ack_ms_sum += ms;
            self.ack_ms_max = self.ack_ms_max.max(ms);
            self.acked += 1;
        }
        self.last_ack = Some(seq);
        true
    }
    pub fn stalled(&self, timeout: Duration) -> bool {
        self.pending
            .front()
            .is_some_and(|(_, _, at)| at.elapsed() >= timeout)
    }
}
#[cfg(test)]
#[path = "network/tests/tests.rs"]
mod tests;
