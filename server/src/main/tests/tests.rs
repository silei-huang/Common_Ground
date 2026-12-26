use super::*;
#[tokio::test]
async fn duo_managed_socket_accepts_four_distinct_slots_and_keeps_private_snapshots() {
    use battle::{LoadoutCard, PlayerLoadout};
    struct SpeedFixture;
    impl battle::State for SpeedFixture {
        fn grade(&self) -> battle::Grade {
            battle::Grade(1)
        }
        fn step(&self, _: battle::StateId, _: &battle::BattleView<'_>) -> battle::Outcome {
            let operations = [1.3, 0.4, 1.5, 1.65]
                .into_iter()
                .enumerate()
                .map(|(i, multiplier)| battle::TargetOperation {
                    target: battle::StateId(i as u64 + 1),
                    operation: battle::Modification::Register {
                        id: 0,
                        value: attributes::Modifier::GroupedMoveSpeed {
                            group: ("test", 0),
                            multiplier,
                        },
                        control: false,
                    },
                })
                .collect();
            battle::Outcome {
                operations,
                ..Default::default()
            }
        }
        fn apply_update(&mut self, _: Box<dyn std::any::Any + Send>) {}
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
    }
    let net = network::NetworkConfig {
        per_player_queue: 8,
        total_queue: 16,
        snapshot_window: 8,
        ack_timeout_ms: 15000,
    };
    let manager = Arc::new(battle_manager::BattleManager::new(1, net.clone()).unwrap());
    let loadout = || PlayerLoadout {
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
    };
    let mut battle = battle::Battle::with_duo_loadouts(
        BattleConfig::default(),
        std::array::from_fn(|_| loadout()),
    )
    .unwrap();
    battle.insert_initial(Box::new(SpeedFixture));
    let (id, instance) = manager.create_test_duo(battle).unwrap();
    let tickets = instance.issue_duo_tickets(Duration::from_secs(20)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let m = manager.clone();
    let n = net.clone();
    let server = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(managed_connection(
                stream,
                m.clone(),
                n.clone(),
                Arc::new(String::new()),
                Arc::new(Default::default()),
                0.,
            ));
        }
    });
    let mut clients = Vec::new();
    for slot in 0..4 {
        let mut ws = tokio_tungstenite::connect_async(format!("ws://{addr}"))
            .await
            .unwrap()
            .0;
        ws.send(Message::Text(serde_json::json!({"type":"join_battle","battle_id":id,"player_slot":slot+1,"ticket":tickets[slot]}).to_string().into())).await.unwrap();
        let welcome: serde_json::Value =
            serde_json::from_str(&ws.next().await.unwrap().unwrap().into_text().unwrap()).unwrap();
        assert_eq!(welcome["player_id"], slot + 1);
        if slot < 3 {
            assert_eq!(instance.phase(), battle_manager::Phase::Waiting);
        }
        clients.push(ws);
    }
    assert_eq!(instance.phase(), battle_manager::Phase::Running);
    for (slot, client) in clients.iter_mut().enumerate() {
        let (x, y) = if slot % 2 == 0 {
            (100., if slot == 0 { 50. } else { 120. })
        } else {
            (150., if slot == 1 { 50. } else { 120. })
        };
        client
            .send(Message::Text(
                serde_json::json!({"type":"move","x":x,"y":y})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
    }
    tokio::time::sleep(Duration::from_millis(120)).await;
    for (slot, client) in clients.iter_mut().enumerate() {
        let mut seen = false;
        for _ in 0..20 {
            let Some(Ok(Message::Text(text))) =
                tokio::time::timeout(Duration::from_secs(2), client.next())
                    .await
                    .unwrap()
            else {
                continue;
            };
            let value: serde_json::Value = serde_json::from_str(&text).unwrap();
            if value["type"] == "snapshot" {
                assert_eq!(value["mode"], "duo");
                assert_eq!(value["players"].as_array().unwrap().len(), 4);
                assert!(value["private"].is_object());
                if value["tick"].as_u64().unwrap() > 2 {
                    for (id, multiplier) in [(1, 1.3), (2, 0.4), (3, 1.5), (4, 1.65)] {
                        let player = value["players"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|p| p["id"] == id)
                            .unwrap();
                        assert_eq!(player["effects"]["move_speed_multiplier"], multiplier);
                    }
                    let player = value["players"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|p| p["id"] == slot + 1)
                        .unwrap();
                    let x = player["position"]["x"].as_f64().unwrap();
                    assert!(
                        if slot % 2 == 0 { x > 40. } else { x < 210. },
                        "slot {slot} did not move: {x}"
                    );
                    seen = true;
                    break;
                }
            }
        }
        assert!(seen, "slot {slot} missing snapshot");
    }
    server.abort();
}
#[tokio::test]
async fn duo_four_sockets_observe_terminal_result_and_next_battle_starts() {
    use battle::{LoadoutCard, PlayerLoadout};
    let net = network::NetworkConfig {
        per_player_queue: 8,
        total_queue: 16,
        snapshot_window: 8,
        ack_timeout_ms: 15000,
    };
    let manager = Arc::new(battle_manager::BattleManager::new(1, net.clone()).unwrap());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let m = manager.clone();
    let n = net.clone();
    let server = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(managed_connection(
                stream,
                m.clone(),
                n.clone(),
                Arc::new(String::new()),
                Arc::new(Default::default()),
                0.,
            ));
        }
    });
    let loadout = || PlayerLoadout {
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
    };
    for _ in 0..2 {
        let mut config = BattleConfig::default();
        config.duo.sudden_death_start = 0.2;
        config.sudden_death_initial_ratio = 2.;
        let (id, instance) = manager
            .create_duo(config, std::array::from_fn(|_| loadout()))
            .unwrap();
        let tickets = instance.issue_duo_tickets(Duration::from_secs(20)).unwrap();
        let mut clients = Vec::new();
        for slot in 0..4 {
            let mut ws = tokio_tungstenite::connect_async(format!("ws://{addr}"))
                .await
                .unwrap()
                .0;
            ws.send(Message::Text(serde_json::json!({"type":"join_battle","battle_id":id,"player_slot":slot+1,"ticket":tickets[slot]}).to_string().into())).await.unwrap();
            let welcome: serde_json::Value =
                serde_json::from_str(&ws.next().await.unwrap().unwrap().into_text().unwrap())
                    .unwrap();
            assert_eq!(welcome["player_id"], slot + 1);
            clients.push(ws);
        }
        let mut tasks = Vec::new();
        for mut ws in clients {
            tasks.push(tokio::spawn(async move {
                loop {
                    let msg = tokio::time::timeout(Duration::from_secs(4), ws.next())
                        .await
                        .unwrap()
                        .unwrap()
                        .unwrap();
                    let Message::Text(text) = msg else { continue };
                    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
                    if v["type"] != "snapshot" {
                        continue;
                    }
                    ws.send(Message::Text(
                        serde_json::json!({"type":"ack","seq":v["seq"],"token":v["ack_token"]})
                            .to_string()
                            .into(),
                    ))
                    .await
                    .unwrap();
                    if !v["result"].is_null() {
                        assert_eq!(v["result"]["outcome"], "team_winner");
                        assert_eq!(v["result"]["team"], "a");
                        assert!(v["private"].is_object());
                        break;
                    }
                }
            }));
        }
        for task in tasks {
            task.await.unwrap();
        }
        assert!(manager.release(&id));
    }
    server.abort();
}
#[tokio::test]
async fn managed_websockets_require_scoped_tickets_and_isolate_battles() {
    use battle::{LoadoutCard, PlayerLoadout};
    let config = BattleConfig::default();
    let network = network::NetworkConfig {
        per_player_queue: 8,
        total_queue: 16,
        snapshot_window: 8,
        ack_timeout_ms: 15000,
    };
    let manager = Arc::new(battle_manager::BattleManager::new(2, network.clone()).unwrap());
    let loadout = || PlayerLoadout {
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
    };
    let (id, a) = manager
        .create(config.clone(), [loadout(), loadout()])
        .unwrap();
    let (other, b) = manager
        .create(config.clone(), [loadout(), loadout()])
        .unwrap();
    let ta = a.issue_tickets(Duration::from_secs(10)).unwrap();
    let tb = b.issue_tickets(Duration::from_secs(10)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let m = manager.clone();
    let n = network.clone();
    let server = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(managed_connection(
                stream,
                m.clone(),
                n.clone(),
                Arc::new(String::new()),
                Arc::new(Default::default()),
                0.,
            ));
        }
    });
    let connect = || async {
        tokio_tungstenite::connect_async(format!("ws://{addr}"))
            .await
            .unwrap()
            .0
    };
    let mut bad = connect().await;
    bad.send(Message::Text(
        serde_json::json!({"type":"join_battle","battle_id":other,"player_slot":1,"ticket":ta[0]})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let error = bad.next().await.unwrap().unwrap().into_text().unwrap();
    assert!(error.contains("unauthorized"));
    let mut clients = Vec::new();
    for (battle_id, tickets) in [(&id, &ta), (&other, &tb)] {
        for slot in 0..2 {
            let mut ws = connect().await;
            ws.send(Message::Text(serde_json::json!({"type":"join_battle","battle_id":battle_id,"player_slot":slot+1,"ticket":tickets[slot]}).to_string().into())).await.unwrap();
            let welcome = ws.next().await.unwrap().unwrap().into_text().unwrap();
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&welcome).unwrap()["player_id"],
                slot + 1
            );
            if battle_id == &id && slot == 0 {
                ws.send(Message::Text(
                    serde_json::json!({"type":"move","x":90,"y":20})
                        .to_string()
                        .into(),
                ))
                .await
                .unwrap();
                tokio::time::sleep(Duration::from_millis(80)).await;
                assert_eq!(a.subscribe().borrow().tick, 0);
            }
            clients.push(ws);
        }
    }
    assert_eq!(a.phase(), battle_manager::Phase::Running);
    assert_eq!(b.phase(), battle_manager::Phase::Running);
    let before = serde_json::to_value(a.subscribe().borrow().for_player(1)).unwrap();
    assert_ne!(before["players"][0]["target"]["x"], 90);
    clients[0]
        .send(Message::Text(
            serde_json::json!({"type":"move","x":70,"y":60})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(120)).await;
    let av = serde_json::to_value(a.subscribe().borrow().for_player(1)).unwrap();
    let bv = serde_json::to_value(b.subscribe().borrow().for_player(1)).unwrap();
    assert_ne!(av["players"][0]["target"], bv["players"][0]["target"]);
    assert!(av["tick"].as_u64().unwrap() > 0);
    assert!(bv["tick"].as_u64().unwrap() > 0);
    for client in [&mut clients[0]] {
        client
            .send(Message::Text(
                serde_json::json!({"type":"snapshot_encoding","encoding":"gzip"})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        client
            .send(Message::Text(
                serde_json::json!({"type":"card_format","format":"ids-v1"})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        client
            .send(Message::Text(
                serde_json::json!({"type":"snapshot_rate","hz":15})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        let mut found = false;
        for _ in 0..12 {
            let msg = tokio::time::timeout(Duration::from_secs(1), client.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let binary = matches!(msg, Message::Binary(_));
            let bytes = match msg {
                Message::Binary(data) => {
                    use std::io::Read;
                    let mut out = Vec::new();
                    flate2::read::GzDecoder::new(data.as_ref())
                        .read_to_end(&mut out)
                        .unwrap();
                    out
                }
                Message::Text(text) => text.as_bytes().to_vec(),
                _ => continue,
            };
            let snapshot: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            if snapshot["type"] == "snapshot" {
                client.send(Message::Text(serde_json::json!({"type":"ack","seq":snapshot["seq"],"token":snapshot["ack_token"]}).to_string().into())).await.unwrap();
                if binary && snapshot["private"]["card_format"] == "ids-v1" {
                    assert!(snapshot["private"]["hand"][0].is_number());
                    found = true;
                    break;
                }
            }
        }
        assert!(found, "managed gzip ID snapshot not observed");
    }
    server.abort();
}
#[test]
fn snapshot_rates_are_exact_integer_divisors() {
    for (hz, ticks) in [
        (60., 1),
        (30., 2),
        (20., 3),
        (15., 4),
        (12., 5),
        (10., 6),
        (7.5, 8),
        (6., 10),
        (5., 12),
        (4., 15),
        (3., 20),
        (2., 30),
        (1., 60),
    ] {
        assert_eq!(snapshot_period(hz), Some(ticks));
    }
    for hz in [0., 7., 8., 7.5001, -1., f64::NAN, f64::INFINITY] {
        assert_eq!(snapshot_period(hz), None);
    }
}
#[test]
fn initial_snapshot_is_from_same_authoritative_battle() {
    let mut battle = Battle::new(BattleConfig::default());
    let initial = serde_json::to_value(battle.snapshot().for_player(1)).unwrap();
    battle.advance_inputs(vec![], 1.0 / 60.0);
    let after = serde_json::to_value(battle.snapshot().for_player(1)).unwrap();
    assert_eq!(initial["private"]["hand"], after["private"]["hand"]);
    assert_eq!(initial["private"]["preview"], after["private"]["preview"]);
    assert_eq!(
        initial["private"]["move_cards"],
        after["private"]["move_cards"]
    );
    assert!(
        after["private"]["mana"].as_f64().unwrap() >= initial["private"]["mana"].as_f64().unwrap()
    );
}
#[tokio::test]
async fn stalled_snapshot_consumer_does_not_block_battle() {
    let q = Arc::new(Mutex::new(network::Commands::default()));
    let (tx, rx) = watch::channel(Battle::new(BattleConfig::default()).snapshot());
    let (stats, _) = watch::channel(TickStats::default());
    let task = tokio::spawn(battle(
        q,
        tx,
        20,
        stats,
        Battle::new(BattleConfig::default()),
    ));
    tokio::time::sleep(Duration::from_millis(180)).await;
    assert!(rx.borrow().tick >= 3);
    task.abort();
}

#[test]
fn move_input_source_is_optional_and_rejects_unknown_values() {
    assert!(matches!(
        serde_json::from_str::<Incoming>(r#"{"type":"move","x":1,"y":2}"#).unwrap(),
        Incoming::Move { source: None, .. }
    ));
    assert!(matches!(
        serde_json::from_str::<Incoming>(r#"{"type":"move","x":1,"y":2,"source":"card_aim"}"#)
            .unwrap(),
        Incoming::Move {
            source: Some(battle::MoveSource::CardAim),
            ..
        }
    ));
    assert!(
        serde_json::from_str::<Incoming>(r#"{"type":"move","x":1,"y":2,"source":"unknown"}"#)
            .is_err()
    );
}
