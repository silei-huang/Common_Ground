#[path = "../src/authorization.rs"]
mod authorization;
use authorization::{Application, Registration};
use ed25519_dalek::{Signer, SigningKey};
fn hex(v: &[u8]) -> String {
    v.iter().map(|b| format!("{b:02x}")).collect()
}
fn main() {
    let a = SigningKey::from_bytes(&[1; 32]);
    let b = SigningKey::from_bytes(&[2; 32]);
    let reg = Registration {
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
    let regmsg = authorization::registration_message(&reg).unwrap();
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
    let msg = authorization::application_message(&app).unwrap();
    app.a_signature = a.sign(&msg).to_bytes();
    let ctrl = authorization::controller_message(&app).unwrap();
    let slots: Vec<_> = (3..=4)
        .map(|slot| {
            let mut next = app.clone();
            next.player_slot = slot;
            hex(&authorization::application_message(&next).unwrap())
        })
        .collect();
    println!(
        "{}",
        serde_json::json!({"duo_slots":slots,"a_public":hex(&reg.a_public),"b_public":hex(&reg.b_public),"registration":hex(&regmsg),"registration_a":hex(&a.sign(&regmsg).to_bytes()),"registration_b":hex(&b.sign(&regmsg).to_bytes()),"application":hex(&msg),"application_a":hex(&app.a_signature),"controller":hex(&ctrl),"controller_b":hex(&b.sign(&ctrl).to_bytes())})
    );
}
