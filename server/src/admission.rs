//! Local admission transaction. The network management endpoint and durable store are not yet wired.
#[path = "admission_store.rs"]
mod store;
use crate::{
    authorization::{self, Application, Registration},
    battle::{BattleConfig, PlayerLoadout},
    battle_manager::{BattleManager, Instance},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    sync::{Arc, Mutex},
    time::Duration,
};
#[derive(Default)]
struct State {
    registrations: BTreeMap<(String, String), Registration>,
    nonces: BTreeMap<(String, [u8; 32]), u64>,
    requests: BTreeMap<(String, String), ([u8; 32], String, u64)>,
    high_water_time: u64,
    online_pairs: BTreeSet<String>,
    online_approvals: BTreeMap<String, ([u8; 32], String)>,
    codes: BTreeMap<[u8; 32], CodeGrant>,
}
/// Only hashes of one-use codes are persisted. A redemption is bound to a complete
/// signed registration and request ID, so a lost response can be retried safely.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct CodeGrant {
    id: String,
    note: String,
    created: u64,
    expires: u64,
    cancelled: bool,
    redeemed: Option<CodeRedemption>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
struct CodeRedemption {
    request: String,
    pair: String,
    fingerprint: [u8; 32],
    used_at: u64,
}
pub struct Admission {
    server_id: String,
    package_filter: Option<BTreeSet<String>>,
    state: Mutex<State>,
    store: Option<store::Store>,
    failed: AtomicBool,
}
impl Admission {
    pub(crate) fn server_id(&self) -> &str {
        &self.server_id
    }
    pub(crate) fn set_package_filter(&mut self, pairs: BTreeSet<String>) {
        self.package_filter = Some(pairs);
    }
    fn package_permits(&self, state: &State, pair: &str) -> bool {
        self.package_filter
            .as_ref()
            .is_none_or(|pairs| pairs.contains(pair) || state.online_pairs.contains(pair))
    }
    /// Imported files are references to prior administrator approvals, never approvals themselves.
    pub(crate) fn validate_package(&self, reg: &Registration) -> Result<(), &'static str> {
        authorization::verify_registration(reg)?;
        let state = self.state.lock().unwrap();
        let existing = state
            .registrations
            .get(&(reg.server_id.clone(), reg.pair_id.clone()))
            .ok_or("package_not_approved")?;
        let mut recorded = existing.clone();
        // A previously revoked package may remain on disk, but cannot re-enable it.
        recorded.revoked = false;
        if &recorded != reg {
            return Err("package_mismatch");
        }
        Ok(())
    }
    /// One resource authorization covers the complete, ordered pair of loadouts.
    /// The application request id is generated anew whenever room membership changes.
    pub(crate) fn admit_room(
        &self,
        manager: &BattleManager,
        config: BattleConfig,
        loadouts: [PlayerLoadout; 2],
        app: Application,
        now: u64,
    ) -> Result<(String, Arc<Instance>), &'static str> {
        self.healthy()?;
        let mut state = self.state.lock().unwrap();
        self.healthy()?;
        if !self.package_permits(&state, &app.pair_id) {
            return Err("package_not_enabled");
        }
        if now < state.high_water_time {
            return Err("clock_rollback");
        }
        state.high_water_time = now;
        state.nonces.retain(|_, expiry| *expiry > now);
        state.requests.retain(|_, (_, _, expiry)| *expiry > now);
        let reg = state
            .registrations
            .get(&(app.server_id.clone(), app.pair_id.clone()))
            .ok_or("unknown_pair")?;
        if app.server_id != self.server_id {
            return Err("server_mismatch");
        }
        authorization::verify_application(reg, &app, now)?;
        let encoded = serde_json::to_vec(&loadouts).map_err(|_| "invalid_loadout")?;
        let digest: [u8; 32] = Sha256::digest(encoded).into();
        if app.config_hash != digest {
            return Err("config_mismatch");
        }
        let mut fingerprint = Sha256::new();
        fingerprint.update(authorization::application_message(&app)?);
        fingerprint.update(app.a_signature);
        fingerprint.update(app.b_signature);
        let fingerprint: [u8; 32] = fingerprint.finalize().into();
        let key = (app.server_id.clone(), app.request_id.clone());
        if let Some((old, id, _)) = state.requests.get(&key) {
            if old != &fingerprint {
                return Err("request_conflict");
            }
            return manager
                .get(id)
                .map(|instance| (id.clone(), instance))
                .ok_or("battle_released");
        }
        if state.nonces.contains_key(&(app.pair_id.clone(), app.nonce)) {
            return Err("nonce_replay");
        }
        let (id, instance) = manager.create(config, loadouts)?;
        if let Err(error) = instance.issue_tickets(Duration::from_secs(60)) {
            manager.release(&id);
            return Err(error);
        }
        state
            .nonces
            .insert((app.pair_id.clone(), app.nonce), app.expires_at);
        state
            .requests
            .insert(key, (fingerprint, id.clone(), app.expires_at));
        if self.save(&state).is_err() {
            manager.release(&id);
            return Err("ledger_unavailable");
        }
        Ok((id, instance))
    }
    fn new(server_id: String) -> Result<Self, &'static str> {
        if server_id.is_empty() || server_id.len() > 256 {
            return Err("invalid_server_id");
        }
        Ok(Self {
            server_id,
            package_filter: None,
            state: Mutex::new(State::default()),
            store: None,
            failed: AtomicBool::new(false),
        })
    }
    /// Opens an existing ledger. Missing or invalid files fail closed.
    pub(crate) fn open(server_id: String, path: &Path) -> Result<Self, &'static str> {
        let mut admission = Self::new(server_id.clone())?;
        let store = store::Store::acquire(path, &server_id)?;
        let state = store.load()?;
        admission.state = Mutex::new(state);
        admission.store = Some(store);
        Ok(admission)
    }
    /// Explicit trusted administration operation; never overwrites an existing ledger.
    pub(crate) fn initialize(server_id: String, path: &Path) -> Result<Self, &'static str> {
        let mut admission = Self::new(server_id.clone())?;
        let store = store::Store::acquire(path, &server_id)?;
        if path.exists() {
            return Err("ledger_exists");
        }
        store.save(&State::default())?;
        admission.store = Some(store);
        Ok(admission)
    }
    fn healthy(&self) -> Result<(), &'static str> {
        if self.failed.load(Ordering::SeqCst) {
            Err("ledger_unavailable")
        } else {
            Ok(())
        }
    }
    fn save(&self, state: &State) -> Result<(), &'static str> {
        if let Some(store) = &self.store {
            if store.save(state).is_err() {
                self.failed.store(true, Ordering::SeqCst);
                return Err("ledger_unavailable");
            }
        }
        Ok(())
    }
    /// Register a code digest created by a trusted local administrator.
    pub(crate) fn issue_code(
        &self,
        digest: [u8; 32],
        id: String,
        note: String,
        now: u64,
        expires: u64,
    ) -> Result<(), &'static str> {
        self.healthy()?;
        if digest == [0; 32]
            || id.is_empty()
            || id.len() > 64
            || note.chars().count() > 200
            || note.chars().any(char::is_control)
            || expires <= now
            || expires.saturating_sub(now) > 7 * 24 * 3600
        {
            return Err("invalid_code_lifetime");
        }
        let mut state = self.state.lock().unwrap();
        self.healthy()?;
        if now < state.high_water_time {
            return Err("clock_rollback");
        }
        if state.codes.len() >= 4096
            || state.codes.contains_key(&digest)
            || state.codes.values().any(|code| code.id == id)
        {
            return Err("code_exists");
        }
        state.high_water_time = now;
        state.codes.insert(
            digest,
            CodeGrant {
                id,
                note,
                created: now,
                expires,
                cancelled: false,
                redeemed: None,
            },
        );
        self.save(&state)
    }
    /// Atomically validate a code, install a signed authorization and consume it.
    /// Exact retries are idempotent; different registrations never reuse a code.
    pub(crate) fn redeem_code(
        &self,
        code: &[u8],
        request: &str,
        reg: Registration,
        now: u64,
    ) -> Result<(), &'static str> {
        self.healthy()?;
        if code.len() != 32
            || request.is_empty()
            || request.len() > 256
            || reg.server_id != self.server_id
        {
            return Err("invalid_code_request");
        }
        authorization::verify_registration(&reg)?;
        let digest: [u8; 32] = Sha256::digest(code).into();
        let mut fingerprint = Sha256::new();
        fingerprint.update(authorization::registration_message(&reg)?);
        fingerprint.update(reg.a_signature);
        fingerprint.update(reg.b_signature);
        let fingerprint: [u8; 32] = fingerprint.finalize().into();
        let mut state = self.state.lock().unwrap();
        self.healthy()?;
        if now < state.high_water_time {
            return Err("clock_rollback");
        }
        let grant = state.codes.get(&digest).ok_or("invalid_code")?;
        if grant.cancelled {
            return Err("invalid_code");
        }
        if let Some(old) = &grant.redeemed {
            if old.request == request && old.pair == reg.pair_id && old.fingerprint == fingerprint {
                return state
                    .registrations
                    .get(&(reg.server_id.clone(), old.pair.clone()))
                    .filter(|existing| !existing.revoked)
                    .map(|_| ())
                    .ok_or("not_approved");
            }
            return Err("code_already_used");
        }
        if now >= grant.expires {
            return Err("invalid_code");
        }
        let key = (reg.server_id.clone(), reg.pair_id.clone());
        if state.registrations.contains_key(&key) {
            return Err("registration_exists");
        }
        if state.registrations.values().any(|old| {
            [old.a_public, old.b_public]
                .iter()
                .any(|key| *key == reg.a_public || *key == reg.b_public)
        }) {
            return Err("registration_key_reused");
        }
        state.high_water_time = now;
        state.online_pairs.insert(reg.pair_id.clone());
        state.codes.get_mut(&digest).unwrap().redeemed = Some(CodeRedemption {
            request: request.into(),
            pair: reg.pair_id.clone(),
            fingerprint,
            used_at: now,
        });
        state.registrations.insert(key, reg);
        self.save(&state)
    }
    pub(crate) fn cancel_code(&self, id: &str) -> Result<(), &'static str> {
        self.healthy()?;
        let mut state = self.state.lock().unwrap();
        self.healthy()?;
        let code = state
            .codes
            .values_mut()
            .find(|code| code.id == id)
            .ok_or("unknown_code")?;
        if code.redeemed.is_some() {
            return Err("code_already_used");
        }
        code.cancelled = true;
        self.save(&state)
    }
    pub(crate) fn code_summaries(&self) -> Vec<serde_json::Value> {
        let state = self.state.lock().unwrap();
        state
            .codes
            .values()
            .map(|code| {
                serde_json::json!({
                    "id":code.id,"note":code.note,"created":code.created,"expires":code.expires,
                    "cancelled":code.cancelled,"used_at":code.redeemed.as_ref().map(|r|r.used_at),
                    "pair_id":code.redeemed.as_ref().map(|r|&r.pair)
                })
            })
            .collect()
    }
    /// Only the local administrator can call this for a fully signed online request.
    pub(crate) fn approve_online(
        &self,
        reg: Registration,
        request: &str,
        fingerprint: [u8; 32],
    ) -> Result<(), &'static str> {
        self.healthy()?;
        if reg.server_id != self.server_id {
            return Err("server_mismatch");
        }
        authorization::verify_registration(&reg)?;
        let mut state = self.state.lock().unwrap();
        self.healthy()?;
        let key = (reg.server_id.clone(), reg.pair_id.clone());
        if state.online_approvals.contains_key(request) {
            return Err("request_exists");
        }
        if state.registrations.contains_key(&key) {
            return Err("registration_exists");
        }
        if state.registrations.values().any(|old| {
            [old.a_public, old.b_public]
                .iter()
                .any(|key| *key == reg.a_public || *key == reg.b_public)
        }) {
            return Err("registration_key_reused");
        }
        state.online_pairs.insert(reg.pair_id.clone());
        state
            .online_approvals
            .insert(request.to_owned(), (fingerprint, reg.pair_id.clone()));
        state.registrations.insert(key, reg);
        self.save(&state)
    }
    pub(crate) fn online_approval(
        &self,
        request: &str,
        fingerprint: Option<[u8; 32]>,
    ) -> Option<&'static str> {
        let state = self.state.lock().unwrap();
        let (recorded, pair) = state.online_approvals.get(request)?;
        if fingerprint.is_some_and(|value| value != *recorded) {
            return Some("rejected");
        }
        let reg = state
            .registrations
            .get(&(self.server_id.clone(), pair.clone()))?;
        Some(if reg.revoked { "rejected" } else { "approved" })
    }
    pub(crate) fn redeemed_request_status(
        &self,
        request: &str,
        pair: &str,
    ) -> Option<&'static str> {
        let state = self.state.lock().unwrap();
        let found = state.codes.values().any(|code| {
            code.redeemed
                .as_ref()
                .is_some_and(|redemption| redemption.request == request && redemption.pair == pair)
        });
        if !found {
            return None;
        }
        Some(
            if state
                .registrations
                .get(&(self.server_id.clone(), pair.to_owned()))
                .is_some_and(|reg| !reg.revoked)
            {
                "approved"
            } else {
                "rejected"
            },
        )
    }
    pub(crate) fn online_approval_for_pair(
        &self,
        request: &str,
        expected_pair: &str,
    ) -> Option<&'static str> {
        let state = self.state.lock().unwrap();
        let (_, pair) = state.online_approvals.get(request)?;
        if pair != expected_pair {
            return Some("rejected");
        }
        let reg = state
            .registrations
            .get(&(self.server_id.clone(), pair.clone()))?;
        Some(if reg.revoked { "rejected" } else { "approved" })
    }
    pub(crate) fn authorization_summaries(&self) -> Vec<serde_json::Value> {
        let state = self.state.lock().unwrap();
        state.registrations.values().map(|reg|serde_json::json!({"pair_id":reg.pair_id,"revoked":reg.revoked,"online":state.online_pairs.contains(&reg.pair_id)})).collect()
    }
    /// The caller is a trusted server administrator. Network callers cannot self-approve.
    pub(crate) fn approve(&self, reg: Registration) -> Result<(), &'static str> {
        self.healthy()?;
        if reg.server_id != self.server_id {
            return Err("server_mismatch");
        }
        authorization::verify_registration(&reg)?;
        let key = (reg.server_id.clone(), reg.pair_id.clone());
        let mut s = self.state.lock().unwrap();
        self.healthy()?;
        if s.registrations.contains_key(&key) {
            return Err("registration_exists");
        }
        if s.registrations.values().any(|old| {
            [old.a_public, old.b_public]
                .iter()
                .any(|key| *key == reg.a_public || *key == reg.b_public)
        }) {
            return Err("registration_key_reused");
        }
        s.registrations.insert(key, reg);
        self.save(&s)?;
        Ok(())
    }
    pub(crate) fn revoke(&self, server: &str, pair: &str) -> Result<(), &'static str> {
        self.healthy()?;
        let mut s = self.state.lock().unwrap();
        self.healthy()?;
        let reg = s
            .registrations
            .get_mut(&(server.into(), pair.into()))
            .ok_or("unknown_pair")?;
        reg.revoked = true;
        self.save(&s)?;
        Ok(())
    }
    /// Apply an A- or B-signed revocation and persist before acknowledging it.
    pub(crate) fn revoke_signed(
        &self,
        revocation: &authorization::Revocation,
        now: u64,
    ) -> Result<(), &'static str> {
        self.healthy()?;
        let mut state = self.state.lock().unwrap();
        self.healthy()?;
        if now < state.high_water_time {
            return Err("clock_rollback");
        }
        if revocation.server_id != self.server_id {
            return Err("server_mismatch");
        }
        let key = (revocation.server_id.clone(), revocation.pair_id.clone());
        let reg = state.registrations.get(&key).ok_or("unknown_pair")?;
        authorization::verify_revocation(reg, revocation, now)?;
        if reg.revoked {
            return Ok(());
        }
        if state
            .nonces
            .contains_key(&(revocation.pair_id.clone(), revocation.nonce))
        {
            return Err("nonce_replay");
        }
        state.high_water_time = now;
        state.nonces.insert(
            (revocation.pair_id.clone(), revocation.nonce),
            revocation.expires_at,
        );
        state
            .registrations
            .get_mut(&key)
            .ok_or("unknown_pair")?
            .revoked = true;
        self.save(&state)
    }
    /// Identical still-valid requests return the same instance; allocation and nonce consumption are atomic with revocation.
    pub(crate) fn admit(
        &self,
        manager: &BattleManager,
        config: BattleConfig,
        loadouts: [PlayerLoadout; 2],
        apps: [Application; 2],
        now: u64,
    ) -> Result<(String, Arc<Instance>), &'static str> {
        self.admit_many(manager, config, loadouts, apps, now)
    }
    /// Four independently signed, distinct pair authorizations for a duo battle.
    pub(crate) fn admit_duo(
        &self,
        manager: &BattleManager,
        config: BattleConfig,
        loadouts: [PlayerLoadout; 4],
        apps: [Application; 4],
        now: u64,
    ) -> Result<(String, Arc<Instance>), &'static str> {
        self.admit_many(manager, config, loadouts, apps, now)
    }
    fn admit_many<const N: usize>(
        &self,
        manager: &BattleManager,
        config: BattleConfig,
        loadouts: [PlayerLoadout; N],
        apps: [Application; N],
        now: u64,
    ) -> Result<(String, Arc<Instance>), &'static str> {
        if N != 2 && N != 4 {
            return Err("invalid_mode");
        }
        self.healthy()?;
        let mut s = self.state.lock().unwrap();
        self.healthy()?;
        if now < s.high_water_time {
            return Err("clock_rollback");
        }
        s.high_water_time = now;
        s.nonces.retain(|_, expiry| *expiry > now);
        s.requests.retain(|_, (_, _, expiry)| *expiry > now);
        if apps.iter().enumerate().any(|(i, app)| {
            app.player_slot as usize != i + 1
                || app.request_id != apps[0].request_id
                || app.room_id != apps[0].room_id
                || app.server_id != apps[0].server_id
                || app.server_id != self.server_id
        }) {
            return Err("request_mismatch");
        }
        let mut fingerprint = Sha256::new();
        for (app, loadout) in apps.iter().zip(&loadouts) {
            if !self.package_permits(&s, &app.pair_id) {
                return Err("package_not_enabled");
            }
            let reg = s
                .registrations
                .get(&(app.server_id.clone(), app.pair_id.clone()))
                .ok_or("unknown_pair")?;
            authorization::verify_application(reg, app, now)?;
            let encoded = serde_json::to_vec(loadout).map_err(|_| "invalid_loadout")?;
            let actual: [u8; 32] = Sha256::digest(encoded).into();
            if app.config_hash != actual {
                return Err("config_mismatch");
            }
            fingerprint.update(authorization::application_message(app)?);
            fingerprint.update(app.a_signature);
            fingerprint.update(app.b_signature);
        }
        let fingerprint: [u8; 32] = fingerprint.finalize().into();
        let request_key = (apps[0].server_id.clone(), apps[0].request_id.clone());
        if let Some((old, id, _)) = s.requests.get(&request_key) {
            if old != &fingerprint {
                return Err("request_conflict");
            }
            return manager
                .get(id)
                .map(|instance| (id.clone(), instance))
                .ok_or("battle_released");
        }
        let mut submitted = std::collections::BTreeSet::new();
        for app in &apps {
            if !submitted.insert((app.pair_id.clone(), app.nonce))
                || s.nonces.contains_key(&(app.pair_id.clone(), app.nonce))
            {
                return Err("nonce_replay");
            }
        }
        let (id, instance) = match N {
            2 => manager.create(
                config,
                Vec::from(loadouts).try_into().map_err(|_| "invalid_mode")?,
            )?,
            4 => manager.create_duo(
                config,
                Vec::from(loadouts).try_into().map_err(|_| "invalid_mode")?,
            )?,
            _ => unreachable!(),
        };
        let ticket_result = if N == 2 {
            instance.issue_tickets(Duration::from_secs(60)).map(|_| ())
        } else {
            instance
                .issue_duo_tickets(Duration::from_secs(60))
                .map(|_| ())
        };
        if let Err(error) = ticket_result {
            manager.release(&id);
            return Err(error);
        }
        for app in &apps {
            s.nonces
                .insert((app.pair_id.clone(), app.nonce), app.expires_at);
        }
        s.requests.insert(
            request_key,
            (
                fingerprint,
                id.clone(),
                apps.iter()
                    .map(|app| app.expires_at)
                    .min()
                    .ok_or("invalid_mode")?,
            ),
        );
        if self.save(&s).is_err() {
            manager.release(&id);
            return Err("ledger_unavailable");
        }
        Ok((id, instance))
    }
}
#[cfg(test)]
#[path = "admission/tests/tests.rs"]
mod tests;
