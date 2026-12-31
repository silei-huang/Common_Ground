//! Managed server entry point. Both gateway roles authenticate before any operation.
use crate::{
    admission::Admission,
    authorization::{Application, Registration, Revocation},
    battle::{BattleConfig, PlayerLoadout},
    battle_manager::BattleManager,
    network::NetworkConfig,
    serve_connection, BattleJoin, ConnectionTarget,
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    net::{TcpListener, TcpStream},
    time::timeout,
};
use tokio_tungstenite::{
    accept_async_with_config,
    tungstenite::{
        protocol::{Message, WebSocketConfig},
        Utf8Bytes,
    },
};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GatewayAuth {
    r#type: String,
    role: String,
    secret: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireApplication {
    server_id: String,
    room_id: String,
    request_id: String,
    player_slot: u8,
    pair_id: String,
    config_hash: Vec<u8>,
    nonce: Vec<u8>,
    issued_at: u64,
    expires_at: u64,
    a_signature: Vec<u8>,
    b_signature: Vec<u8>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRegistration {
    pair_id: String,
    server_id: String,
    version: u32,
    a_public: Vec<u8>,
    b_public: Vec<u8>,
    a_signature: Vec<u8>,
    b_signature: Vec<u8>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireCodeRedeem {
    r#type: String,
    request_id: String,
    code: Vec<u8>,
    message: String,
    proof: Vec<u8>,
    registration: WireRegistration,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireOnlineSubmit {
    r#type: String,
    request_id: String,
    message: String,
    proof: Vec<u8>,
    registration: WireRegistration,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireOnlineStatus {
    r#type: String,
    request_id: String,
    #[serde(default)]
    pair_id: Option<String>,
}
struct PendingOnline {
    registration: Registration,
    message: String,
    created: u64,
    fingerprint: [u8; 32],
    outcome: &'static str,
}
type PendingRequests = Arc<Mutex<BTreeMap<String, PendingOnline>>>;
impl TryFrom<WireRegistration> for Registration {
    type Error = ();
    fn try_from(r: WireRegistration) -> Result<Self, ()> {
        Ok(Self {
            pair_id: r.pair_id,
            server_id: r.server_id,
            version: r.version,
            a_public: r.a_public.try_into().map_err(|_| ())?,
            b_public: r.b_public.try_into().map_err(|_| ())?,
            a_signature: r.a_signature.try_into().map_err(|_| ())?,
            b_signature: r.b_signature.try_into().map_err(|_| ())?,
            server_approved: true,
            revoked: false,
        })
    }
}
/// Local administrator commands; neither private keys nor credentials are accepted.
pub(crate) async fn admin(args: &[String]) -> Result<bool, Box<dyn std::error::Error>> {
    match args {
        [cmd, server, path] if cmd == "auth-init" => {
            Admission::initialize(server.clone(), Path::new(path))
                .map_err(std::io::Error::other)?;
            println!("Authorization ledger initialized");
            Ok(true)
        }
        [cmd, server, path, registration] if cmd == "auth-approve" => {
            let raw = std::fs::read(registration)?;
            if raw.len() > 65536 {
                return Err("registration too large".into());
            }
            let wire: WireRegistration = serde_json::from_slice(&raw)?;
            let record: Registration = wire
                .try_into()
                .map_err(|_| "invalid public key or signature length")?;
            Admission::open(server.clone(), Path::new(path))
                .map_err(std::io::Error::other)?
                .approve(record)
                .map_err(std::io::Error::other)?;
            println!("Authorization approved");
            Ok(true)
        }
        [cmd, server, path, pair] if cmd == "auth-revoke" => {
            Admission::open(server.clone(), Path::new(path))
                .map_err(std::io::Error::other)?
                .revoke(server, pair)
                .map_err(std::io::Error::other)?;
            println!("Authorization revoked locally");
            Ok(true)
        }
        [cmd, socket, pair] if cmd == "auth-revoke-live" => {
            #[cfg(unix)]
            if {
                use std::os::unix::fs::FileTypeExt;
                std::fs::symlink_metadata(socket)?.file_type().is_socket()
            } {
                use std::io::{Read, Write};
                let mut stream = std::os::unix::net::UnixStream::connect(socket)?;
                stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                stream.write_all(
                    serde_json::json!({"type":"revoke","pair_id":pair})
                        .to_string()
                        .as_bytes(),
                )?;
                stream.shutdown(std::net::Shutdown::Write)?;
                let mut response = String::new();
                stream.take(4096).read_to_string(&mut response)?;
                let value: serde_json::Value = serde_json::from_str(&response)?;
                if value.get("type").and_then(|v| v.as_str()) != Some("revocation_confirmed") {
                    return Err("live revocation rejected".into());
                }
                println!("Authorization revoked locally");
                return Ok(true);
            }
            let (port, instance, secret) = read_admin_endpoint(Path::new(socket))?;
            let payload = serde_json::json!({"type":"revoke","pair_id":pair}).to_string();
            let raw = timeout(
                Duration::from_secs(5),
                crate::local_ipc::request(port, instance, secret, payload.as_bytes()),
            )
            .await??;
            let value: serde_json::Value = serde_json::from_slice(&raw)?;
            if value.get("type").and_then(|v| v.as_str()) != Some("revocation_confirmed") {
                return Err("live revocation rejected".into());
            }
            println!("Authorization revoked locally");
            Ok(true)
        }
        [] => Ok(false),
        _ => Err("invalid administrative command".into()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdminEndpointRecord {
    schema: u8,
    port: u16,
    instance: String,
    secret: String,
}

fn read_admin_endpoint(
    path: &Path,
) -> Result<(u16, [u8; 16], [u8; 32]), Box<dyn std::error::Error>> {
    use fs2::FileExt;
    use std::io::Read;
    let mut lockpath = path.as_os_str().to_os_string();
    lockpath.push(".lock");
    #[cfg(windows)]
    let parent = crate::platform_private::ParentGuard::open(path)?;
    #[cfg(windows)]
    let lock = parent.open_existing(Path::new(&lockpath), true)?;
    #[cfg(windows)]
    let file = parent.open_existing(path, false)?;
    #[cfg(unix)]
    let open = |name: &Path, write: bool| -> std::io::Result<std::fs::File> {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(write)
            .custom_flags(libc::O_NOFOLLOW)
            .open(name)?;
        let metadata = file.metadata()?;
        if !metadata.is_file()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "unsafe local admin endpoint",
            ));
        }
        Ok(file)
    };
    #[cfg(unix)]
    let lock = open(Path::new(&lockpath), true)?;
    #[cfg(unix)]
    let file = open(path, false)?;
    match lock.try_lock_exclusive() {
        Ok(()) => return Err("local admin endpoint is not active".into()),
        Err(error) if lock_is_busy(&error) => {}
        Err(error) => return Err(error.into()),
    }
    let mut raw = Vec::new();
    file.take(4097).read_to_end(&mut raw)?;
    if raw.len() > 4096 {
        return Err("local admin endpoint too large".into());
    }
    let record: AdminEndpointRecord = serde_json::from_slice(&raw)?;
    if record.schema != 1 || record.port == 0 {
        return Err("invalid local admin endpoint".into());
    }
    Ok((
        record.port,
        decode_admin_hex(&record.instance)?,
        decode_admin_hex(&record.secret)?,
    ))
}

fn lock_is_busy(error: &std::io::Error) -> bool {
    if error.kind() == std::io::ErrorKind::WouldBlock {
        return true;
    }
    #[cfg(windows)]
    if error.raw_os_error() == Some(33) {
        return true;
    } // ERROR_LOCK_VIOLATION
    false
}
#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum LocalAdmin {
    #[serde(rename = "revoke")]
    Revoke { pair_id: String },
    #[serde(rename = "code_create")]
    CodeCreate { lifetime: u64, note: String },
    #[serde(rename = "code_list")]
    CodeList,
    #[serde(rename = "code_cancel")]
    CodeCancel { id: String },
    #[serde(rename = "pending_list")]
    PendingList,
    #[serde(rename = "pending_approve")]
    PendingApprove { id: String },
    #[serde(rename = "pending_reject")]
    PendingReject { id: String },
    #[serde(rename = "authorization_list")]
    AuthorizationList,
}
#[cfg(unix)]
fn admin_socket(
    path: &Path,
) -> Result<(tokio::net::UnixListener, std::fs::File), Box<dyn std::error::Error>> {
    use fs2::FileExt;
    use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or("admin socket needs a private parent directory")?;
    let meta = std::fs::symlink_metadata(parent)?;
    if !meta.file_type().is_dir()
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.mode() & 0o022 != 0
    {
        return Err("admin socket directory must be owned and not group/world writable".into());
    }
    let mut lock_path = path.as_os_str().to_os_string();
    lock_path.push(".lock");
    if std::fs::symlink_metadata(path).is_ok() && std::fs::symlink_metadata(&lock_path).is_err() {
        return Err("admin socket has no trusted lock; inspect before removing it".into());
    }
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(lock_path)?;
    let lock_meta = lock.metadata()?;
    if lock_meta.uid() != unsafe { libc::geteuid() } || lock_meta.mode() & 0o077 != 0 {
        return Err("unsafe admin socket lock".into());
    }
    lock.try_lock_exclusive()?;
    if let Ok(existing) = std::fs::symlink_metadata(path) {
        if !existing.file_type().is_socket() || existing.uid() != unsafe { libc::geteuid() } {
            return Err("admin socket path is not an owned socket".into());
        }
        match std::os::unix::net::UnixStream::connect(path) {
            Ok(_) => return Err("admin socket already active".into()),
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                std::fs::remove_file(path)?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    let socket = tokio::net::UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok((socket, lock))
}
#[cfg(unix)]
async fn serve_admin(
    listener: tokio::net::UnixListener,
    _lock: std::fs::File,
    admission: Arc<Admission>,
    server_id: String,
    pending: PendingRequests,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    loop {
        let Ok((mut stream, _)) = listener.accept().await else {
            break;
        };
        let admission = admission.clone();
        let server_id = server_id.clone();
        let pending = pending.clone();
        tokio::spawn(async move {
            if stream
                .peer_cred()
                .map_or(true, |c| c.uid() != unsafe { libc::geteuid() })
            {
                return;
            }
            let mut bytes = Vec::new();
            let read = timeout(
                Duration::from_secs(5),
                (&mut stream).take(4097).read_to_end(&mut bytes),
            )
            .await;
            if !matches!(read, Ok(Ok(_))) || bytes.len() > 4096 {
                return;
            }
            let reply = handle_admin(&bytes, &admission, &server_id, &pending);
            let _ = stream.write_all(reply.to_string().as_bytes()).await;
        });
    }
}
fn handle_admin(
    bytes: &[u8],
    admission: &Admission,
    server_id: &str,
    pending: &PendingRequests,
) -> serde_json::Value {
    match serde_json::from_slice::<LocalAdmin>(bytes) {
        Ok(LocalAdmin::Revoke { pair_id }) if admission.revoke(server_id, &pair_id).is_ok() => {
            serde_json::json!({"type":"revocation_confirmed"})
        }
        Ok(LocalAdmin::CodeCreate { lifetime, note }) => {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|t| t.as_secs());
            if let Some((now, expires)) = now.and_then(|n| n.checked_add(lifetime).map(|e| (n, e)))
            {
                let code: [u8; 32] = rand::random();
                let digest: [u8; 32] = Sha256::digest(code).into();
                let id = format!("{:016x}", rand::random::<u64>());
                if admission
                    .issue_code(digest, id.clone(), note, now, expires)
                    .is_ok()
                {
                    let value = code
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect::<String>();
                    serde_json::json!({"type":"code_created","id":id,"code":value,"expires":expires})
                } else {
                    serde_json::json!({"type":"request_rejected"})
                }
            } else {
                serde_json::json!({"type":"request_rejected"})
            }
        }
        Ok(LocalAdmin::CodeList) => {
            serde_json::json!({"type":"code_list","codes":admission.code_summaries()})
        }
        Ok(LocalAdmin::CodeCancel { id }) if admission.cancel_code(&id).is_ok() => {
            serde_json::json!({"type":"code_cancelled"})
        }
        Ok(LocalAdmin::PendingList) => {
            let items = pending.lock().unwrap();
            let values:Vec<_>=items.iter().map(|(id,item)|serde_json::json!({"id":id,"message":item.message,"created":item.created,"outcome":item.outcome,"fingerprint":item.fingerprint[..8].iter().map(|b|format!("{b:02x}")).collect::<String>()})).collect();
            serde_json::json!({"type":"pending_list","requests":values})
        }
        Ok(LocalAdmin::PendingApprove { id }) => {
            let mut items = pending.lock().unwrap();
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|t| t.as_secs())
                .unwrap_or(0);
            match items.get_mut(&id) {
                Some(item)
                    if item.outcome == "pending"
                        && now >= item.created
                        && now.saturating_sub(item.created) < 120
                        && admission
                            .approve_online(item.registration.clone(), &id, item.fingerprint)
                            .is_ok() =>
                {
                    item.outcome = "approved";
                    serde_json::json!({"type":"pending_approved"})
                }
                _ => serde_json::json!({"type":"request_rejected"}),
            }
        }
        Ok(LocalAdmin::PendingReject { id }) => {
            let mut items = pending.lock().unwrap();
            match items.get_mut(&id) {
                Some(item) if item.outcome == "pending" => {
                    item.outcome = "rejected";
                    serde_json::json!({"type":"pending_rejected"})
                }
                _ => serde_json::json!({"type":"request_rejected"}),
            }
        }
        Ok(LocalAdmin::AuthorizationList) => {
            serde_json::json!({"type":"authorization_list","authorizations":admission.authorization_summaries()})
        }
        _ => serde_json::json!({"type":"revocation_rejected"}),
    }
}

fn decode_admin_hex<const N: usize>(value: &str) -> Result<[u8; N], &'static str> {
    if value.len() != N * 2 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("invalid local admin credential");
    }
    let mut result = [0; N];
    for (index, item) in result.iter_mut().enumerate() {
        *item = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16)
            .map_err(|_| "invalid local admin credential")?;
    }
    Ok(result)
}

async fn serve_admin_tcp(
    listener: TcpListener,
    instance: [u8; 16],
    secret: [u8; 32],
    admission: Arc<Admission>,
    server_id: String,
    pending: PendingRequests,
) {
    while let Ok((mut stream, peer)) = listener.accept().await {
        if !peer.ip().is_loopback() {
            continue;
        }
        let admission = admission.clone();
        let server_id = server_id.clone();
        let pending = pending.clone();
        tokio::spawn(async move {
            let _ = timeout(Duration::from_secs(5), async {
                let (session, bytes) =
                    crate::local_ipc::receive(&mut stream, instance, secret).await?;
                if bytes.len() > 4096 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "admin request too large",
                    ));
                }
                let reply = handle_admin(&bytes, &admission, &server_id, &pending);
                session
                    .reply(&mut stream, reply.to_string().as_bytes())
                    .await
            })
            .await;
        });
    }
}
impl TryFrom<WireApplication> for Application {
    type Error = ();
    fn try_from(a: WireApplication) -> Result<Self, ()> {
        Ok(Self {
            server_id: a.server_id,
            room_id: a.room_id,
            request_id: a.request_id,
            player_slot: a.player_slot,
            pair_id: a.pair_id,
            config_hash: a.config_hash.try_into().map_err(|_| ())?,
            nonce: a.nonce.try_into().map_err(|_| ())?,
            issued_at: a.issued_at,
            expires_at: a.expires_at,
            a_signature: a.a_signature.try_into().map_err(|_| ())?,
            b_signature: a.b_signature.try_into().map_err(|_| ())?,
        })
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireAdmission {
    r#type: String,
    loadouts: [PlayerLoadout; 2],
    applications: [WireApplication; 2],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireDuoAdmission {
    r#type: String,
    loadouts: [PlayerLoadout; 4],
    applications: [WireApplication; 4],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRoomAdmission {
    r#type: String,
    loadouts: [PlayerLoadout; 2],
    application: WireApplication,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRevocation {
    r#type: String,
    server_id: String,
    pair_id: String,
    actor: u8,
    nonce: Vec<u8>,
    issued_at: u64,
    expires_at: u64,
    signature: Vec<u8>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireBattleStatus {
    r#type: String,
    battle_id: String,
}
impl TryFrom<WireRevocation> for Revocation {
    type Error = ();
    fn try_from(r: WireRevocation) -> Result<Self, ()> {
        Ok(Self {
            server_id: r.server_id,
            pair_id: r.pair_id,
            actor: r.actor,
            nonce: r.nonce.try_into().map_err(|_| ())?,
            issued_at: r.issued_at,
            expires_at: r.expires_at,
            signature: r.signature.try_into().map_err(|_| ())?,
        })
    }
}
struct Shared {
    manager: Arc<BattleManager>,
    admission: Arc<Admission>,
    config: BattleConfig,
    network: NetworkConfig,
    config_hash: Arc<String>,
    definitions: Arc<BTreeMap<String, serde_json::Value>>,
    manage_key: [u8; 32],
    battle_key: [u8; 32],
    pending: PendingRequests,
}
fn secret(path: &Path) -> Result<[u8; 32], Box<dyn std::error::Error>> {
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > 4096 {
        return Err("gateway secret must be a regular file".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.mode() & 0o077 != 0 {
            return Err("gateway secret file must not be accessible by group or others".into());
        }
    }
    let bytes = std::fs::read(path)?;
    let s = std::str::from_utf8(&bytes)?.trim();
    if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("gateway secret must be 64 hexadecimal characters".into());
    }
    Ok(Sha256::digest(s.as_bytes()).into())
}
fn equal(secret: &str, expected: &[u8; 32]) -> bool {
    if secret.len() != 64 {
        return false;
    }
    let hash = Sha256::digest(secret.as_bytes());
    hash.iter().zip(expected).fold(0u8, |v, (a, b)| v | (a ^ b)) == 0
}
async fn first(ws: &mut tokio_tungstenite::WebSocketStream<TcpStream>) -> Option<String> {
    match timeout(Duration::from_secs(5), ws.next()).await {
        Ok(Some(Ok(Message::Text(t)))) => Some(t.to_string()),
        _ => None,
    }
}
async fn reject(ws: &mut tokio_tungstenite::WebSocketStream<TcpStream>) {
    let _ = ws
        .send(Message::Text(Utf8Bytes::from_static(
            "{\"type\":\"error\",\"message\":\"unauthorized_or_invalid\"}",
        )))
        .await;
    let _ = ws.close(None).await;
}
async fn handle(stream: TcpStream, state: Arc<Shared>) {
    let config = WebSocketConfig::default()
        .max_message_size(Some(65536))
        .max_frame_size(Some(65536));
    let Ok(Ok(mut ws)) = timeout(
        Duration::from_secs(5),
        accept_async_with_config(stream, Some(config)),
    )
    .await
    else {
        return;
    };
    let Some(auth) = first(&mut ws)
        .await
        .and_then(|s| serde_json::from_str::<GatewayAuth>(&s).ok())
    else {
        reject(&mut ws).await;
        return;
    };
    let valid = auth.r#type == "gateway_auth"
        && match auth.role.as_str() {
            "management" => equal(&auth.secret, &state.manage_key),
            "battle" => equal(&auth.secret, &state.battle_key),
            _ => false,
        };
    if !valid {
        reject(&mut ws).await;
        return;
    }
    let Some(body) = first(&mut ws).await else {
        reject(&mut ws).await;
        return;
    };
    if auth.role == "management" {
        if serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .is_some_and(|v| v.get("type").and_then(|x| x.as_str()) == Some("battle_status"))
        {
            let Some(request) = serde_json::from_str::<WireBattleStatus>(&body).ok() else {
                reject(&mut ws).await;
                return;
            };
            if request.r#type != "battle_status" {
                reject(&mut ws).await;
                return;
            }
            if let Some(instance) = state.manager.get(&request.battle_id) {
                let receiver = instance.subscribe();
                let (result, tick) = {
                    let snapshot = receiver.borrow();
                    (snapshot.result(), snapshot.tick)
                };
                let _=ws.send(Message::Text(serde_json::json!({"type":"battle_status","battle_id":request.battle_id,"phase":instance.phase(),"result":result,"tick":tick}).to_string().into())).await;
            } else {
                let _ = ws
                    .send(Message::Text(
                        serde_json::json!({"type":"battle_not_found"})
                            .to_string()
                            .into(),
                    ))
                    .await;
            }
            let _ = ws.close(None).await;
            return;
        }
        if let Ok(request) = serde_json::from_str::<WireCodeRedeem>(&body) {
            if request.r#type != "redeem_code" {
                reject(&mut ws).await;
                return;
            }
            let Ok(registration) = request.registration.try_into() else {
                reject(&mut ws).await;
                return;
            };
            let Ok(proof): Result<[u8; 64], _> = request.proof.try_into() else {
                reject(&mut ws).await;
                return;
            };
            let code_hash: [u8; 32] = Sha256::digest(&request.code).into();
            if crate::authorization::verify_online_proof(
                &registration,
                &request.request_id,
                &request.message,
                &code_hash,
                &proof,
            )
            .is_err()
            {
                reject(&mut ws).await;
                return;
            }
            let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
                reject(&mut ws).await;
                return;
            };
            let result = state.admission.redeem_code(
                &request.code,
                &request.request_id,
                registration,
                now.as_secs(),
            );
            let response = if result.is_ok() {
                serde_json::json!({"type":"code_redeemed"})
            } else {
                serde_json::json!({"type":"code_rejected"})
            };
            let _ = ws.send(Message::Text(response.to_string().into())).await;
            let _ = ws.close(None).await;
            return;
        }
        if let Ok(request) = serde_json::from_str::<WireOnlineSubmit>(&body) {
            if request.r#type != "online_submit" {
                reject(&mut ws).await;
                return;
            }
            let Ok(registration): Result<Registration, ()> = request.registration.try_into() else {
                reject(&mut ws).await;
                return;
            };
            if registration.server_id != state.admission.server_id() {
                reject(&mut ws).await;
                return;
            }
            let Ok(proof): Result<[u8; 64], _> = request.proof.try_into() else {
                reject(&mut ws).await;
                return;
            };
            let Ok(message) = crate::authorization::online_message(
                &registration,
                &request.request_id,
                &request.message,
                &[0; 32],
            ) else {
                reject(&mut ws).await;
                return;
            };
            if crate::authorization::verify_online_proof(
                &registration,
                &request.request_id,
                &request.message,
                &[0; 32],
                &proof,
            )
            .is_err()
            {
                reject(&mut ws).await;
                return;
            }
            let fingerprint: [u8; 32] = Sha256::digest(&message).into();
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|t| t.as_secs())
                .unwrap_or(0);
            let outcome = {
                let mut pending = state.pending.lock().unwrap();
                pending.retain(|_, item| {
                    now >= item.created && now.saturating_sub(item.created) < 120
                });
                if let Some(outcome) = state
                    .admission
                    .online_approval(&request.request_id, Some(fingerprint))
                {
                    outcome
                } else if let Some(existing) = pending.get(&request.request_id) {
                    if existing.fingerprint == fingerprint {
                        existing.outcome
                    } else {
                        "rejected"
                    }
                } else if pending.len() >= 256 {
                    "rejected"
                } else {
                    pending.insert(
                        request.request_id,
                        PendingOnline {
                            registration,
                            message: request.message,
                            created: now,
                            fingerprint,
                            outcome: "pending",
                        },
                    );
                    "pending"
                }
            };
            let _ = ws
                .send(Message::Text(
                    serde_json::json!({"type":"online_status","status":outcome})
                        .to_string()
                        .into(),
                ))
                .await;
            let _ = ws.close(None).await;
            return;
        }
        if let Ok(request) = serde_json::from_str::<WireOnlineStatus>(&body) {
            if request.r#type != "online_status" {
                reject(&mut ws).await;
                return;
            }
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|t| t.as_secs())
                .unwrap_or(0);
            let outcome = {
                let pending = state.pending.lock().unwrap();
                request
                    .pair_id
                    .as_deref()
                    .and_then(|pair| {
                        state
                            .admission
                            .redeemed_request_status(&request.request_id, pair)
                    })
                    .or_else(|| match request.pair_id.as_deref() {
                        Some(pair) => state
                            .admission
                            .online_approval_for_pair(&request.request_id, pair),
                        None => state.admission.online_approval(&request.request_id, None),
                    })
                    .unwrap_or_else(|| {
                        pending
                            .get(&request.request_id)
                            .filter(|item| {
                                now >= item.created
                                    && now.saturating_sub(item.created) < 120
                                    && request
                                        .pair_id
                                        .as_deref()
                                        .is_none_or(|pair| pair == item.registration.pair_id)
                            })
                            .map_or("expired", |item| item.outcome)
                    })
            };
            let _ = ws
                .send(Message::Text(
                    serde_json::json!({"type":"online_status","status":outcome})
                        .to_string()
                        .into(),
                ))
                .await;
            let _ = ws.close(None).await;
            return;
        }
        if serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .is_some_and(|v| {
                v.as_object().is_some_and(|o| {
                    o.len() == 1 && o.get("type").and_then(|x| x.as_str()) == Some("server_info")
                })
            })
        {
            let _=ws.send(Message::Text(serde_json::json!({"type":"server_info","software_version":env!("CARGO_PKG_VERSION"),"config_hash":state.config_hash.as_str()}).to_string().into())).await;
            let _ = ws.close(None).await;
            return;
        }
        if serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("type").and_then(|x| x.as_str()).map(str::to_owned))
            .as_deref()
            == Some("revoke_pair")
        {
            let Some(wire) = serde_json::from_str::<WireRevocation>(&body).ok() else {
                reject(&mut ws).await;
                return;
            };
            let _ = &wire.r#type;
            let Ok(revocation): Result<Revocation, ()> = wire.try_into() else {
                reject(&mut ws).await;
                return;
            };
            let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
                reject(&mut ws).await;
                return;
            };
            match state.admission.revoke_signed(&revocation, now.as_secs()) {
                Ok(()) => {
                    let _=ws.send(Message::Text(serde_json::json!({"type":"revocation_confirmed","server_id":revocation.server_id,"pair_id":revocation.pair_id}).to_string().into())).await;
                }
                Err(error) => {
                    let _ = ws
                        .send(Message::Text(
                            serde_json::json!({"type":"revocation_rejected","reason":error})
                                .to_string()
                                .into(),
                        ))
                        .await;
                }
            }
            let _ = ws.close(None).await;
            return;
        }
        if let Ok(req) = serde_json::from_str::<WireRoomAdmission>(&body) {
            if req.r#type != "admit_room" {
                reject(&mut ws).await;
                return;
            }
            let Ok(app) = req.application.try_into() else {
                reject(&mut ws).await;
                return;
            };
            let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
                reject(&mut ws).await;
                return;
            };
            match state.admission.admit_room(
                &state.manager,
                state.config.clone(),
                req.loadouts,
                app,
                now.as_secs(),
            ) {
                Ok((id, instance)) => match instance.issue_tickets(Duration::from_secs(60)) {
                    Ok(tickets) => {
                        let _ = ws.send(Message::Text(serde_json::json!({"type":"battle_admitted","battle_id":id,"tickets":tickets}).to_string().into())).await;
                    }
                    Err(_) => reject(&mut ws).await,
                },
                Err(error) => {
                    let _ = ws
                        .send(Message::Text(
                            serde_json::json!({"type":"admission_rejected","reason":error})
                                .to_string()
                                .into(),
                        ))
                        .await;
                }
            }
            let _ = ws.close(None).await;
            return;
        }
        if let Ok(req) = serde_json::from_str::<WireBattleStatus>(&body) {
            if req.r#type == "cancel_waiting" {
                let cancelled = state.manager.cancel_waiting(&req.battle_id);
                let absent = !cancelled && state.manager.get(&req.battle_id).is_none();
                let _ = ws
                    .send(Message::Text(
                        serde_json::json!({"type":"cancel_result","cancelled":cancelled,"absent":absent})
                            .to_string()
                            .into(),
                    ))
                    .await;
                let _ = ws.close(None).await;
                return;
            }
        }
        if let Ok(req) = serde_json::from_str::<WireDuoAdmission>(&body) {
            if req.r#type != "admit_duo" {
                reject(&mut ws).await;
                return;
            }
            let [a, b, c, d] = req.applications;
            let Ok(apps) =
                (|| Ok::<_, ()>([a.try_into()?, b.try_into()?, c.try_into()?, d.try_into()?]))()
            else {
                reject(&mut ws).await;
                return;
            };
            let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
                reject(&mut ws).await;
                return;
            };
            match state.admission.admit_duo(
                &state.manager,
                state.config.clone(),
                req.loadouts,
                apps,
                now.as_secs(),
            ) {
                Ok((id, instance)) => match instance.issue_duo_tickets(Duration::from_secs(60)) {
                    Ok(tickets) => {
                        let _ = ws.send(Message::Text(serde_json::json!({"type":"battle_admitted","battle_id":id,"tickets":tickets}).to_string().into())).await;
                    }
                    Err(_) => reject(&mut ws).await,
                },
                Err(error) => {
                    let _ = ws
                        .send(Message::Text(
                            serde_json::json!({"type":"admission_rejected","reason":error})
                                .to_string()
                                .into(),
                        ))
                        .await;
                }
            }
            let _ = ws.close(None).await;
            return;
        }
        let Some(req) = serde_json::from_str::<WireAdmission>(&body).ok() else {
            reject(&mut ws).await;
            return;
        };
        if req.r#type != "admit_battle" {
            reject(&mut ws).await;
            return;
        }
        let [one, two] = req.applications;
        let Ok(apps) = (|| Ok::<_, ()>([one.try_into()?, two.try_into()?]))() else {
            reject(&mut ws).await;
            return;
        };
        let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
            reject(&mut ws).await;
            return;
        };
        let result = state.admission.admit(
            &state.manager,
            state.config.clone(),
            req.loadouts,
            apps,
            now.as_secs(),
        );
        match result {
            Ok((id, instance)) => match instance.issue_tickets(Duration::from_secs(60)) {
                Ok(tickets) => {
                    let _=ws.send(Message::Text(serde_json::json!({"type":"battle_admitted","battle_id":id,"tickets":tickets}).to_string().into())).await;
                }
                Err(_) => reject(&mut ws).await,
            },
            Err(error) => {
                let _ = ws
                    .send(Message::Text(
                        serde_json::json!({"type":"admission_rejected","reason":error})
                            .to_string()
                            .into(),
                    ))
                    .await;
            }
        }
        let _ = ws.close(None).await;
        return;
    }
    let Some(join) = serde_json::from_str::<BattleJoin>(&body).ok() else {
        reject(&mut ws).await;
        return;
    };
    let Some(slot) = join.player_slot.checked_sub(1) else {
        reject(&mut ws).await;
        return;
    };
    let Some(instance) = state.manager.get(&join.battle_id) else {
        reject(&mut ws).await;
        return;
    };
    let resume = match join.r#type.as_str() {
        "join_battle" => instance
            .redeem_ticket(slot, &join.ticket)
            .and_then(|_| instance.issue_resume(slot)),
        "resume_battle" if join.version == Some(1) => instance.redeem_resume(slot, &join.ticket),
        _ => Err("invalid_session"),
    };
    let Ok(resume) = resume else {
        reject(&mut ws).await;
        return;
    };
    let snapshots = instance.subscribe();
    serve_connection(
        ws,
        slot,
        ConnectionTarget::Managed(instance, resume),
        snapshots,
        state.network.clone(),
        state.config_hash.clone(),
        state.definitions.clone(),
        state.config.mana_min,
    )
    .await;
}
pub(crate) async fn run(
    config: BattleConfig,
    network: NetworkConfig,
    hash: Arc<String>,
    definitions: Arc<BTreeMap<String, serde_json::Value>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let id = std::env::var("CG_MANAGED_SERVER_ID")?;
    let ledger = std::env::var("CG_MANAGED_AUTH_LEDGER")?;
    #[cfg(unix)]
    let admin_path = std::env::var("CG_MANAGED_ADMIN_SOCKET")?;
    let a = std::env::var("CG_MANAGED_MANAGEMENT_SECRET_FILE")?;
    let b = std::env::var("CG_MANAGED_BATTLE_SECRET_FILE")?;
    let manage_key = secret(Path::new(&a))?;
    let battle_key = secret(Path::new(&b))?;
    if manage_key == battle_key {
        return Err("gateway role secrets must differ".into());
    }
    let capacity = std::env::var("CG_MANAGED_CAPACITY")
        .unwrap_or_else(|_| "2".into())
        .parse::<usize>()?;
    let wait = std::env::var("CG_MANAGED_WAIT_SECONDS")
        .unwrap_or_else(|_| "60".into())
        .parse::<u64>()?;
    let result_wait = std::env::var("CG_MANAGED_RESULT_SECONDS")
        .unwrap_or_else(|_| "300".into())
        .parse::<u64>()?;
    if wait == 0 || result_wait == 0 {
        return Err("waiting and result timeouts must be positive".into());
    }
    let manager =
        Arc::new(BattleManager::new(capacity, network.clone()).map_err(std::io::Error::other)?);
    let mut admission =
        Admission::open(id.clone(), Path::new(&ledger)).map_err(std::io::Error::other)?;
    if let Ok(directory) = std::env::var("CG_AUTH_PACKAGE_DIR") {
        let mut seen = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if !entry.file_type()?.is_file() {
                return Err("invalid authorization package file".into());
            }
            let raw = std::fs::read(&path)?;
            if raw.len() > 65536 {
                return Err("authorization package too large".into());
            }
            let wire: WireRegistration = serde_json::from_slice(&raw)?;
            if !seen.insert(wire.pair_id.clone()) {
                return Err("duplicate authorization package".into());
            }
            let registration: Registration = wire
                .try_into()
                .map_err(|_| "invalid authorization package")?;
            admission
                .validate_package(&registration)
                .map_err(std::io::Error::other)?;
        }
        admission.set_package_filter(seen);
    }
    let admission = Arc::new(admission);
    let bind = std::env::var("CG_MANAGED_BIND").unwrap_or_else(|_| "127.0.0.1:9601".into());
    let listener = TcpListener::bind(&bind).await?;
    let admin_tcp = match std::env::var("CG_MANAGED_ADMIN_TCP_PORT") {
        Ok(port) => {
            let port: u16 = port.parse()?;
            if port == 0 {
                return Err("invalid local admin port".into());
            }
            let instance = decode_admin_hex::<16>(&std::env::var("CG_MANAGED_ADMIN_INSTANCE")?)?;
            let secret = decode_admin_hex::<32>(&std::env::var("CG_MANAGED_ADMIN_CREDENTIAL")?)?;
            Some((
                TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?,
                instance,
                secret,
            ))
        }
        Err(std::env::VarError::NotPresent) => {
            if std::env::var_os("CG_MANAGED_ADMIN_INSTANCE").is_some()
                || std::env::var_os("CG_MANAGED_ADMIN_CREDENTIAL").is_some()
            {
                return Err("incomplete local admin configuration".into());
            }
            None
        }
        Err(error) => return Err(error.into()),
    };
    #[cfg(windows)]
    if admin_tcp.is_none() {
        return Err("local admin TCP is required on Windows".into());
    }
    #[cfg(unix)]
    let admin_legacy = if admin_tcp.is_none() {
        Some(admin_socket(Path::new(&admin_path))?)
    } else {
        None
    };
    let state = Arc::new(Shared {
        manager: manager.clone(),
        admission,
        config,
        network,
        config_hash: hash,
        definitions,
        manage_key,
        battle_key,
        pending: Arc::new(Mutex::new(BTreeMap::new())),
    });
    if let Some((listener, instance, secret)) = admin_tcp {
        tokio::spawn(serve_admin_tcp(
            listener,
            instance,
            secret,
            state.admission.clone(),
            id.clone(),
            state.pending.clone(),
        ));
    }
    #[cfg(unix)]
    if let Some((listener, guard)) = admin_legacy {
        tokio::spawn(serve_admin(
            listener,
            guard,
            state.admission.clone(),
            id,
            state.pending.clone(),
        ));
    }
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            interval.tick().await;
            manager.expire_waiting(Duration::from_secs(wait));
            manager.expire_finished(Duration::from_secs(result_wait));
            manager.expire_disconnected(Duration::from_secs(30));
        }
    });
    println!("Managed server listening on {bind}");
    loop {
        let (stream, _) = listener.accept().await?;
        tokio::spawn(handle(stream, state.clone()));
    }
}

#[cfg(all(test, unix))]
mod admin_socket_tests {
    use super::*;
    #[test]
    fn refuses_untrusted_socket_without_lock() {
        let dir = std::env::temp_dir().join(format!("cg-admin-{:016x}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("admin.sock");
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        drop(listener);
        assert!(admin_socket(&path).is_err());
        assert!(path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[tokio::test]
    async fn exclusive_and_recovers_owned_stale_socket() {
        let dir = std::env::temp_dir().join(format!("cg-admin-{:016x}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("admin.sock");
        let (listener, guard) = admin_socket(&path).unwrap();
        assert!(admin_socket(&path).is_err());
        drop(listener);
        drop(guard);
        let (listener, guard) = admin_socket(&path).unwrap();
        drop(listener);
        drop(guard);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
