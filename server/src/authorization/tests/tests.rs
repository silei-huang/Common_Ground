use super::*;
use ed25519_dalek::{Signer, SigningKey};
#[test]
fn strict_pair_binding_tampering_expiry_and_revocation() {
    // Deterministic test-only keys, never used as production credentials.
    let a = SigningKey::from_bytes(&[1; 32]);
    let b = SigningKey::from_bytes(&[2; 32]);
    let wrong = SigningKey::from_bytes(&[3; 32]);
    let mut reg = Registration {
        pair_id: "pair-1".into(),
        server_id: "S1".into(),
        a_public: a.verifying_key().to_bytes(),
        b_public: b.verifying_key().to_bytes(),
        version: 1,
        a_signature: [0; 64],
        b_signature: [0; 64],
        server_approved: true,
        revoked: false,
    };
    let msg = registration_message(&reg).unwrap();
    reg.a_signature = a.sign(&msg).to_bytes();
    reg.b_signature = b.sign(&msg).to_bytes();
    let mut app = Application {
        server_id: "S1".into(),
        room_id: "room".into(),
        request_id: "request".into(),
        player_slot: 1,
        pair_id: "pair-1".into(),
        config_hash: [7; 32],
        nonce: [8; 32],
        issued_at: 100,
        expires_at: 160,
        a_signature: [0; 64],
        b_signature: [0; 64],
    };
    app.a_signature = a.sign(&application_message(&app).unwrap()).to_bytes();
    app.b_signature = b.sign(&controller_message(&app).unwrap()).to_bytes();
    assert!(verify_application(&reg, &app, 120).is_ok());
    let mut changed = app.clone();
    changed.config_hash[0] ^= 1;
    assert!(verify_application(&reg, &changed, 120).is_err());
    changed = app.clone();
    changed.b_signature = wrong
        .sign(&controller_message(&changed).unwrap())
        .to_bytes();
    assert!(verify_application(&reg, &changed, 120).is_err());
    assert!(verify_application(&reg, &app, 160).is_err());
    let mut revoked = reg.clone();
    revoked.revoked = true;
    assert!(verify_application(&revoked, &app, 120).is_err());
    revoked = reg.clone();
    revoked.b_public = wrong.verifying_key().to_bytes();
    assert!(verify_application(&revoked, &app, 120).is_err());
}
