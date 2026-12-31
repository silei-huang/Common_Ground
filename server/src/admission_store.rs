//! Single-writer durable public authorization state. Never stores private keys or tickets.
use super::{CodeGrant, Registration, State};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
#[cfg(not(windows))]
use std::fs::OpenOptions;
use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
};
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    pair_id: String,
    server_id: String,
    a_public: [u8; 32],
    b_public: [u8; 32],
    version: u32,
    a_signature: Vec<u8>,
    b_signature: Vec<u8>,
    server_approved: bool,
    revoked: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    schema: u32,
    server_id: String,
    high_water_time: u64,
    registrations: Vec<Record>,
    nonces: Vec<(String, [u8; 32], u64)>,
    requests: Vec<(String, String, [u8; 32], String, u64)>,
    #[serde(default)]
    online_pairs: Vec<String>,
    #[serde(default)]
    online_approvals: Vec<(String, [u8; 32], String)>,
    #[serde(default)]
    codes: Vec<([u8; 32], CodeGrant)>,
}
pub(super) struct Store {
    path: PathBuf,
    _lock: File,
    #[cfg(unix)]
    _lifecycle: Vec<File>,
    #[cfg(windows)]
    _lifecycle: Vec<crate::platform_private::LifecycleGate>,
    server_id: String,
    #[cfg(windows)]
    parent: crate::platform_private::ParentGuard,
}
impl Store {
    pub(super) fn acquire(path: &Path, server_id: &str) -> Result<Self, &'static str> {
        #[cfg(any(unix, windows))]
        let lifecycle =
            crate::lifecycle::shared_for_ledger(path).map_err(|_| "ledger_lock_failed")?;
        let mut lockpath = path.as_os_str().to_os_string();
        lockpath.push(".lock");
        #[cfg(windows)]
        let parent =
            crate::platform_private::ParentGuard::open(path).map_err(|_| "ledger_lock_failed")?;
        #[cfg(windows)]
        let lock = match parent.create_new(Path::new(&lockpath), true) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => parent
                .open_existing(Path::new(&lockpath), true)
                .map_err(|_| "ledger_lock_failed")?,
            Err(_) => return Err("ledger_lock_failed"),
        };
        #[cfg(not(windows))]
        let mut options = OpenOptions::new();
        #[cfg(not(windows))]
        options.read(true).write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        #[cfg(not(windows))]
        let lock = options
            .open(PathBuf::from(lockpath))
            .map_err(|_| "ledger_lock_failed")?;
        lock.try_lock_exclusive().map_err(|_| "ledger_locked")?;
        Ok(Self {
            path: path.into(),
            _lock: lock,
            #[cfg(any(unix, windows))]
            _lifecycle: lifecycle,
            server_id: server_id.into(),
            #[cfg(windows)]
            parent,
        })
    }
    pub(super) fn load(&self) -> Result<State, &'static str> {
        #[cfg(not(windows))]
        let metadata = std::fs::symlink_metadata(&self.path).map_err(|_| "ledger_read_failed")?;
        #[cfg(not(windows))]
        if !metadata.file_type().is_file() {
            return Err("ledger_invalid_file");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if metadata.mode() & 0o022 != 0 {
                return Err("ledger_unsafe_permissions");
            }
        }
        #[cfg(windows)]
        let mut file = self
            .parent
            .open_existing(&self.path, false)
            .map_err(|_| "ledger_read_failed")?;
        #[cfg(not(windows))]
        let mut file = File::open(&self.path).map_err(|_| "ledger_read_failed")?;
        let mut raw = Vec::new();
        (&mut file)
            .take(16 * 1024 * 1024 + 1)
            .read_to_end(&mut raw)
            .map_err(|_| "ledger_read_failed")?;
        if raw.len() > 16 * 1024 * 1024 {
            return Err("ledger_too_large");
        }
        let file: Ledger = serde_json::from_slice(&raw).map_err(|_| "ledger_invalid")?;
        if file.schema != 1 || file.server_id != self.server_id {
            return Err("ledger_mismatch");
        }
        let mut state = State::default();
        state.high_water_time = file.high_water_time;
        for r in file.registrations {
            let reg = Registration {
                pair_id: r.pair_id,
                server_id: r.server_id,
                a_public: r.a_public,
                b_public: r.b_public,
                version: r.version,
                a_signature: r.a_signature.try_into().map_err(|_| "ledger_invalid")?,
                b_signature: r.b_signature.try_into().map_err(|_| "ledger_invalid")?,
                server_approved: r.server_approved,
                revoked: r.revoked,
            };
            if reg.server_id != self.server_id {
                return Err("ledger_mismatch");
            }
            let mut check = reg.clone();
            check.revoked = false;
            super::authorization::verify_registration(&check)?;
            let key = (reg.server_id.clone(), reg.pair_id.clone());
            if state.registrations.insert(key, reg).is_some() {
                return Err("ledger_invalid");
            }
        }
        for (pair, nonce, expiry) in file.nonces {
            if state.nonces.insert((pair, nonce), expiry).is_some() {
                return Err("ledger_invalid");
            }
        }
        for (server, request, hash, id, expiry) in file.requests {
            if server != self.server_id
                || state
                    .requests
                    .insert((server, request), (hash, id, expiry))
                    .is_some()
            {
                return Err("ledger_invalid");
            }
        }
        for pair in file.online_pairs {
            if !state
                .registrations
                .contains_key(&(self.server_id.clone(), pair.clone()))
                || !state.online_pairs.insert(pair)
            {
                return Err("ledger_invalid");
            }
        }
        for (digest, code) in file.codes {
            if digest == [0; 32]
                || code.expires <= code.created
                || state.codes.insert(digest, code).is_some()
            {
                return Err("ledger_invalid");
            }
        }
        for (request, fingerprint, pair) in file.online_approvals {
            if request.is_empty()
                || !state.online_pairs.contains(&pair)
                || !state
                    .registrations
                    .contains_key(&(self.server_id.clone(), pair.clone()))
                || state
                    .online_approvals
                    .insert(request, (fingerprint, pair))
                    .is_some()
            {
                return Err("ledger_invalid");
            }
        }
        Ok(state)
    }
    pub(super) fn save(&self, state: &State) -> Result<(), &'static str> {
        let file = Ledger {
            schema: 1,
            server_id: self.server_id.clone(),
            high_water_time: state.high_water_time,
            registrations: state
                .registrations
                .values()
                .map(|r| Record {
                    pair_id: r.pair_id.clone(),
                    server_id: r.server_id.clone(),
                    a_public: r.a_public,
                    b_public: r.b_public,
                    version: r.version,
                    a_signature: r.a_signature.to_vec(),
                    b_signature: r.b_signature.to_vec(),
                    server_approved: r.server_approved,
                    revoked: r.revoked,
                })
                .collect(),
            nonces: state
                .nonces
                .iter()
                .map(|((p, n), e)| (p.clone(), *n, *e))
                .collect(),
            requests: state
                .requests
                .iter()
                .map(|((s, r), (h, id, e))| (s.clone(), r.clone(), *h, id.clone(), *e))
                .collect(),
            online_pairs: state.online_pairs.iter().cloned().collect(),
            online_approvals: state
                .online_approvals
                .iter()
                .map(|(id, (fingerprint, pair))| (id.clone(), *fingerprint, pair.clone()))
                .collect(),
            codes: state
                .codes
                .iter()
                .map(|(digest, code)| (*digest, code.clone()))
                .collect(),
        };
        let bytes = serde_json::to_vec(&file).map_err(|_| "ledger_encode_failed")?;
        if bytes.len() > 16 * 1024 * 1024 {
            return Err("ledger_too_large");
        }
        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let name = format!(".cg-auth-{:016x}.tmp", rand::random::<u64>());
        let temp = parent.join(name);
        let mut created = false;
        let result = (|| {
            #[cfg(windows)]
            let mut f = self.parent.create_new(&temp, false)?;
            #[cfg(not(windows))]
            let mut options = OpenOptions::new();
            #[cfg(not(windows))]
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            #[cfg(not(windows))]
            let mut f = options.open(&temp)?;
            created = true;
            f.write_all(&bytes)?;
            f.sync_all()?;
            drop(f);
            #[cfg(windows)]
            match self.parent.open_existing(&self.path, false) {
                Ok(file) => drop(file),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            crate::platform_fs::replace_synced(&temp, &self.path)?;
            created = false;
            Ok::<(), std::io::Error>(())
        })();
        if result.is_err() {
            if created {
                let _ = std::fs::remove_file(temp);
            }
            return Err("ledger_write_failed");
        }
        Ok(())
    }
}
