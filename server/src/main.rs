pub mod admission;
pub mod attack;
pub mod attributes;
pub mod authorization;
pub mod auto_target;
pub mod battle;
pub mod battle_manager;
mod card_wire;
pub mod cards;
pub mod collision;
pub mod geometry;
#[cfg(unix)]
mod lifecycle;
#[cfg(windows)]
#[path = "lifecycle_windows.rs"]
mod lifecycle;
mod local_ipc;
mod managed;
pub mod movement;
pub mod network;
mod platform_fs;
#[cfg(windows)]
mod platform_private;
pub mod player;
pub mod projectile;
pub mod targeting;

use battle::{Battle, BattleConfig, Command, Input, Snapshot};
use futures_util::{SinkExt, StreamExt};
use geometry::Point;
use serde::Deserialize;
use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::watch,
};
use tokio_tungstenite::{
    accept_async_with_config,
    tungstenite::{
        protocol::{Message, WebSocketConfig},
        Utf8Bytes,
    },
};

// Temporary M1 parameters, not final game rules.
const DEFAULT_TICK_HZ: u32 = 60;
const MAX_MESSAGE: usize = 4096;
#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Incoming {
    #[serde(rename = "ack")]
    Ack { seq: u64, token: String },
    #[serde(rename = "card_format")]
    CardFormat {
        format: String,
        #[serde(default)]
        config_hash: Option<String>,
        #[serde(default)]
        effect_dictionary: bool,
    },
    #[serde(rename = "snapshot_encoding")]
    SnapshotEncoding { encoding: String },
    #[serde(rename = "snapshot_rate")]
    SnapshotRate { hz: f64 },
    #[serde(rename = "leave_battle")]
    LeaveBattle { version: u8 },
    #[serde(rename = "rescue")]
    Rescue { target_player: usize },
    #[serde(rename = "move")]
    Move {
        x: f64,
        y: f64,
        #[serde(default)]
        source: Option<battle::MoveSource>,
    },
    #[serde(rename = "cast_card")]
    CastCard {
        card_id: u64,
        x: f64,
        y: f64,
        #[serde(default)]
        target_self: bool,
    },
    #[serde(rename = "cast_companion")]
    CastCompanion { card_id: u64, x: f64, y: f64 },
    #[serde(rename = "auto_cast_card")]
    AutoCastCard { card_id: u64 },
    #[serde(rename = "auto_cast_companion")]
    AutoCastCompanion { card_id: u64 },
}
type Queue = Arc<Mutex<network::Commands>>;

#[derive(Clone, Default)]
struct TickStats {
    hz: f64,
    interval_ms: f64,
    max_interval_ms: f64,
    work_ms: f64,
    max_work_ms: f64,
    commands_last: usize,
    commands_max: usize,
}

fn snapshot_period(hz: f64) -> Option<u64> {
    [
        (60., 1),
        (30., 2),
        (20., 3),
        (15., 4),
    ]
    .into_iter()
    .find_map(|(rate, period)| (hz == rate).then_some(period))
}

