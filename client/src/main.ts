import "./style.css";
declare const __CG_PROJECT_VERSION__: string;
const CG_FEEDBACK_URL = "https://www.comeingdata.com/survey/fill.html?s=sv-my240e9raa4dec-e89b";
import type { Input, Snapshot } from "./model";
import {
  toLogic,
  toScreen,
  clipScreenToBattlefield,
  constrainCast,
  constrainHalfCast,
  validateCalibration,
} from "./projection.ts";
import { computeLayout, contains } from "./layout.ts";
import type { LayoutConfig, LayoutData } from "./layout.ts";
import {
  Interaction,
  isBattlePoint,
  isHudPoint,
  canRequestAutoCard,
  moveCommand,
  visibleSelections,
} from "./interaction.ts";
import { selfTargetIntent } from "./self-target.ts";
import {
  drawArena,
  drawFieldBackground,
  drawCompanionVisual,
  drawHitCircle,
  drawUnitBody,
  drawHealth,
  drawFacing,
  drawDownedStatus,
  drawRescueBeam,
  drawProjectile,
  drawMovePath,
  drawMoveTarget,
  drawAreaFills,
  drawAreaVisuals,
} from "./render.ts";
import {
  drawHud,
  drawTeammate,
  spell_copierReady,
  teammateHudRect,
} from "./hud.ts";
import { CardNotices } from "./card-notices.ts";
import { VisualEffects, drawCastVisuals } from "./visual-effects.ts";
import { ProjectileFeedback } from "./projectile-feedback.ts";
import {
  drawCastPreview,
  drawCastRange,
  drawPlacementRange,
  placementAllowed,
  indicatedTarget,
} from "./preview.ts";
import { diagnostics } from "./diagnostics";
import { inputTrace } from "./input-trace";
import { isSnapshot } from "./snapshot";
import { worldToView, viewToWorld, facingToView } from "./viewpoint";
import { StageNotice, noticeY } from "./notice";
import { decodeFrame, supportsGzip } from "./transport";
import { CardDictionary } from "./card-dictionary";
import {
  configHash, definitions, details, placementOverrides,
} from "virtual:cg-card-definitions";
import { showFallbackCastPreview, showSummonAimPoint, summonPlacementPreview } from "./summon-preview.ts";
import { mountLoadoutEditor } from "./deck-editor";
import { mountLauncher } from "./launcher";
import {
  bindDisplayMode,
  effectiveDisplayMode,
  readDisplayMode,
} from "./display-mode";
import { browserBattleAddress, BattleAddressError } from "./controller-address";
import type { BattleEntry } from "./launcher";
import {
  battleSessionKey, saveBattleSession, readBattleSession, resumeBattle,
  type BufferedSocket,
} from "./battle-session";
async function startBattle(entry?: BattleEntry, existing?: WebSocket) {
  const [pc, dc, lc] = await Promise.all([
    fetch("/projection.json", { cache: "no-store" }),
    fetch("/projection-duo.json", { cache: "no-store" }),
    fetch("/layout.json", { cache: "no-store" }),
  ]);
  if (!pc.ok || !dc.ok || !lc.ok) throw Error("config");
  const calibration = validateCalibration(await pc.json()),
    duoCalibration = validateCalibration(await dc.json()),
    cfg: LayoutConfig = await lc.json();
  const canvas = document.querySelector<HTMLCanvasElement>("#field")!,
    ctx = canvas.getContext("2d")!,
    status = document.querySelector<HTMLElement>("#status")!,
    returnButton =
      document.querySelector<HTMLButtonElement>("#return-launcher")!,
    modeSelect = document.querySelector<HTMLSelectElement>("#layout-mode")!,
    metrics = diagnostics(document.querySelector<HTMLElement>("#diagnostics")!);
  const rescueButton =
    document.querySelector<HTMLButtonElement>("#rescue-teammate")!;
  const networkRate =
    document.querySelector<HTMLSelectElement>("#network-rate")!;
  const savedRate = localStorage.getItem("cg-network-rate");
  if (
    savedRate &&
    [
      "60",
      "30",
      "20",
      "15",
    ].includes(savedRate)
  )
    networkRate.value = savedRate;
  else if (savedRate) localStorage.setItem("cg-network-rate", networkRate.value);
  const unbindDisplayMode = bindDisplayMode(modeSelect);
  let cardDictionary = new CardDictionary(definitions),
    visualEffects = new VisualEffects(cfg.disarmEffect),
    projectileFeedback = new ProjectileFeedback(),
    notice = new StageNotice();
  const interaction = new Interaction();
  let lastMoveAimAt = 0;
  let presentedLayout: LayoutData | null = null;
  let presentedTick: number | null = null;
  let presentedSnapshot: Snapshot | null = null;
  let presentedGeometry: {width: number; height: number; mode: string} | null = null;
  let snapshot: Snapshot | null = null,
    playerId: number | null = null,
    noticeUntil = 0,
    queueRejections = 0;
  const cardNotices = new CardNotices();
  let socket: WebSocket;
  let recovering = false;
  let selfTargetSupported = false;
  function mode(): "mobile" | "desktop" {
    return effectiveDisplayMode(
      readDisplayMode(),
      matchMedia("(pointer: coarse)").matches,
    );
  }
  function style(): LayoutConfig {
    return { ...cfg, colors: { ...cfg.colors, ...cfg[mode()].colors } };
  }
  function current(): LayoutData | null {
    const r = canvas.getBoundingClientRect();
    return snapshot && r.width > 0 && r.height > 0
      ? computeLayout(
          r.width,
          r.height,
          mode(),
          cfg,
          snapshot,
          snapshot.mode === "duo" ? duoCalibration : calibration,
        )
      : null;
  }
  function local(e: PointerEvent) {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }
  function ownTeam() {
    return (
      snapshot?.players.find((p) => p.id === playerId)?.team ??
      (playerId === 1 ? "a" : "b")
    );
  }
  function viewSide() {
    return ownTeam() === "b" ? 2 : 1;
  }
  function logical(point: { x: number; y: number }, l: LayoutData) {
    if (!snapshot) return null;
    try {
      const p = toLogic(
        clipScreenToBattlefield(point, l.projection),
        l.projection,
      );
      return viewToWorld(
        {
          x: Math.max(0, Math.min(snapshot.width, p.x)),
          y: Math.max(0, Math.min(snapshot.height, p.y)),
        },
        snapshot.width,
        viewSide(),
      );
    } catch {
      return null;
    }
  }
  function send(input: Input): boolean {
    if (snapshot?.result || socket?.readyState !== WebSocket.OPEN) {
      inputTrace("send.rejected", {type: input.type, tick: snapshot?.tick ?? null, connection: socket?.readyState ?? null});
      return false;
    }
    try {
      socket.send(JSON.stringify(input));
      inputTrace("send.submitted", {type: input.type, tick: snapshot?.tick ?? null});
      return true;
    } catch {
      inputTrace("send.failed", {type: input.type, tick: snapshot?.tick ?? null});
      return false;
    }
  }
  rescueButton.onclick = () => {
    const own = snapshot?.players.find((p) => p.id === playerId),
      target = snapshot?.players.find(
        (p) =>
          p.id !== playerId &&
          p.team === own?.team &&
          p.downed &&
          (p.knockdowns ?? 0) <= 2,
      );
    if (target) send({ type: "rescue", target_player: target.id });
  };
  function updateNetworkRate() {
    metrics.targetRate(Number(networkRate.value));
    localStorage.setItem("cg-network-rate", networkRate.value);
    if (socket?.readyState === WebSocket.OPEN)
      socket.send(
        JSON.stringify({
          type: "snapshot_rate",
          hz: Number(networkRate.value),
        }),
      );
  }
  networkRate.addEventListener("change", updateNetworkRate);
  function connectBattle(entry?: BattleEntry, existing?: WebSocket) {
    if (socket) socket.close();
    interaction.cancel();
    snapshot = null;
    delete canvas.dataset.inputReady;
    presentedLayout = null;
    presentedTick = null;
    presentedSnapshot = null;
    presentedGeometry = null;
    playerId = null;
    queueRejections = 0;
    cardNotices.clear();
    noticeUntil = 0;
    cardDictionary = new CardDictionary(definitions);
    projectileFeedback = new ProjectileFeedback();
    notice = new StageNotice();
    const url =
      entry?.battle_url ??
      `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws`;
    browserBattleAddress(url, location.protocol);
    const current = existing ?? new WebSocket(url);
    socket = current;
    selfTargetSupported = (current as BufferedSocket).__cgSelfTarget === true;
    current.binaryType = "arraybuffer";
    let receiveQueue = Promise.resolve();
    const initialize = () => {
      if (entry && !existing)
        current.send(
          JSON.stringify({
            type: "join_battle",
            battle_id: entry.battle_id,
            player_slot: entry.player_slot,
            ticket: entry.ticket,
          }),
        );
      if (supportsGzip())
        current.send(
          JSON.stringify({ type: "snapshot_encoding", encoding: "gzip" }),
        );
      current.send(
        JSON.stringify({
          type: "card_format",
          format: "ids-v1",
          config_hash: configHash,
          effect_dictionary: true,
        }),
      );
      updateNetworkRate();
      status.textContent = existing
        ? `已连接：玩家 ${entry?.player_slot}`
        : "已连接，正在分配玩家…";
    };
    if (existing) {
      playerId = entry?.player_slot ?? null;
      initialize();
    } else current.onopen = initialize;
    current.onmessage = (e) => {
      const queuedAt = metrics.queued();
      let startedAt = queuedAt;
      receiveQueue = receiveQueue
        .then(async () => {
          startedAt = metrics.processing(queuedAt);
          if (socket !== current) return;
          const { text, bytes } = await decodeFrame(e.data);
          if (socket !== current) return;
          try {
            let data = JSON.parse(text);
            if (data.type === "welcome") {
              playerId = data.player_id;
              selfTargetSupported = data.self_target === true;
              status.textContent = `已连接：玩家 ${playerId}`;
            } else if (data.type === "snapshot") {
              try {
                data = cardDictionary.restore(data);
              } catch {
                status.textContent = "卡牌数据无法恢复，请刷新重连";
                current.close();
                return;
              }
              if (!isSnapshot(data)) throw Error("snapshot");
              cardNotices.accept(
                data.private.card_notices ??
                  (data.private.steal_notices ?? []).map(
                    ([id, name]: [number, string]) => [
                      id,
                      `对手复制了你的 ${name}`,
                      data.tick,
                    ],
                  ),
                data.tick,
                performance.now(),
              );
              if (data.result) cardNotices.clear();
              if (data.private.cast_queue_rejections > queueRejections) {
                status.textContent = "出牌队列已满，请重试";
                inputTrace("battle.queue_rejected", {tick: data.tick, count: data.private.cast_queue_rejections});
                queueRejections = data.private.cast_queue_rejections;
              }
              if (notice.accept(data.mana_accelerated))
                noticeUntil =
                  performance.now() + cfg.manaNotice.duration * 1000;
              visualEffects.accept(
                data.visual_effects,
                performance.now(),
                data.tick,
              );
              projectileFeedback.observe(data.projectiles);
              metrics.visual(visualEffects.diagnostics());
              snapshot = data;
              if (data.result) {
                interaction.cancel();
                noticeUntil = 0;
                returnButton.hidden = false;
                status.textContent =
                  data.result.outcome === "draw"
                    ? "平局"
                    : data.result.outcome === "team_winner"
                      ? data.players.find((p) => p.id === playerId)?.team ===
                        data.result.team
                        ? "胜利"
                        : "失败"
                      : data.result.player_id === playerId
                        ? "胜利"
                        : "失败";
              } else if (
                data.connected_slots?.some(
                  (connected, i) => i + 1 !== playerId && !connected,
                )
              ) {
                const missing = data.connected_slots
                  .map((connected, i) =>
                    !connected && i + 1 !== playerId ? i + 1 : null,
                  )
                  .filter((id) => id !== null);
                status.textContent = `玩家 ${missing.join("、")} 连接中断，等待恢复`;
              } else if (data.peer_connected === false) {
                status.textContent = "对手连接中断，等待恢复";
              } else if (
                status.textContent === "对手连接中断，等待恢复" ||
                /^玩家 .+ 连接中断，等待恢复$/.test(status.textContent ?? "")
              ) {
                status.textContent =
                  data.mode === "duo" ? "四名玩家已连接" : "双方已连接";
              }
              metrics.cards([
                ...data.private.hand,
                ...(data.private.companion ? [data.private.companion] : []),
              ]);
              current.send(
                JSON.stringify({
                  type: "ack",
                  seq: data.seq,
                  token: data.ack_token,
                }),
              );
              metrics.snapshot(data.tick, bytes);
            } else if (data.type === "error") {
              inputTrace("server.error", {tick: snapshot?.tick ?? null});
              status.textContent = `连接失败：${data.message}`;
            }
          } catch {
            status.textContent = "收到无法解析的数据";
          }
        })
        .catch(() => {
          status.textContent = "快照解压失败";
          current.close();
        })
        .finally(() => metrics.processed(startedAt));
    };
    current.onerror = () => {
      if (socket === current) status.textContent = "连接错误";
    };
    current.onclose = () => {
      if (socket !== current) return;
      interaction.cancel();
      delete canvas.dataset.inputReady;
      inputTrace("connection.closed", {tick: snapshot?.tick ?? null});
      if (snapshot?.result) return;
      if (!entry || recovering) {
        status.textContent = "连接已断开";
        return;
      }
      recovering = true;
      void (async () => {
        const until = Date.now() + 25000;
        for (
          let attempt = 0;
          attempt < 8 && running && Date.now() < until;
          attempt++
        ) {
          status.textContent = `连接中断，正在恢复（${attempt + 1}/8）`;
          await new Promise((r) => setTimeout(r, 2500));
          const saved = readBattleSession();
          if (!saved) break;
          try {
            const resumed = await resumeBattle(saved);
            if (!running) {
              resumed.close();
              return;
            }
            recovering = false;
            connectBattle(entry, resumed);
            return;
          } catch (error) {
            if (error instanceof BattleAddressError) {
              recovering = false;
              status.textContent = error.message;
              returnButton.hidden = false;
              return;
            } /* Retry using the latest rotated credential. */
          }
        }
        if (running) {
          recovering = false;
          status.textContent = "自动恢复已停止，可刷新页面重试或返回 Launcher";
          returnButton.hidden = false;
        }
      })();
    };
    const buffered = (current as BufferedSocket).__cgBufferedFrame;
    if (buffered) {
      delete (current as BufferedSocket).__cgBufferedFrame;
      current.onmessage?.(new MessageEvent("message", { data: buffered }));
    }
  }
  returnButton.onclick = () => {
    if (socket?.readyState === WebSocket.OPEN)
      socket.send(JSON.stringify({ type: "leave_battle", version: 1 }));
    returnFromVerifiedBattleEnd(snapshot?.mode === "duo", entry?.battle_id);
  };
  connectBattle(entry, existing);
  const ownBoarActive = () => {
    const own = snapshot?.players.find((u) => u.id === playerId);
    return !!own && snapshot?.private.move_source_supported === true && !snapshot?.result && !!snapshot?.area_visuals?.some((a) =>
      a.visual === "boar_charge" && Math.hypot(a.center.x - own.position.x, a.center.y - own.position.y) < 1e-6);
  };
  const sendBoarHudTap = () => {
    const own = snapshot?.players.find((u) => u.id === playerId);
    if (own && ownBoarActive() && socket.readyState === WebSocket.OPEN)
      send({ type: "move", source: "hud_tap", ...own.position });
  };
  function geometryMatchesPresentation() {
    const r = canvas.getBoundingClientRect();
    return !!presentedGeometry && r.width === presentedGeometry.width && r.height === presentedGeometry.height && mode() === presentedGeometry.mode;
  }
  function inputLayout() {
    return geometryMatchesPresentation() ? presentedLayout : null;
  }
  function inputReady(l: LayoutData | null) {
    return !!l && !!presentedSnapshot && !!snapshot && !snapshot.result &&
      playerId !== null && snapshot.players.some(p => p.id === playerId) &&
      socket?.readyState === WebSocket.OPEN;
  }
  canvas.addEventListener("pointerdown", (e) => {
    const l = inputLayout();
    inputTrace("battle.down", {pointer: e.pointerId, tick: snapshot?.tick ?? null, presentedTick, ready: inputReady(l), drag: interaction.drag?.pointer ?? null});
    if (
      !l ||
      !snapshot ||
      !presentedSnapshot ||
      !inputReady(l)
    ) {
      inputTrace("battle.down_rejected", {pointer: e.pointerId, geometry: !!l, snapshot: !!snapshot, presented: !!presentedSnapshot, player: playerId, connection: socket?.readyState ?? null});
      return;
    }
    if (snapshot.teammate && contains(teammateHudRect(l), local(e))) {
      inputTrace("battle.down_rejected", {pointer: e.pointerId, reason: "teammate_hud"});
      interaction.discardTapHistory();
      return;
    }
    const point = local(e), lastCard = l.cards.at(-1);
    if (contains(l.echo, point) || (lastCard && contains(l.cancel, point) &&
        (point.x < l.cards[0].x || point.x > lastCard.x + lastCard.width)))
      sendBoarHudTap();
    const p = presentedSnapshot.private;
    const slots = visibleSelections(p);
    const result = interaction.begin(e.pointerId, local(e), l, slots);
    inputTrace("battle.begin", {pointer: e.pointerId, result, card: interaction.drag?.selection.card_id ?? null, tick: snapshot.tick});
    if (result === "none") {
      const slot = l.cards.findIndex(r => contains(r, point));
      inputTrace("battle.begin_rejected", {pointer: e.pointerId, reason: interaction.drag ? "drag_owned" : slot >= 0 ? "empty_slot" : isHudPoint(l, point) ? "hud" : "outside", slot});
    }
    if (result === "drag") {
      metrics.input(`开始 ${interaction.drag?.selection.card_id ?? "—"}`);
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch {
        interaction.cancel(e.pointerId);
        inputTrace("battle.capture_failed", {pointer: e.pointerId});
        metrics.input("无法捕获触点，操作已取消");
      }
    }
    if (result === "move") {
      const target = logical(local(e), l),
        own = snapshot.players.find((u) => u.id === playerId);
      if (
        target &&
        own &&
        Math.hypot(target.x - own.position.x, target.y - own.position.y) >
          own.hit_radius
      )
        send(moveCommand(target, "ground_click", snapshot.private.move_source_supported === true));
      else inputTrace("battle.move_rejected", {source: "ground_click", reason: !target ? "projection" : !own ? "owner_missing" : "inside_owner", pointer: e.pointerId});
    }
  });
  canvas.addEventListener("pointermove", (e) => {
    const point = local(e);
    interaction.update(e.pointerId, point);
    const layout = inputLayout(), own = snapshot?.players.find((u) => u.id === playerId);
    if (!layout || !snapshot || !own || snapshot.result || socket.readyState !== WebSocket.OPEN ||
        interaction.drag?.pointer !== e.pointerId || interaction.drag.selection.type !== "move" ||
        !isBattlePoint(layout, point) || performance.now() - lastMoveAimAt < 50 ||
        !ownBoarActive()) return;
    const target = logical(point, layout);
    if (target) { lastMoveAimAt = performance.now(); send({ type: "move", source: "card_aim", ...target }); }
  });
  canvas.addEventListener("pointerup", (e) => {
    const l = inputLayout(),
      drag = interaction.drag;
    inputTrace("battle.up", {pointer: e.pointerId, owner: drag?.pointer ?? null, card: drag?.selection.card_id ?? null, tick: snapshot?.tick ?? null});
    if (!l) {
      interaction.cancel(e.pointerId);
      if (drag?.pointer === e.pointerId) metrics.input("松手时布局不可用");
      inputTrace("battle.up_rejected", {pointer: e.pointerId, reason: "geometry"});
      return;
    }
    if (snapshot?.teammate && contains(teammateHudRect(l), local(e))) {
      inputTrace("battle.up_rejected", {pointer: e.pointerId, reason: "teammate_hud"});
      interaction.cancel(e.pointerId);
      return;
    }
    if (drag?.pointer === e.pointerId && drag.selection.type === "move" && contains(l.cards[0], local(e)))
      sendBoarHudTap();
    const auto = interaction.doubleTap(
      e.pointerId,
      local(e),
      l,
      performance.now(),
    );
    if (
      auto &&
      snapshot &&
      !snapshot.result &&
      socket.readyState === WebSocket.OPEN
    ) {
      const valid =
        auto.type === "cast_card"
          ? snapshot.private.hand.some(
              (c) =>
                c.id === auto.card_id &&
                canRequestAutoCard(
                  c,
                  snapshot!.private,
                  snapshot!.players.find((u) => u.id === playerId),
                ),
            )
          : auto.type === "cast_companion" &&
            snapshot.private.companion?.id === auto.card_id &&
            snapshot.private.companion_ready;
      interaction.cancel(e.pointerId);
      if (valid) {
        const submitted = send({
          type:
            auto.type === "cast_card"
              ? "auto_cast_card"
              : "auto_cast_companion",
          card_id: auto.card_id,
        });
        metrics.input(submitted ? `自动释放 ${auto.card_id} 已提交，等待服务端处理` : `自动释放 ${auto.card_id} 未提交`);
      } else inputTrace("battle.auto_rejected", {pointer: e.pointerId, card: auto.card_id, reason: "card_or_owner_unavailable"});
      return;
    }
    if (auto) inputTrace("battle.auto_rejected", {pointer: e.pointerId, card: auto.card_id, reason: "battle_or_connection_unavailable"});
    const selection = interaction.end(e.pointerId, local(e), l);
    if (!selection || !snapshot) {
      if (drag?.pointer === e.pointerId) metrics.input("松手未在可施法区域");
      inputTrace("battle.up_rejected", {pointer: e.pointerId, reason: !snapshot ? "snapshot_missing" : drag?.pointer !== e.pointerId ? "no_owned_drag" : "outside_cast_area"});
      return;
    }
    const p = snapshot.private;
    const target = logical(local(e), l);
    if (selection.type === "move") {
      const own = snapshot.players.find((u) => u.id === playerId);
      if (
        target &&
        own &&
        p.move_cards > 0 &&
        !own.downed &&
        !snapshot.result &&
        socket.readyState === WebSocket.OPEN &&
        Math.hypot(target.x - own.position.x, target.y - own.position.y) >
          own.hit_radius
      )
        send(moveCommand(target, "card_drag", snapshot.private.move_source_supported === true));
      else inputTrace("battle.move_rejected", {source: "card_drag", pointer: e.pointerId, reason: !target ? "projection" : !own ? "owner_missing" : p.move_cards <= 0 ? "no_move_cards" : own.downed ? "downed" : snapshot.result ? "battle_finished" : socket.readyState !== WebSocket.OPEN ? "connection" : "inside_owner"});
      return;
    }
    const valid =
      selection.type === "cast_card"
        ? p.hand.some((c) => c.id === selection.card_id)
        : p.companion?.id === selection.card_id && p.companion_ready;
    if (!valid) {
      metrics.input(`卡牌 ${selection.card_id} 已不在可用槽位`);
      inputTrace("battle.card_rejected", {card: selection.card_id, tick: snapshot.tick});
      return;
    }
    if (!target) {
      inputTrace("battle.up_rejected", {pointer: e.pointerId, reason: "projection"});
      metrics.input("松手坐标转换失败");
      return;
    }
    if (socket.readyState !== WebSocket.OPEN) {
      inputTrace("battle.up_rejected", {pointer: e.pointerId, reason: "connection"});
      metrics.input("连接未就绪，未发送");
      return;
    }
    const card =
      selection.type === "cast_card"
        ? p.hand.find((c) => c.id === selection.card_id)
        : undefined;
    const selfTarget =
      selfTargetSupported &&
      selfTargetIntent(
        snapshot,
        card,
        playerId,
        target,
        local(e),
        l.projection,
        cfg.unitPointRadius,
      );
    const submitted = send({
      ...selection,
      ...target,
      ...(selfTarget ? { target_self: true } : {}),
    });
    metrics.input(submitted ? `已提交 ${selection.card_id}，等待服务端处理` : `未提交 ${selection.card_id}，连接不可用`);
  });
  const cancelInput = () => { inputTrace("battle.cancel", {owner: interaction.drag?.pointer ?? null}); interaction.cancel(); };
  const visibilityInput = () => {
    visualEffects.clearActive();
    projectileFeedback.clearPending();
    if (document.visibilityState !== "visible") cancelInput();
  };
  const pageHide = () => {
    cancelInput();
    visualEffects.clearActive();
    projectileFeedback.clearPending();
  };
  window.addEventListener("blur", cancelInput);
  window.addEventListener("pagehide", pageHide);
  document.addEventListener("visibilitychange", visibilityInput);
  canvas.addEventListener("pointercancel", (e) => {
    if (interaction.drag?.pointer === e.pointerId)
      metrics.input("系统取消了拖动");
    interaction.cancel(e.pointerId);
  });
  canvas.addEventListener("lostpointercapture", (e) => {
    if (interaction.drag?.pointer === e.pointerId)
      metrics.input("指针捕获中断");
    interaction.cancel(e.pointerId);
  });
  modeSelect.addEventListener("change", () => interaction.cancel());
  let running = true;
  function render() {
    if (!running) return;
    const visual = style();
    metrics.frame();
    const r = canvas.getBoundingClientRect(),
      dpr = devicePixelRatio || 1,
      w = Math.max(1, Math.round(r.width * dpr)),
      h = Math.max(1, Math.round(r.height * dpr));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    ctx.setTransform(w / r.width, 0, 0, h / r.height, 0, 0);
    ctx.fillStyle = visual.colors.background;
    ctx.fillRect(0, 0, r.width, r.height);
    const l = current();
    if (snapshot && l) {
      const ownPlayer = snapshot.players.find((p) => p.id === playerId),
        downedAlly =
          snapshot.mode === "duo"
            ? snapshot.players.find(
                (p) =>
                  p.id !== playerId &&
                  p.team === ownPlayer?.team &&
                  p.downed &&
                  (p.knockdowns ?? 0) <= 2,
              )
            : undefined;
      const rescuing = !!downedAlly && ownPlayer?.rescuing === downedAlly.id;
      rescueButton.hidden =
        !downedAlly || !!ownPlayer?.downed || !!snapshot.result;
      rescueButton.disabled =
        rescueButton.hidden ||
        rescuing ||
        ownPlayer?.rescue_available === false;
      if (downedAlly) {
        const q = toScreen(
          worldToView(downedAlly.position, snapshot.width, viewSide()),
          l.projection,
        );
        const parent = canvas.parentElement!.getBoundingClientRect();
        rescueButton.parentElement!.style.left = `${r.left - parent.left + q.x}px`;
        rescueButton.parentElement!.style.top = `${r.top - parent.top + q.y - 54 * l.scale}px`;
        rescueButton.parentElement!.style.setProperty(
          "--rescue-progress",
          `${Math.max(0, Math.min(1, (downedAlly.rescue_progress ?? 0) / (snapshot.rescue_duration ?? 1))) * 100}%`,
        );
      }
      rescueButton.textContent = downedAlly
        ? `${rescuing ? "正在救援" : "救援玩家"} ${downedAlly.id}（${Math.floor(Math.min(1, (downedAlly.rescue_progress ?? 0) / (snapshot.rescue_duration ?? 1)) * 100)}%）`
        : "救援队友";
      const p = l.projection;
      drawFieldBackground(ctx, p, visual.colors.field);
      drawAreaFills(ctx, p, viewSide(), snapshot.area_visuals ?? []);
      drawArena(ctx, p, snapshot, visual);
      const point = (v: { x: number; y: number }) =>
        worldToView(v, snapshot!.width, viewSide());
      const players = snapshot.players.map((v) => ({
        ...v,
        position: point(v.position),
        target: point(v.target),
        facing: facingToView(v.facing, viewSide()),
      }));
      const own = players.find((v) => v.id === playerId);
      if (own && !snapshot.result && snapshot.private.move_active) {
        drawMovePath(ctx, p, own.position, own.target, visual);
        drawMoveTarget(
          ctx,
          p,
          own.target,
          cfg.targetRadius,
          snapshot.private.move_window_active &&
            snapshot.private.move_window_duration > 0
            ? snapshot.private.move_window_remaining /
                snapshot.private.move_window_duration
            : null,
          visual,
        );
      }
      if (
        own &&
        interaction.drag &&
        !(
          snapshot.teammate &&
          contains(teammateHudRect(l), interaction.drag.point)
        ) &&
        !isHudPoint(l, interaction.drag.point) &&
        isBattlePoint(l, interaction.drag.point)
      ) {
        const rawTarget = logical(interaction.drag.point, l),
          indicatorOwner = snapshot.players.find((v) => v.id === playerId);
        const target =
          rawTarget && indicatorOwner
            ? indicatedTarget(
                indicatorOwner.position,
                rawTarget,
                !!indicatorOwner.effects.reverse_targets,
              )
            : rawTarget;
        if (target && interaction.drag.selection.type === "move") {
          const origin = snapshot.players.find(
              (v) => v.id === playerId,
            )?.position,
            range = snapshot.private.temporary_apparition_range;
          const actual =
            origin && range != null
              ? constrainHalfCast(
                  origin,
                  target,
                  range,
                  snapshot.width,
                  snapshot.height,
                )
              : origin && indicatorOwner?.effects.reverse_targets
                ? constrainHalfCast(
                    origin,
                    target,
                    Number.MAX_VALUE,
                    snapshot.width,
                    snapshot.height,
                  )
                : target;
          if (range != null)
            drawCastRange(ctx, p, own.position, range, p.worldWidth / 2);
          drawMovePath(ctx, p, own.position, point(actual), visual);
          drawMoveTarget(ctx, p, point(actual), cfg.targetRadius, null, visual);
        } else if (target) {
          const selected =
            snapshot.private.hand.find(
              (c) => c.id === interaction.drag?.selection.card_id,
            ) ??
            (snapshot.private.companion?.id ===
            interaction.drag?.selection.card_id
              ? snapshot.private.companion
              : null);
          if (selected) {
            const preview = {
              kind: selected.preview_type,
              radius: selected.preview_radius ?? undefined,
              width: selected.preview_width ?? undefined,
              directionSpread: undefined as number | undefined,
              directionHalfAngle: undefined as number | undefined,
              directionRadius: undefined as number | undefined,
            };
            const worldOwn = snapshot.players.find((v) => v.id === playerId);
            const isDome = (selected.effect_kind ?? selected.kind) === "big_shield";
            const effectiveKind = selected.effect_kind ?? selected.kind;
            const serverPlacement = selected.placement;
            // Old servers may omit placement. Local definitions are safe only
            // when the server confirmed the exact configuration digest.
            const shared = snapshot.private.card_shared === true;
            const definition = serverPlacement ? { ...serverPlacement }
              : shared ? definitions[effectiveKind] : undefined;
            const detail = serverPlacement
              ? { parameters: serverPlacement.parameters, levels: {} }
              : shared ? details[effectiveKind] : undefined;
            // Use local trajectory parameters only when the server has confirmed
            // the same configuration; a mismatched definition must not invent them.
            if (definition?.effect_id === "bouncing_marble" &&
                typeof detail?.parameters?.spread === "number")
              preview.directionSpread = detail.parameters.spread;
            if (definition?.effect_id === "attack_adding_cone" &&
                typeof detail?.parameters?.half_angle === "number" &&
                typeof detail?.parameters?.range === "number") {
              preview.directionHalfAngle = detail.parameters.half_angle;
              preview.directionRadius = detail.parameters.range;
            }
            const summon = worldOwn && definition && detail
              ? summonPlacementPreview({
                  card: selected, definition, detail, origin: worldOwn.position,
                  target, facing: worldOwn.facing, team: ownTeam(), width: snapshot.width,
                  height: snapshot.height, mode: snapshot.mode,
                  overrides: serverPlacement ? undefined : placementOverrides,
                  sourceRadius: worldOwn.hit_radius, reversed: !!worldOwn.effects.reverse_targets,
                })
              : null;
            const range = summon?.range ?? selected.max_cast_distance;
            const halfOnly = selected.cast_half_only ?? isDome;
            const actual =
              summon ? summon.target : range != null && worldOwn
                ? halfOnly
                  ? constrainHalfCast(
                      worldOwn.position,
                      target,
                      range,
                      snapshot.width,
                      snapshot.height,
                    )
                  : constrainCast(
                      worldOwn.position,
                      target,
                      range,
                      snapshot.width,
                      snapshot.height,
                    )
                : worldOwn && indicatorOwner?.effects.reverse_targets
                  ? constrainCast(
                      worldOwn.position,
                      target,
                      Number.MAX_VALUE,
                      snapshot.width,
                      snapshot.height,
                    )
                  : target;
            if (summon?.range != null) {
              const a = point({x:summon.minX,y:0}).x, b = point({x:summon.maxX,y:0}).x;
              drawPlacementRange(ctx,p,own.position,summon.range,Math.min(a,b),Math.max(a,b));
            } else if (range != null)
              drawCastRange(
                ctx,
                p,
                own.position,
                range,
                halfOnly ? p.worldWidth / 2 : p.worldWidth,
              );
            const spawnRadius =
              interaction.drag.selection.type === "cast_companion"
                ? snapshot.private.companion_spawn_radius
                : null;
            const allowed =
              (summon?.legal ?? true) && (spawnRadius == null ||
              placementAllowed(actual, spawnRadius, [
                ...snapshot.players,
                ...(snapshot.units ?? []),
                ...snapshot.projectiles,
              ]));
            ctx.strokeStyle = allowed ? visual.colors.accent : "#ff4b4b";
            const unavailable = !summon && (
              selected.category === "summon" || selected.category === "companion" ||
              definitions[effectiveKind]?.effect_id === "player_clone"
            );
            if (selected?.friendly_target_range != null && worldOwn) {
              drawCastRange(ctx, p, own.position, selected.friendly_target_range);
              const center = constrainCast(
                  worldOwn.position,
                  target,
                  selected.friendly_target_range,
                  snapshot.width,
                  snapshot.height,
                ),
                search = selected.preview_radius ?? 0;
              drawCastPreview(
                ctx,
                p,
                { kind: "circle", radius: search },
                own.position,
                point(center),
                cfg.previewRadius,
                cfg.previewWidth,
              );
              const team = ownTeam();
              const allies = [
                ...snapshot.players
                  .filter(
                    (u) => u.id === playerId || (u.team === team && !u.downed),
                  )
                  .map((u) => ({
                    position: u.position,
                    hit_radius: u.hit_radius,
                  })),
                ...(snapshot.units ?? []).filter(
                  (u) =>
                    u.team === team && u.health > 0 && u.heal_target !== false,
                ),
              ];
              const unit = selfTargetIntent(
                snapshot,
                selected,
                playerId,
                target,
                interaction.drag.point,
                p,
                cfg.unitPointRadius,
              )
                ? worldOwn
                : allies
                    .map((u) => ({
                      u,
                      d: Math.hypot(
                        u.position.x - center.x,
                        u.position.y - center.y,
                      ),
                    }))
                    .filter((v) => v.d <= v.u.hit_radius + search)
                    .sort((a, b) => a.d - b.d)[0]?.u;
              if (unit)
                drawCastPreview(
                  ctx,
                  p,
                  { kind: "circle", radius: unit.hit_radius },
                  own.position,
                  point(unit.position),
                  cfg.previewRadius,
                  cfg.previewWidth,
                );
            } else if (showFallbackCastPreview(summon, preview.kind, unavailable))
              drawCastPreview(
                ctx,
                p,
                preview,
                own.position,
                point(actual),
                cfg.previewRadius,
                cfg.previewWidth,
              );
            if (summon) {
              for (const body of summon.footprints)
                drawCastPreview(ctx,p,{kind:"circle",radius:body.radius},own.position,point(body.center),cfg.previewRadius,cfg.previewWidth);
              if (preview.kind === 'point' && showSummonAimPoint(summon, actual))
                drawCastPreview(ctx,p,preview,own.position,point(actual),cfg.previewRadius,cfg.previewWidth);
            }
            if (unavailable || summon?.uncertain) {
              const label = toScreen(point(actual), p);
              ctx.save();
              ctx.fillStyle = visual.colors.text;
              ctx.font = `${Math.max(11, 13 * l.scale)}px sans-serif`;
              ctx.textAlign = 'center';
              ctx.fillText(unavailable ? '放置体积预览不可用' : '目标待确认', label.x, label.y - 12 * l.scale);
              ctx.restore();
            }
          }
        }
      }
      if (!snapshot.result) {
        for (const rescuer of players) {
          const target = players.find(
            (v) => v.id === rescuer.rescuing && v.downed,
          );
          if (target) drawRescueBeam(ctx, p, rescuer.position, target.position);
        }
      }
      drawCastVisuals(
        ctx,
        p,
        viewSide(),
        snapshot.cast_visuals,
        cfg.disarmEffect,
      );
      drawAreaVisuals(ctx, p, viewSide(), snapshot.area_visuals ?? []);
      for (const unit of players) {
        const ownUnit = unit.id === playerId;
        const allied =
          ownUnit || (unit.team !== undefined && unit.team === ownTeam());
        ctx.save();
        if (unit.effects.invisible) ctx.globalAlpha = 0.45;
        drawHitCircle(ctx, p, unit, allied, visual);
        drawUnitBody(ctx, p, unit, allied, visual);
        drawHealth(
          ctx,
          p,
          unit,
          ownUnit ? "self" : allied ? "ally" : "enemy",
          visual,
        );
        drawFacing(ctx, p, unit, allied, visual);
        drawDownedStatus(ctx, p, unit, visual);
        ctx.restore();
      }
      for (const u of snapshot.units ?? []) {
        ctx.save();
        if (u.invisible) ctx.globalAlpha = 0.45;
        drawCompanionVisual(
          ctx,
          p,
          { ...u, position: point(u.position) },
          ownTeam() === u.team,
          visual,
        );
        ctx.restore();
      }
      for (const shot of projectileFeedback.take(snapshot.projectiles))
        drawProjectile(
          ctx,
          p,
          { ...shot, position: point(shot.position) },
          visual,
        );
      visualEffects.draw(ctx, p, viewSide(), performance.now(), l.scale);
      metrics.visual(visualEffects.diagnostics());
      drawHud(
        ctx,
        l,
        snapshot.private,
        visual,
        !!own?.effects.block_cast || snapshot.private.casting,
        interaction.drag?.selection.card_id,
        spell_copierReady(snapshot.units, playerId!),
      );
      if (snapshot.teammate)
        drawTeammate(
          ctx,
          l,
          snapshot.teammate,
          visual,
          !!players.find((p) => p.id === snapshot!.teammate!.player_id)?.effects
            .block_cast,
          spell_copierReady(snapshot.units, snapshot.teammate.player_id),
        );
      const notices = cardNotices.visible(performance.now());
      if (!snapshot.result && notices.length) {
        ctx.save();
        ctx.font = `${Math.max(11, 14 * l.scale)}px sans-serif`;
        ctx.fillStyle = visual.colors.text;
        ctx.textAlign = "center";
        notices.forEach((text, i) =>
          ctx.fillText(text, r.width / 2, l.field.y + 20 + i * 18 * l.scale),
        );
        ctx.restore();
      }
      const seconds = Math.floor(snapshot.elapsed);
      ctx.textAlign = "center";
      ctx.fillStyle = visual.colors.text;
      ctx.font = `${Math.max(12, cfg.timerFont * l.scale)}px sans-serif`;
      ctx.fillText(
        `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`,
        l.timer.x,
        l.timer.y,
      );
      if (snapshot.result) {
        ctx.fillStyle = visual.colors.text;
        ctx.font = `${Math.max(20, 36 * l.scale)}px sans-serif`;
        ctx.fillText(
          snapshot.result.outcome === "draw"
            ? "平局"
            : snapshot.result.outcome === "team_winner"
              ? snapshot.players.find((p) => p.id === playerId)?.team ===
                snapshot.result.team
                ? "胜利"
                : "失败"
              : snapshot.result.player_id === playerId
                ? "胜利"
                : "失败",
          r.width / 2,
          r.height * 0.45,
        );
      }
      if (performance.now() < noticeUntil) {
        ctx.fillStyle = visual.colors.accent;
        ctx.font = `${Math.max(12, cfg.timerFont * l.scale)}px sans-serif`;
        ctx.fillText(
          cfg.manaNotice.text,
          r.width / 2,
          noticeY(r.height, cfg.manaNotice.y, l.timer.y, l.scale),
        );
      }
    }
    if (snapshot && l) { presentedLayout = l; presentedTick = snapshot.tick; presentedSnapshot = snapshot; presentedGeometry = {width: r.width, height: r.height, mode: mode()}; }
    else { presentedLayout = null; presentedSnapshot = null; presentedGeometry = null; presentedTick = null; }
    const ready = inputReady(inputLayout());
    if (ready && canvas.dataset.inputReady !== "true") {
      canvas.dataset.inputReady = "true";
      inputTrace("battle.rendered_ready", {tick: snapshot!.tick});
    } else if (!ready) delete canvas.dataset.inputReady;
    requestAnimationFrame(render);
  }
  requestAnimationFrame(render);
  return () => {
    running = false;
    window.removeEventListener("blur", cancelInput);
    window.removeEventListener("pagehide", pageHide);
    document.removeEventListener("visibilitychange", visibilityInput);
    unbindDisplayMode();
    metrics.dispose();
    interaction.cancel();
    socket?.close();
  };
}
const battleMarkup = `<canvas id="field" aria-label="战场与卡牌"></canvas><aside id="debug"><span id="status">正在连接…</span><button id="return-launcher" hidden>返回主页</button><details><summary>诊断</summary><span id="diagnostics">诊断数据收集中…</span></details><label>布局 <select id="layout-mode"><option value="auto">自动</option><option value="desktop">电脑</option><option value="mobile">手机</option></select></label><label>网络更新频率 <select id="network-rate">${["60", "30", "20", "15"].map((x) => `<option value="${x}">${x} Hz</option>`).join("")}</select></label></aside><div id="battle-actions"><button id="rescue-teammate" hidden>救援队友</button></div>`;
const app = document.querySelector<HTMLElement>("#app")!;
let advertisedController: string | null = null;
let inBattle = false,
  joining = false,
  disposeBattle: (() => void) | null = null,
  disposeLauncher: (() => void) | null = null;
