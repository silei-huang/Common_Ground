//! Internal multi-battle lifecycle. This module is not an authenticated network API.
use crate::{
    battle::{Battle, BattleConfig, Input, PlayerLoadout, Snapshot},
    network::{Commands, NetworkConfig},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    sync::{watch, Notify},
    task::JoinHandle,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Waiting,
    Running,
    Finished,
    Released,
}
struct Status {
    phase: Phase,
    connected: Vec<bool>,
    left: Vec<bool>,
    created: Instant,
    finished: Option<Instant>,
    all_disconnected_since: Option<Instant>,
    tickets: Option<Vec<Ticket>>,
    resume: Vec<Option<Resume>>,
}
struct Resume {
    hash: [u8; 32],
    disconnected: Option<Instant>,
}
struct Ticket {
    secret: Option<String>,
    hash: [u8; 32],
    expires: Instant,
}
pub struct Instance {
    status: Arc<Mutex<Status>>,
    queue: Arc<Mutex<Commands>>,
    network: NetworkConfig,
    start: Arc<Notify>,
    snapshots: watch::Receiver<Snapshot>,
    task: Mutex<Option<JoinHandle<()>>>,
}
impl Instance {
    pub fn phase(&self) -> Phase {
        self.status.lock().unwrap().phase
    }
    pub(crate) fn connection_status(&self) -> Vec<bool> {
        let status = self.status.lock().unwrap();
        status.connected.clone()
    }
    pub(crate) fn disconnect(&self, slot: usize) {
        let mut status = self.status.lock().unwrap();
        if slot < status.connected.len() {
            status.connected[slot] = false;
            if let Some(resume) = status.resume[slot].as_mut() {
                resume.disconnected = Some(Instant::now());
            }
            if status.phase == Phase::Running && status.connected.iter().all(|connected| !connected)
            {
                status
                    .all_disconnected_since
                    .get_or_insert_with(Instant::now);
            }
        }
    }
    pub(crate) fn leave(&self, slot: usize) {
        let mut status = self.status.lock().unwrap();
        if slot < status.connected.len() {
            status.left[slot] = true;
            status.resume[slot] = None;
        }
    }
    fn new_resume() -> (String, Resume) {
        let secret = format!(
            "{:016x}{:016x}{:016x}{:016x}",
            rand::random::<u64>(),
            rand::random::<u64>(),
            rand::random::<u64>(),
            rand::random::<u64>()
        );
        let hash = Self::resume_digest(&secret);
        (
            secret,
            Resume {
                hash,
                disconnected: None,
            },
        )
    }
    fn resume_digest(secret: &str) -> [u8; 32] {
        let mut digest = Sha256::new();
        digest.update(b"CommonGround\0battle-resume\0v1\0");
        digest.update(secret.as_bytes());
        digest.finalize().into()
    }
    /// Only called after redeeming a one-use ticket. The credential is scoped to
    /// this instance and slot and is never a replacement for the initial ticket.
    pub(crate) fn issue_resume(&self, slot: usize) -> Result<String, &'static str> {
        let mut status = self.status.lock().unwrap();
        if slot >= status.connected.len()
            || !status.connected[slot]
            || status.resume[slot].is_some()
        {
            return Err("invalid_session");
        }
        let (secret, resume) = Self::new_resume();
        status.resume[slot] = Some(resume);
        Ok(secret)
    }
    /// A successful resume rotates the token; a still-connected slot cannot be
    /// taken over. Credentials remain valid while the instance exists.
    pub(crate) fn redeem_resume(&self, slot: usize, token: &str) -> Result<String, &'static str> {
        if token.len() != 64 {
            return Err("invalid_session");
        }
        let digest = Self::resume_digest(token);
        let mut status = self.status.lock().unwrap();
        if slot >= status.connected.len() {
            return Err("invalid_session");
        }
        if status.phase == Phase::Released || status.connected[slot] {
            return Err("invalid_session");
        }
        let resume = status.resume[slot].as_ref().ok_or("invalid_session")?;
        if resume.disconnected.is_none()
            || digest
                .iter()
                .zip(resume.hash.iter())
                .fold(0u8, |v, (a, b)| v | (a ^ b))
                != 0
        {
            return Err("invalid_session");
        }
        let (secret, next) = Self::new_resume();
        status.resume[slot] = Some(next);
        status.connected[slot] = true;
        status.all_disconnected_since = None;
        if status.phase == Phase::Waiting && status.connected.iter().all(|x| *x) {
            status.phase = Phase::Running;
            self.start.notify_one();
        }
        Ok(secret)
    }
    /// Internal only. Return existing unconsumed tickets on repeated issuance.
    /// Transporting these to the correct players requires the future admission layer.
    pub(crate) fn issue_tickets(&self, ttl: Duration) -> Result<[Option<String>; 2], &'static str> {
        if self.status.lock().unwrap().connected.len() != 2 {
            return Err("invalid_mode");
        }
        self.issue_ticket_vector(ttl)?
            .try_into()
            .map_err(|_| "invalid_mode")
    }
    pub(crate) fn issue_duo_tickets(
        &self,
        ttl: Duration,
    ) -> Result<[Option<String>; 4], &'static str> {
        if self.status.lock().unwrap().connected.len() != 4 {
            return Err("invalid_mode");
        }
        self.issue_ticket_vector(ttl)?
            .try_into()
            .map_err(|_| "invalid_mode")
    }
    fn issue_ticket_vector(&self, ttl: Duration) -> Result<Vec<Option<String>>, &'static str> {
        if ttl.is_zero() || ttl > Duration::from_secs(300) {
            return Err("invalid_ticket_lifetime");
        }
        let mut status = self.status.lock().unwrap();
        if status.phase == Phase::Released
            || (status.phase != Phase::Waiting && status.tickets.is_none())
        {
            return Err("invalid_phase");
        }
        let slots = status.connected.len();
        let tickets = status.tickets.get_or_insert_with(|| {
            (0..slots)
                .map(|_| {
                    let secret = format!(
                        "{:016x}{:016x}{:016x}{:016x}",
                        rand::random::<u64>(),
                        rand::random::<u64>(),
                        rand::random::<u64>(),
                        rand::random::<u64>()
                    );
                    Ticket {
                        hash: Sha256::digest(secret.as_bytes()).into(),
                        secret: Some(secret),
                        expires: Instant::now() + ttl,
                    }
                })
                .collect()
        });
        Ok(tickets.iter().map(|ticket| ticket.secret.clone()).collect())
    }
    pub(crate) fn redeem_ticket(&self, slot: usize, token: &str) -> Result<(), &'static str> {
        if token.len() != 64 {
            return Err("invalid_ticket");
        }
        let digest: [u8; 32] = Sha256::digest(token.as_bytes()).into();
        let mut status = self.status.lock().unwrap();
        if slot >= status.connected.len() {
            return Err("invalid_ticket");
        }
        if status.phase != Phase::Waiting || status.connected[slot] {
            return Err("invalid_ticket");
        }
        let ticket = status
            .tickets
            .as_mut()
            .ok_or("invalid_ticket")?
            .get_mut(slot)
            .ok_or("invalid_ticket")?;
        let different = digest
            .iter()
            .zip(ticket.hash.iter())
            .fold(0u8, |v, (a, b)| v | (a ^ b));
        if different != 0 || ticket.secret.is_none() || Instant::now() >= ticket.expires {
            return Err("invalid_ticket");
        }
        ticket.secret = None;
        status.connected[slot] = true;
        if status.connected.iter().all(|x| *x) {
            status.phase = Phase::Running;
            self.start.notify_one();
        }
        Ok(())
    }
    /// Test-only lifecycle helper; production connections must redeem a ticket.
    #[cfg(test)]
    pub(crate) fn attach_authorized_slot(&self, slot: usize) -> Result<(), &'static str> {
        let mut s = self.status.lock().unwrap();
        if slot >= s.connected.len() {
            return Err("invalid_slot");
        }
        if s.phase != Phase::Waiting {
            return Err("invalid_phase");
        }
        if s.connected[slot] {
            return Err("slot_in_use");
        }
        s.connected[slot] = true;
        if s.connected.iter().all(|x| *x) {
            s.phase = Phase::Running;
            self.start.notify_one();
        }
        Ok(())
    }
    pub(crate) fn enqueue(&self, slot: usize, input: Input) -> Result<(), &'static str> {
        let player = match &input {
            Input::Move(c) => c.player,
            Input::MoveWithSource { command, .. } => command.player,
            Input::Cast { player, .. }
            | Input::CastSelf { player, .. }
            | Input::Companion { player, .. }
            | Input::AutoCard { player, .. }
            | Input::AutoCompanion { player, .. }
            | Input::Rescue { player, .. } => *player,
        };
        let s = self.status.lock().unwrap();
        if slot >= s.connected.len()
            || s.phase != Phase::Running
            || !s.connected[slot]
            || player != slot + 1
        {
            return Err("invalid_session");
        }
        if !self.queue.lock().unwrap().push(slot, input, &self.network) {
            return Err("queue_full");
        }
        Ok(())
    }
    pub fn subscribe(&self) -> watch::Receiver<Snapshot> {
        self.snapshots.clone()
    }
    fn stop(&self) {
        self.status.lock().unwrap().phase = Phase::Released;
        if let Some(t) = self.task.lock().unwrap().take() {
            t.abort();
        }
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        if let Ok(t) = self.task.get_mut() {
            if let Some(t) = t.take() {
                t.abort();
            }
        }
    }
}