async fn battle(
    queue: Queue,
    snapshots: watch::Sender<Snapshot>,
    hz: u32,
    stats: watch::Sender<TickStats>,
    mut state: Battle,
) {
    let tick_seconds = 1.0 / f64::from(hz);
    let mut timer = tokio::time::interval(Duration::from_secs_f64(tick_seconds));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut window_start = Instant::now();
    let mut last_tick: Option<Instant> = None;
    let (mut count, mut interval_count) = (0_u32, 0_u32);
    let (mut interval_sum, mut interval_max, mut work_sum, mut work_max) =
        (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let mut commands_max = 0;
    loop {
        timer.tick().await;
        let start = Instant::now();
        if let Some(previous) = last_tick {
            let ms = start.duration_since(previous).as_secs_f64() * 1000.0;
            interval_sum += ms;
            interval_max = interval_max.max(ms);
            interval_count += 1;
        }
        last_tick = Some(start);
        let commands = {
            let mut q = queue.lock().unwrap();
            q.take()
        };
        let commands_last = commands.len();
        commands_max = commands_max.max(commands_last);
        state.advance_inputs(commands, tick_seconds);
        snapshots.send_replace(state.snapshot());
        let work = start.elapsed().as_secs_f64() * 1000.0;
        count += 1;
        work_sum += work;
        work_max = work_max.max(work);
        let window = window_start.elapsed().as_secs_f64();
        if window >= 5.0 {
            for (player, counts) in state.take_cast_rejections() {
                println!("Cast rejects player={player} mana={} target={} unavailable={} locked={} status={} config={} queue={}", counts[0],counts[1],counts[2],counts[3],counts[4],counts[5],counts[6]);
            }
            stats.send_replace(TickStats {
                hz: if interval_sum > 0.0 {
                    1000.0 * interval_count as f64 / interval_sum
                } else {
                    0.0
                },
                interval_ms: if interval_count == 0 {
                    0.0
                } else {
                    interval_sum / interval_count as f64
                },
                max_interval_ms: interval_max,
                work_ms: work_sum / count as f64,
                max_work_ms: work_max,
                commands_last,
                commands_max,
            });
            window_start = Instant::now();
            count = 0;
            interval_count = 0;
            interval_sum = 0.0;
            interval_max = 0.0;
            work_sum = 0.0;
            work_max = 0.0;
            commands_max = 0;
        }
    }
}
async fn connection(
    stream: TcpStream,
    queue: Queue,
    slots: Arc<Mutex<[bool; 2]>>,
    snapshots: watch::Receiver<Snapshot>,
    cfg: network::NetworkConfig,
    config_hash: Arc<String>,
    definitions: Arc<std::collections::BTreeMap<String, serde_json::Value>>,
    mana_min: f64,
) {
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    let Ok(ws) = accept_async_with_config(stream, Some(config)).await else {
        return;
    };
    let slot = {
        let mut s = slots.lock().unwrap();
        s.iter().position(|used| !used).map(|i| {
            s[i] = true;
            i
        })
    };
    let Some(slot) = slot else {
        let (mut sink, _) = ws.split();
        let _ = sink
            .send(Message::Text(Utf8Bytes::from_static(
                "{\"type\":\"error\",\"message\":\"server_full\"}",
            )))
            .await;
        let _ = sink.close().await;
        return;
    };
    serve_connection(
        ws,
        slot,
        ConnectionTarget::Legacy { queue, slots },
        snapshots,
        cfg,
        config_hash,
        definitions,
        mana_min,
    )
    .await;
}

#[derive(Clone)]
enum ConnectionTarget {
    Legacy {
        queue: Queue,
        slots: Arc<Mutex<[bool; 2]>>,
    },
    Managed(Arc<battle_manager::Instance>, String),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BattleJoin {
    r#type: String,
    battle_id: String,
    player_slot: usize,
    ticket: String,
    #[serde(default)]
    version: Option<u8>,
}

/// Isolated test helper; production requires the gateway-authenticated router.
#[cfg(test)]
async fn managed_connection(
    stream: TcpStream,
    manager: Arc<battle_manager::BattleManager>,
    cfg: network::NetworkConfig,
    config_hash: Arc<String>,
    definitions: Arc<std::collections::BTreeMap<String, serde_json::Value>>,
    mana_min: f64,
) {
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE));
    let Ok(Ok(mut ws)) = tokio::time::timeout(
        Duration::from_secs(5),
        accept_async_with_config(stream, Some(config)),
    )
    .await
    else {
        return;
    };
    let join = match tokio::time::timeout(Duration::from_secs(5), ws.next()).await {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<BattleJoin>(&text).ok(),
        _ => None,
    };
    let accepted = join.and_then(|join| {
        let slot = join.player_slot.checked_sub(1)?;
        let instance = manager.get(&join.battle_id)?;
        let resume = match join.r#type.as_str() {
            "join_battle" => {
                instance.redeem_ticket(slot, &join.ticket).ok()?;
                instance.issue_resume(slot).ok()?
            }
            "resume_battle" if join.version == Some(1) => {
                instance.redeem_resume(slot, &join.ticket).ok()?
            }
            _ => return None,
        };
        Some((slot, instance, resume))
    });
    let Some((slot, instance, resume)) = accepted else {
        let _ = ws
            .send(Message::Text(Utf8Bytes::from_static(
                "{\"type\":\"error\",\"message\":\"unauthorized\"}",
            )))
            .await;
        let _ = ws.close(None).await;
        return;
    };
    let snapshots = instance.subscribe();
    serve_connection(
        ws,
        slot,
        ConnectionTarget::Managed(instance, resume),
        snapshots,
        cfg,
        config_hash,
        definitions,
        mana_min,
    )
    .await;
}
async fn serve_connection(
    ws: tokio_tungstenite::WebSocketStream<TcpStream>,
    slot: usize,
    route: ConnectionTarget,
    snapshots: watch::Receiver<Snapshot>,
    cfg: network::NetworkConfig,
    config_hash: Arc<String>,
    definitions: Arc<std::collections::BTreeMap<String, serde_json::Value>>,
    mana_min: f64,
) {
    let (mut sink, mut source) = ws.split();
    let player = slot + 1;
    let welcome = match &route {
        ConnectionTarget::Managed(_, resume) => {
            serde_json::json!({"type":"welcome","player_id":player,"resume_token":resume,"self_target":true})
        }
        ConnectionTarget::Legacy { .. } => serde_json::json!({"type":"welcome","player_id":player,"self_target":true}),
    }
    .to_string();
    if sink.send(Message::Text(welcome.into())).await.is_err() {
        route.disconnect(slot);
        return;
    }
    let mut updates = snapshots;
    let (rate_tx, mut rate_rx) = watch::channel(1_u64);
    let (encoding_tx, encoding_rx) = watch::channel(false);
    let (card_tx, card_rx) = watch::channel(false);
    let cards = Arc::new(Mutex::new(card_wire::CardWire::new(
        (*definitions).clone(),
        mana_min,
    )));
    let sender_cards = cards.clone();
    let window = Arc::new(Mutex::new(network::AckWindow::default()));
    let sender_window = window.clone();
    let rtt = Arc::new(Mutex::new(network::RttProbe::default()));
    let sender_rtt = rtt.clone();
    let rtt_enabled = std::env::var("CG_VERBOSE").is_ok_and(|value| value == "1");
    let ack_notify = Arc::new(tokio::sync::Notify::new());
    let sender_notify = ack_notify.clone();
    let sender_cfg = cfg.clone();
    let sender_route = route.clone();
    let mut sender = tokio::spawn(async move {
        let mut available = true;
        let mut unsent_projectiles = std::collections::BTreeMap::new();
        let mut skipped = 0_u64;
        let mut last_tick = None;
        let mut latest_tick = None;
        let mut last_report = Instant::now();
        let mut check = tokio::time::interval(Duration::from_millis(100));
        let mut ping = tokio::time::interval(Duration::from_secs(5));
        loop {
            if available
                && last_tick.is_none_or(|last| {
                    let snapshot = updates.borrow();
                    snapshot.tick.saturating_sub(last) >= *rate_rx.borrow()
                        || (snapshot.finished() && snapshot.tick != last)
                })
                && sender_window.lock().unwrap().pending.len() < sender_cfg.snapshot_window
            {
                let mut snapshot = { updates.borrow_and_update().clone() }.for_player(player);
                let compact_cards = *card_rx.borrow();
                if !compact_cards {
                    // Legacy full snapshots cannot acknowledge a geometry dictionary;
                    // keep their original wire shape instead of repeating static data.
                    if let Some(private) = snapshot.private.as_mut() {
                        for card in private
                            .hand
                            .iter_mut()
                            .chain(private.preview.iter_mut())
                            .chain(private.companion.iter_mut())
                        {
                            card.placement = None;
                        }
                    }
                }
                for shot in snapshot.projectiles.drain(..) {
                    unsent_projectiles.insert(shot.id, shot);
                }
                snapshot.projectiles = std::mem::take(&mut unsent_projectiles)
                    .into_values()
                    .collect();
                last_tick = Some(snapshot.tick);
                latest_tick = Some(snapshot.tick);
                let (seq, token) = sender_window.lock().unwrap().record();
                let base_costs = snapshot
                    .private
                    .as_ref()
                    .map(|p| {
                        p.hand
                            .iter()
                            .chain(p.preview.iter())
                            .chain(p.companion.iter())
                            .map(|c| (c.id, c.base_cost))
                            .collect()
                    })
                    .unwrap_or_default();
                let Ok(mut wire) = serde_json::to_value(&snapshot) else {
                    break;
                };
                if compact_cards
                    && sender_cards
                        .lock()
                        .unwrap()
                        .encode(&mut wire, seq, player, &base_costs)
                        .is_err()
                {
                    break;
                }
                let Some(object) = wire.as_object_mut() else {
                    break;
                };
                object.insert("seq".into(), serde_json::json!(seq));
                object.insert("ack_token".into(), serde_json::json!(token));
                if let ConnectionTarget::Managed(instance, _) = &sender_route {
                    let connected = instance.connection_status();
                    object.insert(
                        "peer_connected".into(),
                        serde_json::json!(
                            slot < connected.len()
                                && connected.iter().enumerate().all(|(i, c)| i == slot || *c)
                        ),
                    );
                    if connected.len() == 4 {
                        object.insert("connected_slots".into(), serde_json::json!(connected));
                    }
                }
                let Ok(json) = serde_json::to_string(&wire) else {
                    break;
                };
                let message = if *encoding_rx.borrow() {
                    use std::io::Write;
                    let mut encoder =
                        flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
                    if encoder.write_all(json.as_bytes()).is_err() {
                        break;
                    }
                    let Ok(bytes) = encoder.finish() else {
                        break;
                    };
                    Message::Binary(bytes.into())
                } else {
                    Message::Text(json.into())
                };
                if !matches!(
                    tokio::time::timeout(
                        Duration::from_millis(sender_cfg.ack_timeout_ms),
                        sink.send(message)
                    )
                    .await,
                    Ok(Ok(()))
                ) {
                    break;
                }
                sender_window.lock().unwrap().sent += 1;
                available = false;
            }
            tokio::select! {
                changed = updates.changed() => {
                    if changed.is_err() { break; }
                    let current = updates.borrow_and_update();
                    let tick = current.tick;
                    for shot in &current.projectiles { unsent_projectiles.insert(shot.id, shot.clone()); }
                    while unsent_projectiles.len() > 256 { unsent_projectiles.pop_first(); }
                    drop(current);
                    if available {
                        if let Some(previous) = latest_tick { skipped += tick.saturating_sub(previous); }
                    } else if let Some(previous) = last_tick {
                        skipped += tick.saturating_sub(previous).saturating_sub(1);
                    }
                    latest_tick = Some(tick);
                    available = true;
                },
                _ = sender_notify.notified() => {},
                changed = rate_rx.changed() => { if changed.is_err() { break; } },
                _ = ping.tick(), if rtt_enabled => {
                    let payload = { sender_rtt.lock().unwrap().start(Instant::now(), Duration::from_millis(sender_cfg.ack_timeout_ms)) };
                    if let Some(payload) = payload {
                        if !matches!(tokio::time::timeout(Duration::from_millis(sender_cfg.ack_timeout_ms), sink.send(Message::Ping(payload.to_vec().into()))).await, Ok(Ok(()))) { break; }
                    }
                },
                _ = check.tick() => {
                    let mut window = sender_window.lock().unwrap();
                    if window.stalled(Duration::from_millis(sender_cfg.ack_timeout_ms)) { println!("Snapshot player={player} stalled_disconnect=1"); break; }
                    if last_report.elapsed() >= Duration::from_secs(5) {
                        let elapsed = last_report.elapsed().as_secs_f64();
                        let published_tick = updates.borrow().tick;
                        let sent_tick = last_tick.map_or_else(|| "unavailable".to_string(), |tick| tick.to_string());
                        let tick_gap = last_tick.map_or_else(|| "unavailable".to_string(), |tick| published_tick.saturating_sub(tick).to_string());
                        println!("Snapshot player={player} sent={} acked={} inflight={} peak={} paused={} replaced={} published_tick={published_tick} sent_tick={sent_tick} tick_gap={tick_gap} ack_avg_ms={:.2} ack_max_ms={:.2} sent_hz={:.1} ack_hz={:.1}",window.sent,window.acked,window.pending.len(),window.peak,window.pending.len()>=sender_cfg.snapshot_window,skipped,if window.acked>0 {window.ack_ms_sum/window.acked as f64}else{0.},window.ack_ms_max,window.sent as f64/elapsed,window.acked as f64/elapsed);
                        if rtt_enabled {
                            let probe = sender_rtt.lock().unwrap();
                            if probe.samples > 0 {
                                let variation = if probe.jitter_samples > 0 {
                                    format!("{:.2}", probe.jitter_sum_ms / probe.jitter_samples as f64)
                                } else {
                                    "unavailable".to_string()
                                };
                                println!("RTT player={player} samples={} avg_ms={:.2} max_ms={:.2} mean_step_ms={variation}",probe.samples,probe.sum_ms/probe.samples as f64,probe.max_ms);
                            } else {
                                println!("RTT player={player} samples=0 unavailable");
                            }
                        }
                        window.sent=0;window.acked=0;window.ack_ms_sum=0.;window.ack_ms_max=0.;window.peak=window.pending.len();skipped=0;last_report=Instant::now();
                    }
                }
            }
        }
    });
    let receiver = async {
        while let Some(Ok(message)) = source.next().await {
            match message {
                Message::Text(text) => {
                    if text.len() > MAX_MESSAGE {
                        break;
                    }
                    if let Ok(message) = serde_json::from_str::<Incoming>(&text) {
                        if let Incoming::Ack { seq, token } = message {
                            if window.lock().unwrap().ack(seq, &token) {
                                cards.lock().unwrap().acknowledge(seq);
                                ack_notify.notify_one();
                            }
                            continue;
                        }
                        if let Incoming::CardFormat {
                            format,
                            config_hash: client_hash,
                            effect_dictionary,
                        } = &message
                        {
                            if format == "ids-v1" && !*card_tx.borrow() {
                                let mut cards = cards.lock().unwrap();
                                cards
                                    .set_shared(client_hash.as_ref() == Some(config_hash.as_ref()));
                                cards.set_effect_dictionary(*effect_dictionary);
                                card_tx.send_replace(true);
                            }
                            continue;
                        }
                        if let Incoming::SnapshotEncoding { encoding } = &message {
                            if encoding == "gzip" {
                                encoding_tx.send_replace(true);
                            }
                            continue;
                        }
                        if let Incoming::SnapshotRate { hz } = message {
                            if let Some(period) = snapshot_period(hz) {
                                rate_tx.send_replace(period);
                            }
                            continue;
                        }
                        if let Incoming::LeaveBattle { version } = message {
                            if version == 1 {
                                route.leave(slot);
                                break;
                            }
                            continue;
                        }
                        if let Incoming::Rescue { target_player } = &message {
                            if (1..=4).contains(target_player) {
                                match route.enqueue(
                                    slot,
                                    Input::Rescue {
                                        player,
                                        target_player: *target_player,
                                    },
                                    &cfg,
                                ) {
                                    Ok(()) | Err("invalid_session") => {}
                                    Err(_) => {
                                        println!("Queue player={player} overflow_disconnect=1");
                                        break;
                                    }
                                }
                            }
                            continue;
                        }
                        if let Incoming::AutoCastCard { card_id }
                        | Incoming::AutoCastCompanion { card_id } = &message
                        {
                            let input = if matches!(message, Incoming::AutoCastCard { .. }) {
                                Input::AutoCard {
                                    player,
                                    card_id: *card_id,
                                }
                            } else {
                                Input::AutoCompanion {
                                    player,
                                    card_id: *card_id,
                                }
                            };
                            match route.enqueue(slot, input, &cfg) {
                                Ok(()) => {}
                                Err("invalid_session") => continue,
                                Err(_) => {
                                    println!("Queue player={player} overflow_disconnect=1");
                                    break;
                                }
                            }
                            continue;
                        }
                        let (x, y) = match &message {
                            Incoming::Move { x, y, .. }
                            | Incoming::CastCard { x, y, .. }
                            | Incoming::CastCompanion { x, y, .. } => (*x, *y),
                            Incoming::Ack { .. }
                            | Incoming::SnapshotRate { .. }
                            | Incoming::SnapshotEncoding { .. }
                            | Incoming::CardFormat { .. }
                            | Incoming::LeaveBattle { .. }
                            | Incoming::Rescue { .. } => unreachable!(),
                            Incoming::AutoCastCard { .. } | Incoming::AutoCastCompanion { .. } => {
                                unreachable!()
                            }
                        };
                        if x.is_finite() && y.is_finite() {
                            let target = Point { x, y };
                            let input = match message {
                                Incoming::Move {
                                    source: Some(source),
                                    ..
                                } => Input::MoveWithSource {
                                    command: Command { player, target },
                                    source,
                                },
                                Incoming::Move { source: None, .. } => {
                                    Input::Move(Command { player, target })
                                }
                                Incoming::CastCard {
                                    card_id,
                                    target_self,
                                    ..
                                } => {
                                    if target_self {
                                        Input::CastSelf {
                                            player,
                                            card_id,
                                            target,
                                        }
                                    } else {
                                        Input::Cast {
                                            player,
                                            card_id,
                                            target,
                                        }
                                    }
                                }
                                Incoming::CastCompanion { card_id, .. } => Input::Companion {
                                    player,
                                    card_id,
                                    target,
                                },
                                Incoming::Ack { .. }
                                | Incoming::SnapshotRate { .. }
                                | Incoming::SnapshotEncoding { .. }
                                | Incoming::CardFormat { .. }
                                | Incoming::LeaveBattle { .. }
                                | Incoming::Rescue { .. } => {
                                    unreachable!()
                                }
                                Incoming::AutoCastCard { .. }
                                | Incoming::AutoCastCompanion { .. } => unreachable!(),
                            };
                            match route.enqueue(slot, input, &cfg) {
                                Ok(()) => {}
                                Err("invalid_session") => continue,
                                Err(_) => {
                                    println!("Queue player={player} overflow_disconnect=1");
                                    break;
                                }
                            }
                        }
                    }
                }
                Message::Pong(payload) => {
                    rtt.lock().unwrap().pong(&payload, Instant::now());
                }
                Message::Close(_) => break,
                Message::Binary(bytes) if bytes.len() > MAX_MESSAGE => break,
                _ => {}
            }
        }
    };
    tokio::select! { _ = &mut sender => {}, _ = receiver => {} }
    sender.abort();
    route.disconnect(slot);
}
impl ConnectionTarget {
    fn leave(&self, slot: usize) {
        if let Self::Managed(instance, _) = self {
            instance.leave(slot);
        }
    }
    fn enqueue(
        &self,
        slot: usize,
        input: Input,
        cfg: &network::NetworkConfig,
    ) -> Result<(), &'static str> {
        match self {
            Self::Legacy { queue, .. } => {
                if queue.lock().unwrap().push(slot, input, cfg) {
                    Ok(())
                } else {
                    Err("queue_full")
                }
            }
            Self::Managed(instance, _) => instance.enqueue(slot, input),
        }
    }
    fn disconnect(&self, slot: usize) {
        match self {
            Self::Legacy { slots, .. } => slots.lock().unwrap()[slot] = false,
            Self::Managed(instance, _) => instance.disconnect(slot),
        }
    }
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if managed::admin(&args).await? {
        return Ok(());
    }
    let hz = DEFAULT_TICK_HZ;
    let (config, source) = BattleConfig::load_with_source()?;
    use sha2::{Digest, Sha256};
    let config_hash = Arc::new(format!("{:x}", Sha256::digest(&source)));
    let definitions = Arc::new(
        config
            .card_definitions
            .iter()
            .map(|(kind, def)| Ok((kind.clone(), serde_json::to_value(def)?)))
            .collect::<Result<std::collections::BTreeMap<_, _>, serde_json::Error>>()?,
    );
    let network_config = network::NetworkConfig::load()?;
    match std::env::var("CG_SERVER_MODE") {
        Ok(mode) if mode == "managed" => {
            return managed::run(config, network_config, config_hash, definitions).await
        }
        Ok(mode) if mode == "development" => {}
        Err(std::env::VarError::NotPresent) => {}
        _ => return Err("invalid CG_SERVER_MODE".into()),
    }
    let port = match std::env::var("CG_SERVER_PORT") {
        Ok(value) => value.parse::<u16>()?,
        Err(std::env::VarError::NotPresent) => 9601,
        Err(error) => return Err(error.into()),
    };
    // Local development setup only; this does not expose a management endpoint.
    let mut state = match std::env::var_os("CG_PLAYER_LOADOUTS") {
        Some(path) => {
            let bytes = std::fs::read(path)?;
            let loadouts: [battle::PlayerLoadout; 2] = serde_json::from_slice(&bytes)?;
            Battle::with_loadouts(config.clone(), loadouts).map_err(std::io::Error::other)?
        }
        None => Battle::new(config.clone()),
    };
    let address: SocketAddr = ([127, 0, 0, 1], port).into();
    let listener = TcpListener::bind(address).await?;
    println!("M1 WebSocket server listening on ws://{address}");
    let queue: Queue = Arc::new(Mutex::new(network::Commands::default()));
    let slots = Arc::new(Mutex::new([false; 2]));
    let mana_min = config.mana_min;
    state.set_visual_retention(network_config.ack_timeout_ms as f64 / 1000.0 + 5.0);
    let (tx, rx) = watch::channel(state.snapshot());
    let (stats_tx, mut stats_rx) = watch::channel(TickStats::default());
    tokio::spawn(battle(queue.clone(), tx, hz, stats_tx, state));
    println!("Authoritative tick rate: {hz} Hz; diagnostics every 5 seconds");
    let queue_stats = queue.clone();
    tokio::spawn(async move {
        while stats_rx.changed().await.is_ok() {
            let stats = { stats_rx.borrow_and_update().clone() };
            let q = queue_stats.lock().unwrap();
            println!("Queue depth={} peak={} player1={} player2={} processed={} rejected={} overflow_disconnects={} wait_avg_ms={:.3} wait_max_ms={:.3}",q.entries.len(),q.peak,q.per_player[0],q.per_player[1],q.processed,q.rejected,q.disconnects,if q.processed>0{q.wait_sum_ms/q.processed as f64}else{0.},q.wait_max_ms);
            drop(q);
            println!(
                "Tick: {:.1} Hz, interval avg/max {:.2}/{:.2} ms, work avg/max {:.3}/{:.3} ms, commands last/max {}/{}",
                stats.hz,
                stats.interval_ms,
                stats.max_interval_ms,
                stats.work_ms,
                stats.max_work_ms,
                stats.commands_last,
                stats.commands_max
            );
        }
    });
    loop {
        let (stream, _) = listener.accept().await?;
        tokio::spawn(connection(
            stream,
            queue.clone(),
            slots.clone(),
            rx.clone(),
            network_config.clone(),
            config_hash.clone(),
            definitions.clone(),
            mana_min,
        ));
    }
}
#[cfg(test)]
#[path = "main/tests/tests.rs"]
mod tests;
