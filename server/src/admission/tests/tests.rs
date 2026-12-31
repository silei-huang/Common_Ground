use super::*;
use crate::{battle::LoadoutCard, network::NetworkConfig};
use ed25519_dalek::{Signer, SigningKey};
fn loadout() -> PlayerLoadout {
    PlayerLoadout {
        cards: [
            "disarming",
            "spell_copy",
            "circling_birds",
            "biting_cat",
            "random_lightning",
            "flying_broomstick",
            "exploding_sand",
            "speed_increasing_spell",
        ]
        .into_iter()
        .map(|kind| LoadoutCard {
            kind: kind.into(),
            level: 18,
        })
        .collect(),
        companions: vec![],
        echo: None,
    }
}
fn signed() -> (Registration, [Application; 2], [PlayerLoadout; 2]) {
    let a = SigningKey::from_bytes(&[1; 32]);
    let b = SigningKey::from_bytes(&[2; 32]);
    let mut reg = Registration {
        pair_id: "pair".into(),
        server_id: "S1".into(),
        a_public: a.verifying_key().to_bytes(),
        b_public: b.verifying_key().to_bytes(),
        version: 1,
        a_signature: [0; 64],
        b_signature: [0; 64],
        server_approved: true,
        revoked: false,
    };
    let m = authorization::registration_message(&reg).unwrap();
    reg.a_signature = a.sign(&m).to_bytes();
    reg.b_signature = b.sign(&m).to_bytes();
    let loads = [loadout(), loadout()];
    let hash = Sha256::digest(serde_json::to_vec(&loads[0]).unwrap()).into();
    let make = |slot: u8| {
        let mut x = Application {
            server_id: "S1".into(),
            room_id: "room".into(),
            request_id: "req".into(),
            player_slot: slot,
            pair_id: "pair".into(),
            config_hash: hash,
            nonce: [slot; 32],
            issued_at: 100,
            expires_at: 160,
            a_signature: [0; 64],
            b_signature: [0; 64],
        };
        x.a_signature = a
            .sign(&authorization::application_message(&x).unwrap())
            .to_bytes();
        x.b_signature = b
            .sign(&authorization::controller_message(&x).unwrap())
            .to_bytes();
        x
    };
    (reg, [make(1), make(2)], loads)
}
#[tokio::test]
async fn duo_requires_four_valid_bound_signed_applications() {
    let manager = BattleManager::new(
        2,
        NetworkConfig {
            per_player_queue: 8,
            total_queue: 16,
            snapshot_window: 8,
            ack_timeout_ms: 15000,
        },
    )
    .unwrap();
    let registry = Admission::new("S1".into()).unwrap();
    let loads: [PlayerLoadout; 4] = std::array::from_fn(|_| loadout());
    let hash: [u8; 32] = Sha256::digest(serde_json::to_vec(&loads[0]).unwrap()).into();
    let apps: [Application; 4] = std::array::from_fn(|i| {
        let a = SigningKey::from_bytes(&[(i + 1) as u8; 32]);
        let b = SigningKey::from_bytes(&[(i + 11) as u8; 32]);
        let mut reg = Registration {
            pair_id: format!("pair{i}"),
            server_id: "S1".into(),
            a_public: a.verifying_key().to_bytes(),
            b_public: b.verifying_key().to_bytes(),
            version: 1,
            a_signature: [0; 64],
            b_signature: [0; 64],
            server_approved: true,
            revoked: false,
        };
        let msg = authorization::registration_message(&reg).unwrap();
        reg.a_signature = a.sign(&msg).to_bytes();
        reg.b_signature = b.sign(&msg).to_bytes();
        registry.approve(reg).unwrap();
        let mut app = Application {
            server_id: "S1".into(),
            room_id: "duo-room".into(),
            request_id: "duo-request".into(),
            player_slot: (i + 1) as u8,
            pair_id: format!("pair{i}"),
            config_hash: hash,
            nonce: [(i + 1) as u8; 32],
            issued_at: 100,
            expires_at: 160,
            a_signature: [0; 64],
            b_signature: [0; 64],
        };
        app.a_signature = a
            .sign(&authorization::application_message(&app).unwrap())
            .to_bytes();
        app.b_signature = b
            .sign(&authorization::controller_message(&app).unwrap())
            .to_bytes();
        app
    });
    let mut duplicate = apps.clone();
    duplicate[1].pair_id = duplicate[0].pair_id.clone();
    assert!(registry
        .admit_duo(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            duplicate,
            120
        )
        .is_err());
    let mut wrong = apps.clone();
    wrong[3].room_id = "other-room".into();
    assert!(matches!(
        registry.admit_duo(&manager, BattleConfig::default(), loads.clone(), wrong, 120),
        Err("request_mismatch")
    ));
    let mut forged = apps.clone();
    forged[2].a_signature[0] ^= 1;
    assert!(registry
        .admit_duo(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            forged,
            120
        )
        .is_err());
    let (id, instance) = registry
        .admit_duo(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            apps.clone(),
            120,
        )
        .unwrap();
    assert_eq!(
        registry
            .admit_duo(
                &manager,
                BattleConfig::default(),
                loads.clone(),
                apps.clone(),
                121
            )
            .unwrap()
            .0,
        id
    );
    assert_eq!(
        instance
            .issue_duo_tickets(Duration::from_secs(60))
            .unwrap()
            .len(),
        4
    );
    // Different clients may hold identical authorization copies; each
    // still signs its own slot and fresh nonce independently.
    let mut shared = apps.clone();
    for (i, app) in shared.iter_mut().enumerate() {
        app.request_id = "shared-pair-request".into();
        app.nonce = [(i + 20) as u8; 32];
        let key_index = if i == 1 { 0 } else { i };
        app.pair_id = format!("pair{key_index}");
        let a = SigningKey::from_bytes(&[(key_index + 1) as u8; 32]);
        let b = SigningKey::from_bytes(&[(key_index + 11) as u8; 32]);
        app.a_signature = a
            .sign(&authorization::application_message(app).unwrap())
            .to_bytes();
        app.b_signature = b
            .sign(&authorization::controller_message(app).unwrap())
            .to_bytes();
    }
    let mut reused_nonce = shared.clone();
    reused_nonce[1].nonce = reused_nonce[0].nonce;
    let a = SigningKey::from_bytes(&[1; 32]);
    let b = SigningKey::from_bytes(&[11; 32]);
    reused_nonce[1].a_signature = a
        .sign(&authorization::application_message(&reused_nonce[1]).unwrap())
        .to_bytes();
    reused_nonce[1].b_signature = b
        .sign(&authorization::controller_message(&reused_nonce[1]).unwrap())
        .to_bytes();
    assert!(matches!(
        registry.admit_duo(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            reused_nonce,
            121
        ),
        Err("nonce_replay")
    ));
    assert!(registry
        .admit_duo(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            shared,
            121
        )
        .is_ok());
    let mut replay = apps.clone();
    for (i, app) in replay.iter_mut().enumerate() {
        app.request_id = "other-request".into();
        let a = SigningKey::from_bytes(&[(i + 1) as u8; 32]);
        let b = SigningKey::from_bytes(&[(i + 11) as u8; 32]);
        app.a_signature = a
            .sign(&authorization::application_message(app).unwrap())
            .to_bytes();
        app.b_signature = b
            .sign(&authorization::controller_message(app).unwrap())
            .to_bytes();
    }
    assert!(matches!(
        registry.admit_duo(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            replay,
            121
        ),
        Err("nonce_replay")
    ));
    registry.revoke("S1", "pair2").unwrap();
    assert!(registry
        .admit_duo(&manager, BattleConfig::default(), loads, apps, 121)
        .is_err());
    assert!(
        manager.get(&id).is_some(),
        "revocation must not stop admitted battle"
    );
}
#[test]
fn one_use_code_is_atomic_idempotent_and_respects_revocation() {
    let admission = Arc::new(Admission::new("S1".into()).unwrap());
    let code = [9u8; 32];
    let digest = Sha256::digest(code).into();
    admission
        .issue_code(digest, "code-1".into(), "test".into(), 100, 200)
        .unwrap();
    let (reg, _, _) = signed();
    let mut tasks = vec![];
    for request in ["one", "two"] {
        let registry = admission.clone();
        let reg = reg.clone();
        tasks.push(std::thread::spawn(move || {
            (request, registry.redeem_code(&code, request, reg, 120))
        }));
    }
    let results: Vec<_> = tasks.into_iter().map(|task| task.join().unwrap()).collect();
    assert_eq!(results.iter().filter(|(_, r)| r.is_ok()).count(), 1);
    let winner = results.iter().find(|(_, r)| r.is_ok()).unwrap().0;
    assert!(admission
        .redeem_code(&code, winner, reg.clone(), 121)
        .is_ok());
    admission.revoke("S1", &reg.pair_id).unwrap();
    assert_eq!(
        admission.redeem_code(&code, winner, reg, 122),
        Err("not_approved")
    );
}
#[test]
fn code_and_redemption_survive_restart_without_reusing_expired_codes() {
    let dir = std::env::temp_dir().join(format!("cg-code-{:016x}", rand::random::<u64>()));
    std::fs::create_dir(&dir).unwrap();
    #[cfg(windows)]
    crate::platform_private::protect_test_directory(&dir).unwrap();
    let path = dir.join("ledger.json");
    let code = [11u8; 32];
    let digest = Sha256::digest(code).into();
    let registry = Admission::initialize("S1".into(), &path).unwrap();
    registry
        .issue_code(digest, "id".into(), "note".into(), 100, 200)
        .unwrap();
    drop(registry);
    let registry = Admission::open("S1".into(), &path).unwrap();
    let (reg, _, _) = signed();
    registry
        .redeem_code(&code, "request", reg.clone(), 120)
        .unwrap();
    drop(registry);
    let registry = Admission::open("S1".into(), &path).unwrap();
    assert!(registry
        .redeem_code(&code, "request", reg.clone(), 121)
        .is_ok());
    assert_eq!(
        registry.redeem_code(&code, "other", reg.clone(), 121),
        Err("code_already_used")
    );
    let expired = [12u8; 32];
    registry
        .issue_code(
            Sha256::digest(expired).into(),
            "expired".into(),
            "".into(),
            121,
            122,
        )
        .unwrap();
    assert_eq!(
        registry.redeem_code(&expired, "later", reg, 122),
        Err("invalid_code")
    );
    drop(registry);
    std::fs::remove_dir_all(dir).unwrap();
}
#[tokio::test]
async fn one_room_authorization_binds_both_loadouts_and_cancel_is_single_use() {
    let net = NetworkConfig {
        per_player_queue: 8,
        total_queue: 16,
        snapshot_window: 8,
        ack_timeout_ms: 15000,
    };
    let manager = BattleManager::new(2, net).unwrap();
    let mut registry = Admission::new("S1".into()).unwrap();
    let (reg, apps, loads) = signed();
    registry.approve(reg).unwrap();
    let mut app = apps[0].clone();
    app.config_hash = Sha256::digest(serde_json::to_vec(&loads).unwrap()).into();
    app.a_signature = SigningKey::from_bytes(&[1; 32])
        .sign(&authorization::application_message(&app).unwrap())
        .to_bytes();
    app.b_signature = SigningKey::from_bytes(&[2; 32])
        .sign(&authorization::controller_message(&app).unwrap())
        .to_bytes();
    registry.set_package_filter(BTreeSet::new());
    assert!(matches!(
        registry.admit_room(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            app.clone(),
            120
        ),
        Err("package_not_enabled")
    ));
    registry.set_package_filter(BTreeSet::from(["pair".to_owned()]));
    let mut forged = app.clone();
    forged.a_signature[0] ^= 1;
    assert!(matches!(
        registry.admit_room(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            forged,
            120
        ),
        Err("invalid_application_signature")
    ));
    let mut expired = app.clone();
    expired.expires_at = 119;
    assert!(matches!(
        registry.admit_room(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            expired,
            120
        ),
        Err("invalid_time")
    ));
    let mut changed = loads.clone();
    changed[1].cards[0].level += 1;
    assert!(matches!(
        registry.admit_room(&manager, BattleConfig::default(), changed, app.clone(), 120),
        Err("config_mismatch")
    ));
    let (id, instance) = registry
        .admit_room(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            app.clone(),
            120,
        )
        .unwrap();
    assert_eq!(
        registry
            .admit_room(
                &manager,
                BattleConfig::default(),
                loads.clone(),
                app.clone(),
                120
            )
            .unwrap()
            .0,
        id
    );
    let mut replay = app.clone();
    replay.request_id = "other".into();
    replay.a_signature = SigningKey::from_bytes(&[1; 32])
        .sign(&authorization::application_message(&replay).unwrap())
        .to_bytes();
    replay.b_signature = SigningKey::from_bytes(&[2; 32])
        .sign(&authorization::controller_message(&replay).unwrap())
        .to_bytes();
    assert!(matches!(
        registry.admit_room(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            replay,
            120
        ),
        Err("nonce_replay")
    ));
    let tickets = instance.issue_tickets(Duration::from_secs(60)).unwrap();
    assert_ne!(tickets[0], tickets[1]);
    assert!(manager.cancel_waiting(&id));
    assert!(instance
        .redeem_ticket(0, tickets[0].as_ref().unwrap())
        .is_err());
    assert!(matches!(
        registry.admit_room(&manager, BattleConfig::default(), loads, app, 120),
        Err("battle_released")
    ));
}
#[test]
fn authorization_package_cannot_approve_or_restore_revoked_pair() {
    let registry = Admission::new("S1".into()).unwrap();
    let (reg, _, _) = signed();
    assert_eq!(registry.validate_package(&reg), Err("package_not_approved"));
    registry.approve(reg.clone()).unwrap();
    assert!(registry.validate_package(&reg).is_ok());
    registry.revoke("S1", "pair").unwrap();
    assert!(registry.validate_package(&reg).is_ok());
    assert_eq!(registry.approve(reg.clone()), Err("registration_exists"));
    assert!(authorization::verify_application(
        &registry.state.lock().unwrap().registrations[&("S1".into(), "pair".into())],
        &signed().1[0],
        120
    )
    .is_err());
}
#[tokio::test]
async fn admission_is_idempotent_and_revocation_blocks_new_allocations() {
    let net = NetworkConfig {
        per_player_queue: 8,
        total_queue: 16,
        snapshot_window: 8,
        ack_timeout_ms: 15000,
    };
    let manager = BattleManager::new(2, net).unwrap();
    let registry = Admission::new("S1".into()).unwrap();
    let (reg, apps, loads) = signed();
    registry.approve(reg).unwrap();
    let (id, _) = registry
        .admit(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            apps.clone(),
            120,
        )
        .unwrap();
    let (id2, _) = registry
        .admit(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            apps.clone(),
            120,
        )
        .unwrap();
    assert_eq!(id, id2);
    let mut tampered = loads.clone();
    tampered[0].cards[0].level = 17;
    assert!(matches!(
        registry.admit(
            &manager,
            BattleConfig::default(),
            tampered,
            apps.clone(),
            120
        ),
        Err("config_mismatch")
    ));
    registry.revoke("S1", "pair").unwrap();
    assert!(registry
        .admit(&manager, BattleConfig::default(), loads, apps, 120)
        .is_err());
    assert!(manager.get(&id).is_some());
}