function battlePage(entry?: BattleEntry, existing?: WebSocket) {
  if (inBattle) return;
  disposeLauncher?.();
  disposeLauncher = null;
  inBattle = true;
  history.pushState({ page: "battle" }, "", "/battle");
  app.innerHTML = battleMarkup;
  void startBattle(entry, existing)
    .then((dispose) => {
      if (inBattle) disposeBattle = dispose;
      else dispose();
    })
    .catch(() => {
      existing?.close();
      const status = document.querySelector<HTMLElement>("#status");
      if (status) status.textContent = "配置加载失败";
    });
}
/** Exit after displaying a server-authoritative result. */
export function returnFromVerifiedBattleEnd(
  keepRoom = false,
  finishedBattle?: string,
) {
  if (!inBattle) return;
  try {
    if (keepRoom && finishedBattle)
      sessionStorage.setItem("cg-duo-finished-battle-v1", finishedBattle);
    else sessionStorage.removeItem("cg-room-session-v1");
    sessionStorage.removeItem(battleSessionKey);
  } catch {}
  inBattle = false;
  disposeBattle?.();
  disposeBattle = null;
  history.replaceState({ page: "launcher" }, "", "/");
  launcherPage();
}
function launcherPage() {
  disposeLauncher?.();
  app.replaceChildren();
  const host = document.createElement("div");
  host.className = "launcher-page";
  const title = document.createElement("h1");
  title.textContent = "Common Ground";
  host.append(title);
  const helpButton = document.createElement("button");
  helpButton.className = "cg-guide-button";
  helpButton.textContent = "使用指南";
  const help = document.createElement("dialog");
  help.className = "cg-guide-dialog";
  help.setAttribute("aria-label", "使用指南");
  const heading = document.createElement("h2");
  heading.textContent = "使用指南";
  const close = document.createElement("button");
  close.textContent = "关闭";
  close.className = "cg-guide-close";
  close.onclick = () => help.close();
  const body = document.createElement("div");
  body.className = "cg-help-body";
  const sections = [
    ["1. 怎么开始？", "打开朋友或游戏管理员发给你的游戏链接，不用下载或安装软件。目前游戏还在测试中，可能会遇到错误。"],
    ["2. 怎么获得游戏权限？", "如果需要授权，点击「设置」，选择要玩的服务器。有授权码：输入授权码，点击「激活授权码」。没有授权码：点击「申请使用权」，等待管理员同意。如果以前已经获得授权，可以在主页的「选择已保存授权」中选择，不用重新申请。"],
    ["3. 怎么配卡？", "选择已有卡组，或新建一个卡组。选满八张普通卡和三张伙伴卡，回响可以不选。修改会自动保存。如果已经点击「准备」，请先取消准备再修改。"],
    ["4. 怎么和朋友一起玩？", "选择单排或双排，点击「创建房间」，把房间码发给朋友。朋友输入房间码后点击「加入房间」。单排只需要至少一人获得授权；双排需要四个人都获得同一个服务器的授权。大家选好卡组并点击「准备」后，游戏会自动开始。"],
    ["5. 连不上怎么办？", "掉线后先等待游戏重新连接。如果进不了房间，请确认大家使用同一个游戏入口，房间码也没有输错。如果无法获得授权或仍然无法进入，请联系提供游戏链接的人。除非对方要求，否则不用修改页面上的控制端设置。"],
    ["6. 怎么反馈问题？", "点击下方问卷，告诉我们遇到了什么问题、当时做了什么，并附上页面右下角的版本号。有截图也可以一起提供，但不要发送授权码或授权文件。"],
  ];
  for (const [name, content] of sections) {
    const h = document.createElement("h3"); h.textContent = name;
    const p = document.createElement("p"); p.textContent = content;
    body.append(h, p);
  }
  const feedback = document.createElement("a");
  feedback.href = CG_FEEDBACK_URL;
  feedback.target = "_blank";
  feedback.rel = "noopener noreferrer";
  feedback.textContent = "问题反馈（打开问卷）";
  body.append(feedback);
  help.append(heading, close, body);
  helpButton.onclick = () => help.showModal();
  const version = document.createElement("span");
  version.className = "cg-build-version";
  version.textContent = __CG_PROJECT_VERSION__;
  host.append(helpButton, help, version);
  const displayLabel = document.createElement("label");
  displayLabel.className = "launcher-display-mode";
  displayLabel.textContent = "显示模式 ";
  const displaySelect = document.createElement("select");
  displaySelect.setAttribute("aria-label", "显示模式");
  for (const [value, text] of [
    ["auto", "自动"],
    ["desktop", "电脑"],
    ["mobile", "手机"],
  ]) {
    const option = document.createElement("option");
    option.value = value;
    option.textContent = text;
    displaySelect.append(option);
  }
  displayLabel.append(displaySelect);
  host.append(displayLabel);
  const unbindLauncherDisplay = bindDisplayMode(displaySelect);
  app.append(host);
  const columns = document.createElement("div");
  columns.className = "launcher-columns";
  const deckHost = document.createElement("div");
  const roomHost = document.createElement("div");
  roomHost.className = "launcher-actions";
  columns.append(deckHost, roomHost);
  host.append(columns);
  const getLoadout = mountLoadoutEditor(deckHost, definitions, configHash);
  let alive = true,
    pendingSocket: WebSocket | null = null,
    joinEpoch = 0;
  const dispose = mountLauncher(
    roomHost,
    getLoadout,
    configHash,
    async (entry) => {
      const previous = readBattleSession();
      if (
        previous &&
        previous.battle_id === entry.battle_id &&
        previous.player_slot === entry.player_slot
      ) {
        const epoch = joinEpoch;
        joining = true;
        try {
          let last: unknown;
          for (
            let attempt = 0;
            attempt < 3 && alive && epoch === joinEpoch;
            attempt++
          ) {
            try {
              const current = readBattleSession();
              if (!current) break;
              const socket = await resumeBattle(current, (ws) => {
                pendingSocket = ws;
              });
              pendingSocket = null;
              joining = false;
              if (alive && !inBattle && epoch === joinEpoch)
                battlePage(entry, socket);
              else socket.close();
              return;
            } catch (error) {
              pendingSocket = null;
              if (epoch !== joinEpoch) return;
              last = error;
              if (error instanceof BattleAddressError) throw error;
              await new Promise((r) => setTimeout(r, 1000));
            }
          }
          if (epoch !== joinEpoch) return;
          throw last ?? Error("战斗恢复失败");
        } finally {
          joining = false;
        }
      }
      if (!alive || pendingSocket) throw Error("正在等待入场");
      const socket = new WebSocket(
        browserBattleAddress(entry.battle_url, location.protocol),
      );
      pendingSocket = socket;
      joining = true;
      history.pushState(
        { page: "joining" },
        "",
        location.pathname + location.search,
      );
      try {
        await new Promise<void>((resolve, reject) => {
          const deadline = setTimeout(
            () => reject(Error("等待双方入场超时")),
            60000,
          );
          const fail = () => {
            clearTimeout(deadline);
            reject(Error("战斗连接未能建立，当前票据不能重复使用"));
          };
          socket.onopen = () =>
            socket.send(
              JSON.stringify({
                type: "join_battle",
                battle_id: entry.battle_id,
                player_slot: entry.player_slot,
                ticket: entry.ticket,
              }),
            );
          socket.onerror = fail;
          socket.onclose = fail;
          socket.onmessage = (event) => {
            try {
              const m = JSON.parse(String(event.data));
              if (m.type === "error") {
                fail();
                return;
              }
              if (m.type === "welcome") {
                if (m.player_id !== entry.player_slot) throw Error("slot");
                (socket as BufferedSocket).__cgSelfTarget =
                  m.self_target === true;
                saveBattleSession(entry, m.resume_token);
              }
              if (m.type === "snapshot") {
                socket.send(
                  JSON.stringify({
                    type: "ack",
                    seq: m.seq,
                    token: m.ack_token,
                  }),
                );
                if (m.tick > 0) {
                  (socket as BufferedSocket).__cgBufferedFrame = String(
                    event.data,
                  );
                  clearTimeout(deadline);
                  resolve();
                }
              }
            } catch {
              fail();
            }
          };
        });
        joining = false;
        if (alive && !inBattle) {
          pendingSocket = null;
          battlePage(entry, socket);
        } else socket.close();
      } catch (e) {
        joining = false;
        pendingSocket = null;
        socket.close();
        throw e;
      }
    },
    () => {
      joinEpoch++;
      pendingSocket?.close();
      pendingSocket = null;
    },
    advertisedController,
  );
  disposeLauncher = () => {
    unbindLauncherDisplay();
    alive = false;
    joinEpoch++;
    pendingSocket?.close();
    pendingSocket = null;
    dispose();
    getLoadout.dispose();
  };
}
window.addEventListener("popstate", () => {
  if (inBattle || joining) {
    history.pushState(
      { page: inBattle ? "battle" : "launcher" },
      "",
      inBattle ? "/battle" : "/",
    );
    return;
  }
  launcherPage();
});
if (location.pathname === "/battle") {
  const saved = readBattleSession();
  app.textContent = saved
    ? "正在恢复战斗…"
    : "战斗会话无法恢复，请返回 Launcher。";
  const link = document.createElement("a");
  link.href = "/";
  link.textContent = "返回 Launcher";
  link.onclick = () => {
    try {
      sessionStorage.removeItem(battleSessionKey);
      sessionStorage.removeItem("cg-room-session-v1");
    } catch {}
  };
  app.append(link);
  if (saved)
    void (async () => {
      const until = Date.now() + 25000;
      for (let attempt = 0; attempt < 8 && Date.now() < until; attempt++) {
        try {
          const latest = readBattleSession();
          if (!latest) break;
          const ws = await resumeBattle(latest);
          battlePage({ ...latest, ticket: "" }, ws);
          return;
        } catch (error) {
          if (error instanceof BattleAddressError) {
            app.firstChild!.textContent = error.message;
            return;
          }
          await new Promise((r) => setTimeout(r, 2500));
        }
      }
      app.firstChild!.textContent = "自动恢复已停止，可刷新页面重试或返回 Launcher。";
    })();
} else if (new URLSearchParams(location.search).get("legacy") === "1")
  battlePage();
else
  void (async () => {
    try {
      const r = await fetch("/runtime-config.json", { cache: "no-store" });
      if (r.ok) {
        const value = await r.json();
        if (typeof value.controller_url === "string")
          advertisedController = value.controller_url;
      }
    } catch {
      /* Optional runtime configuration; existing local default remains. */
    }
    launcherPage();
  })();
