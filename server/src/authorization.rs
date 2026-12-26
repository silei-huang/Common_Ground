//! Cryptographic verification primitives used by authorization admission.
//! Canonical messages use a fixed domain, big-endian lengths and integers.
use ed25519_dalek::{Signature, VerifyingKey};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registration {
    pub pair_id: String,
    pub server_id: String,
    pub a_public: [u8; 32],
    pub b_public: [u8; 32],
    pub version: u32,
    pub a_signature: [u8; 64],
    pub b_signature: [u8; 64],
    /// Must come from a trusted local server-side approval store.
    pub server_approved: bool,
    pub revoked: bool,
}
#[derive(Clone, Debug)]
pub struct Application {
    pub server_id: String,
    pub room_id: String,
    pub request_id: String,
    pub player_slot: u8,
    pub pair_id: String,
    pub config_hash: [u8; 32],
    pub nonce: [u8; 32],
    pub issued_at: u64,
    pub expires_at: u64,
    pub a_signature: [u8; 64],
    pub b_signature: [u8; 64],
}
#[derive(Clone, Debug)]
pub struct Revocation {
    pub server_id: String,
    pub pair_id: String,
    pub actor: u8,
    pub nonce: [u8; 32],
    pub issued_at: u64,
    pub expires_at: u64,
    pub signature: [u8; 64],
}
pub fn revocation_message(r: &Revocation) -> Result<Vec<u8>, &'static str> {
    let mut out = b"CommonGround\0M5.4\0revocation\0v1\0".to_vec();
    field(&mut out, &r.server_id)?;
    field(&mut out, &r.pair_id)?;
    if !matches!(r.actor, 1 | 2) {
        return Err("invalid_actor");
    }
    out.push(r.actor);
    out.extend_from_slice(&r.nonce);
    out.extend_from_slice(&r.issued_at.to_be_bytes());
    out.extend_from_slice(&r.expires_at.to_be_bytes());
    Ok(out)
}
pub fn verify_revocation(reg: &Registration, r: &Revocation, now: u64) -> Result<(), &'static str> {
    let mut original = reg.clone();
    original.revoked = false;
    verify_registration(&original)?;
    if r.server_id != reg.server_id || r.pair_id != reg.pair_id {
        return Err("pair_mismatch");
    }
    if r.issued_at > now
        || now >= r.expires_at
        || r.expires_at.saturating_sub(r.issued_at) > 120
        || r.nonce == [0; 32]
    {
        return Err("invalid_time_or_nonce");
    }
    let message = revocation_message(r)?;
    let key = if r.actor == 1 {
        &reg.a_public
    } else {
        &reg.b_public
    };
    if !verify(key, &message, &r.signature) {
        return Err("invalid_revocation_signature");
    }
    Ok(())
}
fn field(out: &mut Vec<u8>, s: &str) -> Result<(), &'static str> {
    if s.is_empty() || s.len() > 256 {
        return Err("invalid_identifier");
    }
    out.extend_from_slice(&(s.len() as u32).to_be_bytes());
    out.extend_from_slice(s.as_bytes());
    Ok(())
}
pub fn registration_message(reg: &Registration) -> Result<Vec<u8>, &'static str> {
    let mut out = b"CommonGround\0M5.4\0registration\0v1\0".to_vec();
    field(&mut out, &reg.pair_id)?;
    field(&mut out, &reg.server_id)?;
    out.extend_from_slice(&reg.version.to_be_bytes());
    out.extend_from_slice(&reg.a_public);
    out.extend_from_slice(&reg.b_public);
    Ok(out)
}
pub fn application_message(app: &Application) -> Result<Vec<u8>, &'static str> {
    let mut out = b"CommonGround\0M5.4\0application\0v1\0".to_vec();
    field(&mut out, &app.server_id)?;
    field(&mut out, &app.room_id)?;
    field(&mut out, &app.request_id)?;
    if !(1..=4).contains(&app.player_slot) {
        return Err("invalid_slot");
    }
    out.push(app.player_slot);
    field(&mut out, &app.pair_id)?;
    out.extend_from_slice(&app.config_hash);
    out.extend_from_slice(&app.nonce);
    out.extend_from_slice(&app.issued_at.to_be_bytes());
    out.extend_from_slice(&app.expires_at.to_be_bytes());
    Ok(out)
}
pub fn controller_message(app: &Application) -> Result<Vec<u8>, &'static str> {
    let mut out = b"CommonGround\0M5.4\0controller-approval\0v1\0".to_vec();
    out.extend_from_slice(&application_message(app)?);
    out.extend_from_slice(&app.a_signature);
    Ok(out)
}
/// Bind an online registration proof to its request, message and optional code hash.
pub fn online_message(
    reg: &Registration,
    request: &str,
    message: &str,
    code_hash: &[u8; 32],
) -> Result<Vec<u8>, &'static str> {
    if message.chars().count() > 200 || message.chars().any(char::is_control) {
        return Err("invalid_message");
    }
    let mut out = b"CommonGround\0M5.13\0online\0v1\0".to_vec();
    field(&mut out, request)?;
    let text = message.as_bytes();
    out.extend_from_slice(&(text.len() as u32).to_be_bytes());
    out.extend_from_slice(text);
    out.extend_from_slice(code_hash);
    out.extend_from_slice(&registration_message(reg)?);
    out.extend_from_slice(&reg.a_signature);
    out.extend_from_slice(&reg.b_signature);
    Ok(out)
}
pub fn verify_online_proof(
    reg: &Registration,
    request: &str,
    message: &str,
    code_hash: &[u8; 32],
    signature: &[u8; 64],
) -> Result<(), &'static str> {
    verify_registration(reg)?;
    if !verify(
        &reg.a_public,
        &online_message(reg, request, message, code_hash)?,
        signature,
    ) {
        return Err("invalid_online_signature");
    }
    Ok(())
}
fn verify(key: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> bool {
    VerifyingKey::from_bytes(key).is_ok_and(|k| {
        k.verify_strict(message, &Signature::from_bytes(signature))
            .is_ok()
    })
}
pub fn verify_registration(reg: &Registration) -> Result<(), &'static str> {
    if !reg.server_approved || reg.revoked {
        return Err("not_approved");
    }
    if reg.version == 0 {
        return Err("invalid_version");
    }
    if reg.a_public == reg.b_public {
        return Err("keys_must_differ");
    }
    let message = registration_message(reg)?;
    if !verify(&reg.a_public, &message, &reg.a_signature)
        || !verify(&reg.b_public, &message, &reg.b_signature)
    {
        return Err("invalid_registration_signature");
    }
    Ok(())
}
/// Verify signed content only. Caller must atomically check nonce/revocation and allocate.
pub fn verify_application(
    reg: &Registration,
    app: &Application,
    now: u64,
) -> Result<(), &'static str> {
    verify_registration(reg)?;
    if app.server_id != reg.server_id || app.pair_id != reg.pair_id {
        return Err("pair_mismatch");
    }
    if app.issued_at > now
        || now >= app.expires_at
        || app.expires_at.saturating_sub(app.issued_at) > 120
    {
        return Err("invalid_time");
    }
    if app.nonce == [0; 32] {
        return Err("invalid_nonce");
    }
    let msg = application_message(app)?;
    if !verify(&reg.a_public, &msg, &app.a_signature)
        || !verify(&reg.b_public, &controller_message(app)?, &app.b_signature)
    {
        return Err("invalid_application_signature");
    }
    Ok(())
}
#[cfg(test)]
#[path = "authorization/tests/tests.rs"]
mod tests;