#[tokio::test]
async fn rejected_capacity_does_not_consume_nonce_and_replay_is_rejected() {
    let net = NetworkConfig {
        per_player_queue: 8,
        total_queue: 16,
        snapshot_window: 8,
        ack_timeout_ms: 15000,
    };
    let manager = BattleManager::new(1, net).unwrap();
    let registry = Admission::new("S1".into()).unwrap();
    let (reg, first, loads) = signed();
    registry.approve(reg).unwrap();
    let (id, _) = registry
        .admit(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            first.clone(),
            120,
        )
        .unwrap();
    let a = SigningKey::from_bytes(&[1; 32]);
    let b = SigningKey::from_bytes(&[2; 32]);
    let mut second = first.clone();
    for app in &mut second {
        app.request_id = "other".into();
        app.a_signature = a
            .sign(&authorization::application_message(app).unwrap())
            .to_bytes();
        app.b_signature = b
            .sign(&authorization::controller_message(app).unwrap())
            .to_bytes();
    }
    assert!(matches!(
        registry.admit(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            second.clone(),
            120
        ),
        Err("nonce_replay")
    ));
    for app in &mut second {
        app.nonce = [app.player_slot + 10; 32];
        app.a_signature = a
            .sign(&authorization::application_message(app).unwrap())
            .to_bytes();
        app.b_signature = b
            .sign(&authorization::controller_message(app).unwrap())
            .to_bytes();
    }
    assert!(matches!(
        registry.admit(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            second.clone(),
            120
        ),
        Err("capacity_full")
    ));
    manager.release(&id);
    assert!(registry
        .admit(&manager, BattleConfig::default(), loads, second, 120)
        .is_ok());
}
#[tokio::test]
async fn durable_ledger_reopens_and_retains_revocation_and_replay_state() {
    let dir = std::env::temp_dir().join(format!("cg-ledger-{:016x}", rand::random::<u64>()));
    std::fs::create_dir(&dir).unwrap();
    #[cfg(windows)]
    crate::platform_private::protect_test_directory(&dir).unwrap();
    let path = dir.join("registry.json");
    let manager = BattleManager::new(
        2,
        NetworkConfig {
            per_player_queue: 8,
            total_queue: 16,
            snapshot_window: 8,
            ack_timeout_ms: 15000,
        },
    )
    .unwrap();
    let (reg, apps, loads) = signed();
    let ledger = Admission::initialize("S1".into(), &path).unwrap();
    assert!(matches!(
        Admission::open("S1".into(), &path),
        Err("ledger_locked")
    ));
    ledger.approve(reg).unwrap();
    let (id, _) = ledger
        .admit(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            apps.clone(),
            120,
        )
        .unwrap();
    drop(ledger);
    let ledger = Admission::open("S1".into(), &path).unwrap();
    let (id2, _) = ledger
        .admit(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            apps.clone(),
            120,
        )
        .unwrap();
    assert_eq!(id, id2);
    assert!(matches!(
        ledger.admit(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            apps.clone(),
            119
        ),
        Err("clock_rollback")
    ));
    ledger.revoke("S1", "pair").unwrap();
    drop(ledger);
    let ledger = Admission::open("S1".into(), &path).unwrap();
    assert!(ledger
        .admit(&manager, BattleConfig::default(), loads, apps, 120)
        .is_err());
    assert!(manager.get(&id).is_some());
    drop(ledger);
    std::fs::remove_dir_all(dir).unwrap();
}
#[tokio::test]
async fn ledger_failure_is_fail_closed() {
    let dir = std::env::temp_dir().join(format!("cg-ledger-{:016x}", rand::random::<u64>()));
    std::fs::create_dir(&dir).unwrap();
    #[cfg(windows)]
    crate::platform_private::protect_test_directory(&dir).unwrap();
    let path = dir.join("registry.json");
    let ledger = Admission::initialize("S1".into(), &path).unwrap();
    #[cfg(not(windows))]
    std::fs::remove_dir_all(&dir).unwrap();
    // The Windows implementation intentionally pins the parent directory.
    // A non-delete-sharing reader instead forces the actual replacement to
    // fail, preserving the test's persistence failure and fail-closed contract.
    #[cfg(windows)]
    let blocking_file = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2) // FILE_SHARE_READ | FILE_SHARE_WRITE; no delete sharing
            .open(&path)
            .unwrap()
    };
    let (reg, _, _) = signed();
    assert!(matches!(
        ledger.approve(reg.clone()),
        Err("ledger_unavailable")
    ));
    #[cfg(not(windows))]
    std::fs::create_dir(&dir).unwrap();
    #[cfg(windows)]
    drop(blocking_file);
    assert!(matches!(ledger.approve(reg), Err("ledger_unavailable")));
    drop(ledger);
    std::fs::remove_dir_all(dir).unwrap();
}
#[tokio::test]
async fn restart_rejects_old_request_and_tampered_registration() {
    let dir = std::env::temp_dir().join(format!("cg-ledger-{:016x}", rand::random::<u64>()));
    std::fs::create_dir(&dir).unwrap();
    #[cfg(windows)]
    crate::platform_private::protect_test_directory(&dir).unwrap();
    let path = dir.join("registry.json");
    let net = NetworkConfig {
        per_player_queue: 8,
        total_queue: 16,
        snapshot_window: 8,
        ack_timeout_ms: 15000,
    };
    let manager = BattleManager::new(2, net.clone()).unwrap();
    let (reg, apps, loads) = signed();
    let ledger = Admission::initialize("S1".into(), &path).unwrap();
    ledger.approve(reg).unwrap();
    ledger
        .admit(
            &manager,
            BattleConfig::default(),
            loads.clone(),
            apps.clone(),
            120,
        )
        .unwrap();
    drop(ledger);
    let replacement = BattleManager::new(2, net).unwrap();
    let ledger = Admission::open("S1".into(), &path).unwrap();
    assert!(matches!(
        ledger.admit(&replacement, BattleConfig::default(), loads, apps, 120),
        Err("battle_released")
    ));
    drop(ledger);
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    value["registrations"][0]["a_public"][0] = serde_json::json!(99);
    std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(Admission::open("S1".into(), &path).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
#[cfg(unix)]
#[test]
fn opening_group_writable_ledger_fails_closed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("cg-ledger-{:016x}", rand::random::<u64>()));
    std::fs::create_dir(&dir).unwrap();
    #[cfg(windows)]
    crate::platform_private::protect_test_directory(&dir).unwrap();
    let path = dir.join("registry.json");
    let ledger = Admission::initialize("S1".into(), &path).unwrap();
    drop(ledger);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o620)).unwrap();
    assert!(matches!(
        Admission::open("S1".into(), &path),
        Err("ledger_unsafe_permissions")
    ));
    std::fs::remove_dir_all(dir).unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn revocation_and_admission_are_serialized() {
    for _ in 0..16 {
        let net = NetworkConfig {
            per_player_queue: 8,
            total_queue: 16,
            snapshot_window: 8,
            ack_timeout_ms: 15000,
        };
        let manager = Arc::new(BattleManager::new(1, net).unwrap());
        let registry = Arc::new(Admission::new("S1".into()).unwrap());
        let (reg, apps, loads) = signed();
        registry.approve(reg).unwrap();
        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let (a, m, b, inputs, proofs) = (
            registry.clone(),
            manager.clone(),
            barrier.clone(),
            loads.clone(),
            apps.clone(),
        );
        let create = tokio::spawn(async move {
            b.wait().await;
            a.admit(&m, BattleConfig::default(), inputs, proofs, 120)
                .map(|x| x.0)
        });
        let (a, b) = (registry.clone(), barrier.clone());
        let revoke = tokio::spawn(async move {
            b.wait().await;
            a.revoke("S1", "pair")
        });
        let created = create.await.unwrap();
        assert!(revoke.await.unwrap().is_ok());
        if let Ok(id) = created {
            assert!(manager.get(&id).is_some());
        }
        assert!(registry
            .admit(&manager, BattleConfig::default(), loads, apps, 120)
            .is_err());
    }
}