pub struct BattleManager {
    capacity: usize,
    entries: Mutex<BTreeMap<String, Arc<Instance>>>,
    network: NetworkConfig,
}
impl BattleManager {
    pub fn new(capacity: usize, network: NetworkConfig) -> Result<Self, &'static str> {
        if capacity == 0 {
            return Err("invalid_capacity");
        }
        Ok(Self {
            capacity,
            entries: Mutex::new(BTreeMap::new()),
            network,
        })
    }
    pub fn create(
        &self,
        config: BattleConfig,
        loadouts: [PlayerLoadout; 2],
    ) -> Result<(String, Arc<Instance>), &'static str> {
        let battle = Battle::with_loadouts(config, loadouts)?;
        self.create_instance(battle, 2)
    }
    pub fn create_duo(
        &self,
        config: BattleConfig,
        loadouts: [PlayerLoadout; 4],
    ) -> Result<(String, Arc<Instance>), &'static str> {
        if self.network.total_queue < 4 {
            return Err("invalid_network_capacity");
        }
        let battle = Battle::with_duo_loadouts(config, loadouts)?;
        self.create_instance(battle, 4)
    }
    #[cfg(test)]
    pub(crate) fn create_test_duo(
        &self,
        battle: Battle,
    ) -> Result<(String, Arc<Instance>), &'static str> {
        self.create_instance(battle, 4)
    }
    fn create_instance(
        &self,
        mut battle: Battle,
        slots: usize,
    ) -> Result<(String, Arc<Instance>), &'static str> {
        let mut entries = self.entries.lock().unwrap();
        if entries.len() >= self.capacity {
            return Err("capacity_full");
        }
        battle.set_visual_retention(self.network.ack_timeout_ms as f64 / 1000.0 + 5.0);
        let mut id = format!(
            "{:016x}{:016x}",
            rand::random::<u64>(),
            rand::random::<u64>()
        );
        while entries.contains_key(&id) {
            id = format!(
                "{:016x}{:016x}",
                rand::random::<u64>(),
                rand::random::<u64>()
            );
        }
        let (tx, rx) = watch::channel(battle.snapshot());
        let status = Arc::new(Mutex::new(Status {
            phase: Phase::Waiting,
            connected: vec![false; slots],
            left: vec![false; slots],
            created: Instant::now(),
            finished: None,
            all_disconnected_since: None,
            tickets: None,
            resume: std::iter::repeat_with(|| None).take(slots).collect(),
        }));
        let start = Arc::new(Notify::new());
        let queue = Arc::new(Mutex::new(Commands::default()));
        let (worker_status, worker_start, worker_queue) =
            (status.clone(), start.clone(), queue.clone());
        let task = tokio::spawn(async move {
            worker_start.notified().await;
            let mut timer = tokio::time::interval(Duration::from_secs_f64(1.0 / 60.0));
            timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                timer.tick().await;
                let commands = worker_queue.lock().unwrap().take();
                battle.advance_inputs(commands, 1.0 / 60.0);
                let snapshot = battle.snapshot();
                let finished = snapshot.finished();
                if finished {
                    let mut status = worker_status.lock().unwrap();
                    if status.phase == Phase::Running {
                        status.phase = Phase::Finished;
                        status.finished = Some(Instant::now());
                    }
                }
                tx.send_replace(snapshot);
                if finished {
                    // Keep the final watch value available until bounded session
                    // cleanup, without advancing the underlying battle forever.
                    std::future::pending::<()>().await;
                }
            }
        });
        let mut network = self.network.clone();
        if slots == 4 {
            network.per_player_queue = network.per_player_queue.min(network.total_queue / 4);
        }
        let instance = Arc::new(Instance {
            status,
            queue,
            network,
            start,
            snapshots: rx,
            task: Mutex::new(Some(task)),
        });
        entries.insert(id.clone(), instance.clone());
        Ok((id, instance))
    }
    pub fn release(&self, id: &str) -> bool {
        if let Some(v) = self.entries.lock().unwrap().remove(id) {
            v.stop();
            true
        } else {
            false
        }
    }
    /// Cancel only a reservation that has not started. The phase change and
    /// ticket redemption use the same lock, so a running battle is never stopped.
    pub fn cancel_waiting(&self, id: &str) -> bool {
        let mut entries = self.entries.lock().unwrap();
        let Some(instance) = entries.get(id) else {
            return false;
        };
        {
            let mut status = instance.status.lock().unwrap();
            if status.phase != Phase::Waiting {
                return false;
            }
            status.phase = Phase::Released;
        }
        if let Some(instance) = entries.remove(id) {
            instance.stop();
        }
        true
    }
    pub fn expire_waiting(&self, timeout: Duration) -> usize {
        let mut entries = self.entries.lock().unwrap();
        let ids: Vec<_> = entries
            .iter()
            .filter_map(|(id, v)| {
                let mut s = v.status.lock().unwrap();
                if s.phase == Phase::Waiting && s.created.elapsed() >= timeout {
                    // Claim expiration while holding the same lock as attach.
                    s.phase = Phase::Released;
                    Some(id.clone())
                } else {
                    None
                }
            })
            .collect();
        for id in &ids {
            if let Some(v) = entries.remove(id) {
                v.stop();
            }
        }
        ids.len()
    }
    pub fn expire_finished(&self, timeout: Duration) -> usize {
        let mut entries = self.entries.lock().unwrap();
        let ids: Vec<_> = entries
            .iter()
            .filter_map(|(id, v)| {
                let mut s = v.status.lock().unwrap();
                if s.phase == Phase::Finished
                    && (s.left.iter().all(|left| *left)
                        || s.finished.is_some_and(|at| at.elapsed() >= timeout))
                {
                    s.phase = Phase::Released;
                    Some(id.clone())
                } else {
                    None
                }
            })
            .collect();
        for id in &ids {
            if let Some(v) = entries.remove(id) {
                v.stop();
            }
        }
        ids.len()
    }
    /// Release a running session only after all slots have remained disconnected
    /// for the entire grace period, without inventing a combat result.
    pub fn expire_disconnected(&self, timeout: Duration) -> usize {
        let mut entries = self.entries.lock().unwrap();
        let ids: Vec<_> = entries
            .iter()
            .filter_map(|(id, instance)| {
                let mut status = instance.status.lock().unwrap();
                if status.phase == Phase::Running
                    && status.connected.iter().all(|connected| !connected)
                    && status
                        .all_disconnected_since
                        .is_some_and(|at| at.elapsed() >= timeout)
                {
                    status.phase = Phase::Released;
                    Some(id.clone())
                } else {
                    None
                }
            })
            .collect();
        for id in &ids {
            if let Some(instance) = entries.remove(id) {
                instance.stop();
            }
        }
        ids.len()
    }
    pub fn get(&self, id: &str) -> Option<Arc<Instance>> {
        self.entries.lock().unwrap().get(id).cloned()
    }
}
#[cfg(test)]
#[path = "battle_manager/tests/tests.rs"]
mod tests;
