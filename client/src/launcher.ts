/// <reference types="vite/client" />
declare const __CG_SOFTWARE_VERSION__: string;
import { applicationMessage, revocationMessage } from "./authorization-codec";
import {
  browserControllerAddress,
  battleConnectionMessage,
  requireAuthorizationBattleAddress,
} from "./controller-address";
import {
  listAuthorizations,
  listPending,
  saveAuthorization,
  requestOnlineAuthorization,
  resumeOnlineAuthorization,
  type LocalAuthorization,
} from "./online-authorization";
import type { PlayerLoadout } from "./loadout";
export type BattleEntry = {
  battle_id: string;
  player_slot: number;
  ticket: string;
  battle_url: string;
};
type Room = {
  room_id: string;
  request_id: string;
  player_slot: number;
  token: string;
  server_id?: string;
  definitions_hash?: string;
  mode?: "duo";
};
/** A signing key is imported locally from the selected PKCS#8 file, never uploaded. */
export function mountLauncher(
  host: HTMLElement,
  getLoadout: (() => PlayerLoadout) & { setLocked?: (locked: boolean) => void },
  configHash: string,
  enter: (entry: BattleEntry) => Promise<void> | void,
  cancelJoin: () => void = () => {},
  defaultController: string | null = null,
) {
  const controllerBox = document.createElement("label");
  controllerBox.textContent = "控制端 ";
  const controllerMode = document.createElement("select");
  controllerMode.setAttribute("aria-label", "控制端");
  for (const [value, text] of [
    ["default", "默认"],
    ["custom", "自定义"],
  ]) {
    const option = document.createElement("option");
    option.value = value;
    option.textContent = text;
    controllerMode.append(option);
  }
  const controllerInput = document.createElement("input");
  controllerInput.placeholder = "控制端地址";
  controllerInput.setAttribute("aria-label", "控制端地址");
  const controllerNotice = document.createElement("span");
  controllerBox.append(controllerMode, controllerInput, controllerNotice);
  host.append(controllerBox);
  const storageKey = "cg-controller-preference-v1";
  let preference: { mode: string; address: string } = {
      mode: "default",
      address: "",
    },
    authBusy = false;
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey) ?? "null");
    if (
      saved &&
      ["default", "custom"].includes(saved.mode) &&
      typeof saved.address === "string"
    )
      preference = { mode: saved.mode, address: saved.address };
  } catch {
    /* Ignore a corrupted non-sensitive preference. */
  }
  controllerMode.value = preference.mode;
  controllerInput.value = preference.address;
  controllerInput.hidden = preference.mode !== "custom";
  const controllerBase = () => {
    if (preference.mode === "custom")
      return browserControllerAddress(preference.address, location.protocol);
    if (import.meta.env.DEV) return "";
    if (
      !defaultController &&
      !["localhost", "127.0.0.1", "[::1]"].includes(location.hostname)
    )
      throw Error(
        "当前网页没有配置可达的控制端地址，请选择自定义并输入地址",
      );
    return browserControllerAddress(
      defaultController ?? "localhost:9605",
      location.protocol,
    );
  };
  const saveController = () => {
    try {
      localStorage.setItem(storageKey, JSON.stringify(preference));
    } catch {
      controllerNotice.textContent = "无法保存控制端设置";
    }
  };
  controllerMode.onchange = () => {
    if (room || authBusy) {
      controllerMode.value = preference.mode;
      controllerNotice.textContent = room
        ? "请先退出房间再切换控制端"
        : "授权处理完成后再切换控制端";
      return;
    }
    if (preference.mode !== controllerMode.value) resetSelectedAuthorization();
    preference.mode = controllerMode.value;
    controllerInput.hidden = preference.mode !== "custom";
    controllerNotice.textContent = "";
    saveController();
    void refreshAuthorizations().catch((error) => {
      authStatus.textContent = friendly(error);
    });
  };
  controllerInput.onchange = () => {
    if (room || authBusy) {
      controllerInput.value = preference.address;
      controllerNotice.textContent = room
        ? "请先退出房间再切换控制端"
        : "授权处理完成后再切换控制端";
      return;
    }
    try {
      browserControllerAddress(controllerInput.value, location.protocol);
      if (preference.address !== controllerInput.value.trim())
        resetSelectedAuthorization();
      preference.address = controllerInput.value.trim();
      controllerNotice.textContent = "";
      saveController();
      void refreshAuthorizations().catch((error) => {
        authStatus.textContent = friendly(error);
      });
    } catch (error) {
      controllerNotice.textContent =
        error instanceof Error ? error.message : "地址无效";
    }
  };
  const panel = document.createElement("div");
  panel.className = "room-panel";
  const row = (label: string, element: HTMLElement) => {
    const box = document.createElement("label");
    box.textContent = label + " ";
    box.append(element);
    panel.append(box);
    return box;
  };
  const server = document.createElement("input");
  server.type = "hidden";
  const pair = document.createElement("input");
  pair.type = "hidden";
  const key = document.createElement("input");
  key.type = "file";
  key.accept = ".json,.der,.pk8,application/json,application/octet-stream";
  const keyRow = row("导入授权文件", key);
  const matchMode = document.createElement("select");
  matchMode.setAttribute("aria-label", "对战模式");
  for (const [v, t] of [
    ["solo", "单排 1v1"],
    ["duo", "双排 2v2"],
  ]) {
    const option = document.createElement("option");
    option.value = v;
    option.textContent = t;
    matchMode.append(option);
  }
  const modeRow = row("对战模式", matchMode);
  const roomInput = document.createElement("input");
  roomInput.placeholder = "房间 ID";
  const roomRow = row("房间码", roomInput);
  const slotChoice = document.createElement("select");
  slotChoice.setAttribute("aria-label", "加入席位");
  for (const [v, t] of [
    ["", "自动分配"],
    ["2", "席位 2（B 阵营）"],
    ["3", "席位 3（A 阵营）"],
    ["4", "席位 4（B 阵营）"],
  ]) {
    const option = document.createElement("option");
    option.value = v;
    option.textContent = t;
    slotChoice.append(option);
  }
  const slotRow = row("加入席位", slotChoice);
  const seats = document.createElement("p"),
    phase = document.createElement("p"),
    copyRoom = document.createElement("button");
  copyRoom.type = "button";
  copyRoom.textContent = "复制房间码";
  copyRoom.onclick = () => {
    if (room)
      void navigator.clipboard
        .writeText(room.room_id)
        .then(() => {
          status.textContent = "房间码已复制";
        })
        .catch(() => {
          status.textContent = "无法复制，请使用安全上下文";
        });
  };
  panel.append(seats, phase, copyRoom);
  const chosenServer = document.createElement("p");
  panel.append(chosenServer);
  const status = document.createElement("p");
  status.setAttribute("role", "status");
  status.textContent = "创建或加入房间";
  panel.append(status);
  let room: Room | null = null,
    readyVersion = 0,
    readyPending = false,
    readyUnknown = false,
    recoveryUnavailable = false;
  const queuedFiles = new Map<string, File>();
  const pendingIntents = new Set<string>();
  let lastGeneration: number | null = null;
  const roomStorage = "cg-room-session-v1";
  const rememberRoom = () => {
    try {
      if (room)
        sessionStorage.setItem(
          roomStorage,
          JSON.stringify({ controller: controllerBase(), room }),
        );
      else sessionStorage.removeItem(roomStorage);
    } catch {
      /* Browser storage may be unavailable. */
    }
  };
  async function localSigningKey(
    expectedServer: string,
    expectedPair: string,
    expectedUrl?: string,
    file = key.files?.[0],
  ): Promise<CryptoKey> {
    if (!file || !crypto.subtle) throw Error("请选择授权文件并使用安全上下文");
    if (file.size > 65536) throw Error("授权文件过大");
    const source = new Uint8Array(await file.arrayBuffer());
    let raw = source;
    try {
      if (source.find((byte) => ![9, 10, 13, 32].includes(byte)) === 123) {
        const p = JSON.parse(new TextDecoder().decode(source));
        if (
          p.schema !== 1 ||
          p.server_id !== expectedServer ||
          p.pair_id !== expectedPair ||
          typeof p.private_pkcs8 !== "string" ||
          typeof p.a_public !== "string" ||
          !/^[0-9a-f]{64}$/i.test(p.a_public)
        )
          throw Error("授权包无效或与服务器、配对不匹配");
        requireAuthorizationBattleAddress(p.server_url, expectedUrl);
        raw = Uint8Array.from(atob(p.private_pkcs8), (c) => c.charCodeAt(0));
        const signing = await crypto.subtle.importKey(
          "pkcs8",
          raw,
          { name: "Ed25519" },
          false,
          ["sign"],
        );
        const publicKey = await crypto.subtle.importKey(
          "raw",
          new Uint8Array(
            p.a_public.match(/../g).map((v: string) => parseInt(v, 16)),
          ),
          { name: "Ed25519" },
          false,
          ["verify"],
        );
        const probe = new TextEncoder().encode(
          "CommonGround local package validation v1",
        );
        if (
          !(await crypto.subtle.verify(
            "Ed25519",
            publicKey,
            await crypto.subtle.sign("Ed25519", signing, probe),
            probe,
          ))
        )
          throw Error("授权包公私钥不匹配");
        return signing;
      }
      throw Error(
        "这是旧版私钥文件，不能直接用作授权包；请使用完成授权向导生成的 A 授权包",
      );
    } finally {
      raw.fill(0);
      source.fill(0);
    }
  }
  let authorizationEpoch = 0;
  key.onchange = () => {
    const requestId = ++authorizationEpoch,
      previous = selectedAuthorization;
    void (async () => {
      server.value = "";
      pair.value = "";
      chosenServer.textContent = "";
      const file = key.files?.[0];
      if (!file) {
        selectedAuthorization = null;
        return;
      }
      if (!file.name.endsWith(".json"))
        throw Error(
          "这是旧版私钥文件，不能直接用作授权包；请使用完成授权向导生成的 A 授权包",
        );
      let p;
      try {
        p = JSON.parse(await file.text());
      } catch {
        throw Error("授权文件无效，请选择完整授权包");
      }
      if (
        p.schema !== 1 ||
        typeof p.server_id !== "string" ||
        typeof p.pair_id !== "string" ||
        typeof p.server_url !== "string"
      )
        throw Error("授权文件格式过旧或无效，请选择完整授权包");
      await localSigningKey(p.server_id, p.pair_id, p.server_url, file);
      if (requestId !== authorizationEpoch) return;
      if (
        !selectedAuthorization ||
        p.id !== selectedAuthorization.id ||
        p.private_pkcs8 !== selectedAuthorization.private_pkcs8
      ) {
        const identity = controllerIdentity(),
          item: LocalAuthorization = {
            id: identity + "\u0000" + p.server_id + "\u0000" + p.pair_id,
            controller: identity,
            server_id: p.server_id,
            server_url: p.server_url,
            pair_id: p.pair_id,
            a_public: p.a_public,
            private_pkcs8: p.private_pkcs8,
          };
        const existing = (await listAuthorizations(identity)).find(
          (value) => value.id === item.id,
        );
        if (requestId !== authorizationEpoch) return;
        if (
          existing &&
          (existing.a_public !== item.a_public ||
            existing.server_url !== item.server_url ||
            existing.private_pkcs8 !== item.private_pkcs8)
        )
          throw Error("授权与本地已有记录冲突，未覆盖");
        if (existing) throw Error("该授权已存在，未重复导入");
        await saveAuthorization(item);
        if (requestId !== authorizationEpoch) return;
        selectedAuthorization = item;
        let option = Array.from(savedChoice.options).find(
          (x) => x.value === item.id,
        );
        if (!option) {
          option = document.createElement("option");
          option.value = item.id;
          option.textContent =
            (getNames(namesKey)[item.id] ||
              "授权 " + item.pair_id.slice(0, 8)) +
            " · " +
            serverLabel(item.server_id);
          savedChoice.append(option);
          settingsChoice.append(option.cloneNode(true));
        }
        savedChoice.value = item.id;
        settingsChoice.value = item.id;
        try {
          localStorage.setItem("cg-selected-authorization-v1", item.id);
        } catch {}
      }
      server.value = p.server_id;
      pair.value = p.pair_id;
      syncAuthorizationDetails();
      chosenServer.textContent = "服务器：" + serverLabel(p.server_id);
      status.textContent = "已读取服务器授权配置";
      if (room) await queueAuthorization();
      renderState();
    })().catch((e) => {
      if (requestId !== authorizationEpoch) return;
      key.value = "";
      selectedAuthorization = previous;
      if (previous) {
        const transfer = new DataTransfer();
        transfer.items.add(
          new File(
            [JSON.stringify({ schema: 1, ...previous })],
            "authorization.json",
            { type: "application/json" },
          ),
        );
        key.files = transfer.files;
        savedChoice.value = previous.id;
        settingsChoice.value = previous.id;
        server.value = previous.server_id;
        pair.value = previous.pair_id;
        chosenServer.textContent = "服务器：" + serverLabel(previous.server_id);
      } else savedChoice.value = "";
      status.textContent = String(e);
      renderState();
    });
  };
  const friendly = (error: unknown) => {
    const message = error instanceof Error ? error.message : String(error);
    if (
      message.includes("server rejected authorization") ||
      message.includes("invalid signed room authorization")
    )
      return "这项服务器授权未能通过验证；房间仍在，请联系授权提供者或更换授权后重试";
    if (message.includes("server gateway unavailable"))
      return "服务器当前无法连接，请稍后重试";
    if (/[\u4e00-\u9fff]/.test(message)) return message;
    return "操作未完成，请检查房间状态后重试";
  };
  let active = true;
  const revokedKey = "cg-local-revocations-v1";
  const revocations = (): Record<string, unknown> => {
    const value = JSON.parse(localStorage.getItem(revokedKey) ?? "{}");
    if (!value || typeof value !== "object" || Array.isArray(value))
      throw Error("本地授权状态损坏");
    return value;
  };
  const api = async (path: string, method: string, body?: unknown) => {
    let response: Response;
    const base = controllerBase();
    try {
      response = await fetch(base + path, {
        method,
        signal: AbortSignal.timeout(12000),
        headers: {
          ...(room && path.startsWith("/rooms/") ? { Authorization: "Bearer " + room.token } : {}),
          ...(body ? { "Content-Type": "application/json" } : {}),
        },
        ...(body ? { body: JSON.stringify(body) } : {}),
      });
    } catch (error) {
      if (
        error instanceof Error &&
        /安全网页|当前网页没有配置/.test(error.message)
      )
        throw error;
      throw Error(`无法连接控制端（${preference.mode === "custom" ? "自定义" : "默认"}：${base || location.origin}；${error instanceof Error && error.name === "TimeoutError" ? "请求超时" : "网络或跨域错误"}）；请重试`);
    }
    const text = await response.text();
    if (!response.ok) {
      const error = Error(
        response.status === 502 && text === "controller unavailable"
          ? "控制端网关已连接，但无法连接内部控制端"
          : text || `HTTP ${response.status}`,
      ) as Error & { status?: number };
      error.status = response.status;
      throw error;
    }
    return JSON.parse(text);
  };
  let seatPreviewEpoch = 0,
    showSeatChoice = false;
  slotRow.hidden = true;
  const updateSeatPreview = async () => {
    const id = roomInput.value.trim(),
      epoch = ++seatPreviewEpoch;
    slotChoice.replaceChildren(new Option("自动分配", ""));
    slotChoice.disabled = true;
    showSeatChoice = false;
    slotRow.hidden = true;
    if (!/^[0-9a-f]{32}$/.test(id)) return;
    try {
      const data = await api("/rooms/" + id + "/seats", "GET");
      if (epoch !== seatPreviewEpoch || roomInput.value.trim() !== id || room)
        return;
      if (
        !["solo", "duo"].includes(data.mode) ||
        !Array.isArray(data.occupied) ||
        data.occupied.length !== (data.mode === "duo" ? 4 : 2) ||
        !data.occupied.every((v: unknown) => typeof v === "boolean")
      )
        throw Error("席位信息无效");
      for (let i = 1; i < data.occupied.length; i++) {
        const option = new Option(
          `席位 ${i + 1}${data.mode === "duo" ? (i % 2 ? "（B 阵营）" : "（A 阵营）") : ""}：${data.occupied[i] ? "已占用" : "可加入"}`,
          String(i + 1),
        );
        option.disabled = data.occupied[i] || !data.available;
        slotChoice.add(option);
      }
      showSeatChoice =
        data.mode === "duo" &&
        data.available &&
        data.occupied.slice(1).filter((occupied: boolean) => !occupied).length >
          1;
      slotChoice.disabled = !showSeatChoice;
      slotRow.hidden = !showSeatChoice;
    } catch {
      if (epoch === seatPreviewEpoch)
        status.textContent = "无法读取房间席位，请检查房间码";
    }
  };
  roomInput.addEventListener("input", () => {
    void updateSeatPreview();
  });
  slotChoice.replaceChildren(new Option("自动分配", ""));
  slotChoice.disabled = true;
  const queueAuthorization = async () => {
    if (!room || !key.files?.[0] || !pair.value.trim()) return;
    const id = JSON.stringify([server.value.trim(), pair.value.trim()]);
    if (revocations()[id]) throw Error("此配对已在本机撤销");
    if (pendingIntents.has(id)) return;
    queuedFiles.set(id, key.files[0]);
    pendingIntents.add(id);
    try {
      await api("/rooms/" + room.room_id + "/intent", "POST", {
        server_id: server.value.trim(),
        pair_id: pair.value.trim(),
      });
    } catch (error) {
      pendingIntents.delete(id);
      throw error;
    }
  };
  const settingsButton = document.createElement("button");
  settingsButton.type = "button";
  settingsButton.textContent = "设置";
  host.append(settingsButton);
  const settings = document.createElement("dialog");
  settings.className = "launcher-settings";
  settings.setAttribute("aria-label", "设置");
  const heading = document.createElement("h2");
  heading.textContent = "设置";
  const closeSettings = document.createElement("button");
  closeSettings.type = "button";
  closeSettings.textContent = "关闭";
  closeSettings.onclick = () => settings.close();
  settings.append(heading, closeSettings);
  host.append(settings);
  settingsButton.onclick = () => {
    settings.showModal();
    void refreshAuthorizations().catch((error) => {
      authStatus.textContent = friendly(error);
    });
  };
  const authPanel = document.createElement("section");
  authPanel.className = "authorization-panel";
  const authSummary = document.createElement("h3");
  authSummary.textContent = "申请或激活授权";
  authPanel.append(authSummary);
  settings.append(authPanel);
  const serverChoice = document.createElement("select");
  serverChoice.setAttribute("aria-label", "申请目标服务器");
  const message = document.createElement("input");
  message.placeholder = "申请留言（可选）";
  message.maxLength = 200;
  const codeInput = document.createElement("input");
  codeInput.placeholder = "一次性授权码";
  const savedChoice = document.createElement("select");
  savedChoice.setAttribute("aria-label", "已保存授权");
  host.insertBefore(savedChoice, settingsButton);
  const authStatus = document.createElement("p");
  authStatus.setAttribute("role", "status");
  authPanel.append(serverChoice, message, codeInput);
  settings.append(authStatus);
  const authManage = document.createElement("section");
  const manageSummary = document.createElement("h3");
  manageSummary.textContent = "授权管理";
  const settingsChoice = document.createElement("select");
  settingsChoice.setAttribute("aria-label", "设置中的当前授权");
  authManage.append(manageSummary, settingsChoice, keyRow);
  settings.append(authManage);
  const controllerIdentity = () =>
    new URL(controllerBase() || location.origin, location.href).origin;
  let selectedAuthorization: LocalAuthorization | null = null;
  function resetSelectedAuthorization() {
    authorizationEpoch++;
    knownServers = {};
    serverChoice.replaceChildren();
    key.value = "";
    server.value = "";
    pair.value = "";
    chosenServer.textContent = "";
    selectedAuthorization = null;
    savedChoice.replaceChildren();
    queuedFiles.clear();
    pendingIntents.clear();
    renderState();
  }
  const selectionLocked = () =>
    readyPending ||
    readyUnknown ||
    (!!room &&
      (!!latest?.ready[room.player_slot - 1] ||
        !!latest?.processing ||
        !!latest?.battle_allocated));
  const selectAuthorization = (item: LocalAuthorization) => {
    if (
      selectionLocked() &&
      selectedAuthorization !== null &&
      item.id !== selectedAuthorization.id
    ) {
      savedChoice.value = selectedAuthorization?.id ?? "";
      settingsChoice.value = savedChoice.value;
      authStatus.textContent = "请先取消准备后切换授权";
      return;
    }
    selectedAuthorization = item;
    savedChoice.value = item.id;
    settingsChoice.value = item.id;
    syncAuthorizationDetails();
    try {
      localStorage.setItem("cg-selected-authorization-v1", item.id);
    } catch {}
    const transfer = new DataTransfer();
    transfer.items.add(
      new File([JSON.stringify({ schema: 1, ...item })], "authorization.json", {
        type: "application/json",
      }),
    );
    key.files = transfer.files;
    key.dispatchEvent(new Event("change"));
  };
  const namesKey = "cg-authorization-display-names-v1",
    serverNamesKey = "cg-server-display-names-v1";
  const getNames = (key: string): Record<string, string> => {
    try {
      const value = JSON.parse(localStorage.getItem(key) ?? "{}");
      return value && typeof value === "object" && !Array.isArray(value)
        ? value
        : {};
    } catch {
      return {};
    }
  };
  let knownServers: Record<string, string> = {};
  let refreshSequence = 0;
  const serverLabel = (id: string) =>
    getNames(serverNamesKey)[id] ||
    knownServers[id] ||
    "服务器 " + id.slice(0, 8);
  const refreshAuthorizations = async () => {
    const sequence = ++refreshSequence,
      refreshEpoch = authorizationEpoch,
      identity = controllerIdentity();
    const stored = await listAuthorizations(identity);
    let servers: { servers: { id: string; name: string }[] } | null = null;
    try {
      servers = await api("/online/servers", "GET");
    } catch (error) {
      if (active && sequence === refreshSequence) authStatus.textContent = friendly(error);
    }
    if (
      !active ||
      sequence !== refreshSequence ||
      identity !== controllerIdentity() ||
      refreshEpoch !== authorizationEpoch
    )
      return;
    if (servers) {
      const previousServer = serverChoice.value;
      knownServers = Object.fromEntries(
        servers.servers.map((item) => [item.id, item.name]),
      );
      serverChoice.replaceChildren();
      for (const item of servers.servers) {
        const option = document.createElement("option");
        option.value = item.id;
        option.textContent = serverLabel(item.id);
        serverChoice.append(option);
      }
      if (Array.from(serverChoice.options).some(o => o.value === previousServer)) serverChoice.value = previousServer;
    }
    savedChoice.replaceChildren();
    const placeholder = document.createElement("option");
    placeholder.value = "";
    placeholder.textContent = "选择已保存授权";
    savedChoice.append(placeholder);
    const available = stored.filter(
      (item) => !revocations()[JSON.stringify([item.server_id, item.pair_id])],
    );
    for (const item of available) {
      const option = document.createElement("option");
      option.value = item.id;
      option.textContent =
        (getNames(namesKey)[item.id] || "授权 " + item.pair_id.slice(0, 8)) +
        " · " +
        serverLabel(item.server_id);
      savedChoice.append(option);
    }
    settingsChoice.replaceChildren(
      ...Array.from(savedChoice.options, (option) => option.cloneNode(true)),
    );
    savedChoice.onchange = () => {
      const item = available.find((value) => value.id === savedChoice.value);
      if (item) selectAuthorization(item);
      else {
        savedChoice.value = selectedAuthorization?.id ?? "";
        settingsChoice.value = savedChoice.value;
      }
    };
    settingsChoice.onchange = () => {
      savedChoice.value = settingsChoice.value;
      savedChoice.dispatchEvent(new Event("change"));
      settingsChoice.value = savedChoice.value;
    };
    const remembered = localStorage.getItem("cg-selected-authorization-v1");
    const item =
      available.find((value) => value.id === remembered) ??
      (available.length === 1 ? available[0] : undefined);
    if (item) selectAuthorization(item);
  };
  const authButton = (
    label: string,
    fn: () => Promise<void>,
    target: HTMLElement = authPanel,
  ) => {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = label;
    button.onclick = () => {
      if (authBusy) { authStatus.textContent = "授权正在处理，请稍后重试"; return; }
      authBusy = true;
      button.disabled = true;
      void fn()
        .catch((error) => {
          authStatus.textContent = friendly(error);
        })
        .finally(() => {
          authBusy = false;
          button.disabled = false;
        });
    };
    target.append(button);
  };
  authButton("刷新服务器", refreshAuthorizations);
  const requestAuthorization = async (code: string | null) => {
    if (!serverChoice.value) throw Error("请选择服务器");
    authStatus.textContent = "正在申请授权";
    const item = await requestOnlineAuthorization(
      api,
      controllerIdentity(),
      serverChoice.value,
      message.value,
      code,
      () => {
        authStatus.textContent = "等待 服务器 管理员批准";
      },
    );
    codeInput.value = "";
    await refreshAuthorizations();
    selectAuthorization(item);
    authStatus.textContent = "授权已保存并选择";
  };
  authButton("申请使用权", () => requestAuthorization(null));
  authButton("激活授权码", () => requestAuthorization(codeInput.value.trim()));
  authButton(
    "导出已选授权",
    async () => {
      if (!selectedAuthorization) throw Error("请先选择已保存授权");
      if (
        !window.confirm(
          `将导出 ${getNames(namesKey)[selectedAuthorization.id] || "授权 " + selectedAuthorization.pair_id.slice(0, 8)}。文件包含私钥，请妥善保密。继续导出？`,
        )
      )
        return;
      const { server_id, server_url, pair_id, a_public, private_pkcs8 } =
        selectedAuthorization;
      const url = URL.createObjectURL(
        new Blob(
          [
            JSON.stringify({
              schema: 1,
              server_id,
              server_url,
              pair_id,
              a_public,
              private_pkcs8,
            }),
          ],
          { type: "application/json" },
        ),
      );
      try {
        const link = document.createElement("a");
        link.href = url;
        link.download = "common-ground-authorization.json";
        link.click();
      } finally {
        setTimeout(() => URL.revokeObjectURL(url), 0);
      }
    },
    authManage,
  );
  const nameSection = document.createElement("section");
  const nameTitle = document.createElement("h3");
  nameTitle.textContent = "名称与授权详情";
  nameSection.append(nameTitle);
  settings.append(nameSection);
  const authName = document.createElement("input");
  authName.placeholder = "授权显示名称";
  authName.setAttribute("aria-label", "授权显示名称");
  const serverName = document.createElement("input");
  serverName.placeholder = "服务器备注";
  serverName.setAttribute("aria-label", "服务器备注");
  const detail = document.createElement("pre");
  detail.className = "authorization-detail";
  nameSection.append(authName, serverName, detail);
  function syncAuthorizationDetails() {
    const item = selectedAuthorization;
    authName.value = item ? getNames(namesKey)[item.id] || "" : "";
    serverName.value = item
      ? getNames(serverNamesKey)[item.server_id] || ""
      : "";
    detail.textContent = item
      ? `服务器 ID: ${item.server_id}\n配对 ID: ${item.pair_id}\n连接地址: ${item.server_url}`
      : "";
  }
  authButton(
    "查看当前授权详情",
    async () => {
      if (!selectedAuthorization) throw Error("请先选择已保存授权");
      const item = selectedAuthorization;
      authName.value = getNames(namesKey)[item.id] || "";
      serverName.value = getNames(serverNamesKey)[item.server_id] || "";
      detail.textContent = `服务器 ID: ${item.server_id}\n配对 ID: ${item.pair_id}\n连接地址: ${item.server_url}`;
    },
    nameSection,
  );
  authButton(
    "保存名称",
    async () => {
      if (!selectedAuthorization) throw Error("请先选择已保存授权");
      const names = getNames(namesKey),
        servers = getNames(serverNamesKey);
      names[selectedAuthorization.id] = authName.value.trim();
      servers[selectedAuthorization.server_id] = serverName.value.trim();
      localStorage.setItem(namesKey, JSON.stringify(names));
      localStorage.setItem(serverNamesKey, JSON.stringify(servers));
      await refreshAuthorizations();
      if (selectedAuthorization)
        chosenServer.textContent =
          "服务器：" + serverLabel(selectedAuthorization.server_id);
      authStatus.textContent = "名称已保存";
    },
    nameSection,
  );
  let syncing = false;
  const synchronize = async () => {
    if (syncing) return;
    syncing = true;
    try {
      const entries = revocations();
      for (const [id, value] of Object.entries(entries)) {
        const item = value as {
          record?: { expires_at?: number };
          confirmed?: boolean;
        };
        if (
          !item.record ||
          item.confirmed ||
          typeof item.record.expires_at !== "number" ||
          item.record.expires_at <= Math.floor(Date.now() / 1000)
        )
          continue;
        try {
          const result = await api(
            "/authorization/revoke",
            "POST",
            item.record,
          );
          if (result.server_confirmed) {
            const latest = revocations(),
              current = latest[id] as { record?: unknown } | undefined;
            if (
              JSON.stringify(current?.record) === JSON.stringify(item.record)
            ) {
              latest[id] = { ...item, confirmed: true };
              localStorage.setItem(revokedKey, JSON.stringify(latest));
            }
          }
        } catch {
          /* Remains disabled locally; retry while the signed record is valid. */
        }
      }
    } finally {
      syncing = false;
    }
  };
  const syncTimer = setInterval(() => {
    void synchronize().catch(() => {});
  }, 10000);
  void synchronize().catch(() => {});
  const buttons: Record<string, HTMLButtonElement> = {};
  const button = (label: string, action: () => Promise<void>) => {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = label;
    b.onclick = () => {
      b.disabled = true;
      action()
        .catch((e) => {
          status.textContent = friendly(e);
        })
        .finally(() => {
          b.disabled = false;
          renderState();
        });
    };
    panel.append(b);
    buttons[label] = b;
  };
  button("创建", async () => {
    room = await api("/rooms", "POST", {
      automatic: true,
      ...(matchMode.value === "duo" ? { mode: "duo" } : {}),
    });
    rememberRoom();
    roomInput.value = room!.room_id;
    status.textContent = "房间已创建";
    await queueAuthorization();
    renderState();
  });
  button("加入", async () => {
    room = await api(
      "/rooms/" + encodeURIComponent(roomInput.value.trim()) + "/join",
      "POST",
      slotChoice.value ? { player_slot: Number(slotChoice.value) } : undefined,
    );
    rememberRoom();
    if (room?.server_id) server.value = room.server_id;
    status.textContent = "已加入房间";
    await queueAuthorization();
    renderState();
  });
  buttons["创建"].textContent = "创建房间";
  buttons["加入"].textContent = "加入房间";
  button("准备", async () => {
    if (!room) throw Error("先创建或加入房间");
    const current = room;
    const deck = getLoadout();
    const normalized = {
      cards: deck.cards.map((c) => ({ kind: c.kind, level: c.level })),
      companions: deck.companions.map((c) => ({
        kind: c.kind,
        level: c.level,
      })),
      echo: deck.echo,
    };
    readyPending = true;
    getLoadout.setLocked?.(true);
    try {
      await api("/rooms/" + current.room_id + "/prepare", "POST", {
        loadout: normalized,
        definitions_hash: configHash,
        software_version: __CG_SOFTWARE_VERSION__,
      });
    } catch (error) {
      readyVersion++;
      readyUnknown = true;
      throw error;
    } finally {
      readyPending = false;
    }
    if (room !== current) return;
    readyVersion++;
    if (latest) latest.ready[current.player_slot - 1] = true;
    getLoadout.setLocked?.(true);
    status.textContent = "已准备";
  });
  button("取消准备", async () => {
    if (!room) throw Error("先创建或加入房间");
    const current = room;
    await api("/rooms/" + current.room_id + "/unprepare", "POST");
    cancelJoin();
    if (room !== current) return;
    readyVersion++;
    if (latest) latest.ready[current.player_slot - 1] = false;
    getLoadout.setLocked?.(false);
    status.textContent = "已取消准备";
  });
  button("重试", async () => {
    if (!room) throw Error("先创建或加入房间");
    if (!key.files?.[0] || !pair.value) throw Error("请先选择服务器授权");
    pendingIntents.delete(
      JSON.stringify([server.value.trim(), pair.value.trim()]),
    );
    await queueAuthorization();
    status.textContent = "正在重试服务器申请";
  });
  button("撤销授权", async () => {
    if (!key.files?.[0] || !pair.value.trim() || !server.value.trim())
      throw Error("需要 服务器 ID、配对 ID 和 A 私钥");
    if (!crypto.subtle) throw Error("需要 HTTPS 或本机安全上下文才能签名");
    const now = Math.floor(Date.now() / 1000),
      nonce = crypto.getRandomValues(new Uint8Array(32)),
      fields = {
        serverId: room?.server_id ?? server.value.trim(),
        pairId: pair.value.trim(),
        actor: 1,
        nonce,
        issuedAt: BigInt(now),
        expiresAt: BigInt(now + 120),
      };
    const signing = await localSigningKey(fields.serverId, fields.pairId);
    const signature = new Uint8Array(
      await crypto.subtle.sign("Ed25519", signing, revocationMessage(fields)),
    );
    const record = {
        type: "revoke_pair",
        server_id: fields.serverId,
        pair_id: fields.pairId,
        actor: 1,
        nonce: [...nonce],
        issued_at: now,
        expires_at: now + 120,
        signature: [...signature],
      },
      entries = revocations();
    const id = JSON.stringify([fields.serverId, fields.pairId]);
    entries[id] = { record, confirmed: false };
    localStorage.setItem(revokedKey, JSON.stringify(entries));
    try {
      const result = await api("/authorization/revoke", "POST", record);
      if (result.server_confirmed) {
        const latest = revocations(),
          current = latest[id] as { record?: unknown } | undefined;
        if (JSON.stringify(current?.record) === JSON.stringify(record)) {
          latest[id] = { record, confirmed: true };
          localStorage.setItem(revokedKey, JSON.stringify(latest));
        }
      }
      status.textContent = result.server_confirmed
        ? "撤销已由 服务器 确认"
        : "本地已禁用，等待 服务器 确认";
    } catch {
      status.textContent =
        "本地已禁用；控制端未确认，将在签名有效期内重试";
    }
  });
  authManage.append(buttons["撤销授权"]);
  button("退出房间", async () => {
    if (!room) throw Error("先创建或加入房间");
    await api("/rooms/" + room.room_id + "/leave", "POST");
    cancelJoin();
    room = null;
    rememberRoom();
    latest = null;
    readyUnknown = false;
    readyVersion++;
    queuedFiles.clear();
    pendingIntents.clear();
    lastGeneration = null;
    failedGeneration = null;
    status.textContent = "已退出房间";
    renderState();
  });
  button("放弃本地恢复", async () => {
    cancelJoin();
    room = null;
    rememberRoom();
    latest = null;
    readyUnknown = false;
    recoveryUnavailable = false;
    readyVersion++;
    queuedFiles.clear();
    pendingIntents.clear();
    lastGeneration = null;
    failedGeneration = null;
    status.textContent = "已放弃本地恢复；原房间可能保留至服务端超时";
    renderState();
  });
  let latest: {
    joined: boolean[];
    ready: boolean[];
    confirmed: boolean[];
    battle_allocated: boolean;
    processing: boolean;
    queue_length: number;
    application_error?: string | null;
  } | null = null;
  function renderState() {
    const inRoom = !!room;
    savedChoice.disabled = selectionLocked();
    settingsChoice.disabled = selectionLocked();
    key.disabled = selectionLocked();
    roomRow.hidden = inRoom;
    slotRow.hidden = inRoom || !showSeatChoice;
    modeRow.hidden = inRoom;
    keyRow.hidden = false;
    seats.hidden = !inRoom;
    phase.hidden = !inRoom;
    copyRoom.hidden = !inRoom;
    for (const name of ["创建", "加入"]) buttons[name].hidden = inRoom;
    for (const name of ["准备", "取消准备"]) buttons[name].hidden = true;
    buttons["退出房间"].hidden = !inRoom;
    buttons["放弃本地恢复"].hidden = !inRoom || !recoveryUnavailable;
    buttons["重试"].hidden = !inRoom || !latest?.application_error;
    buttons["撤销授权"].hidden = !pair.value;
    getLoadout.setLocked?.(
      readyPending ||
        readyUnknown ||
        (!!room && !!latest?.ready[room.player_slot - 1]),
    );
    if (!room) return;
    seats.textContent = `房间 ${room.room_id.slice(0, 8)}…`;
    phase.textContent = "正在读取房间状态";
    if (!latest) return;
    const slot = room.player_slot - 1;
    phase.textContent = latest.battle_allocated
      ? "服务器已分配，正在进入战斗"
      : !latest.joined.every(Boolean)
        ? "等待其他玩家"
        : latest.processing
          ? "正在申请服务器"
          : latest.queue_length
            ? "排队中"
            : "等待服务器授权";
    seats.textContent =
      `房间 ${room.room_id.slice(0, 8)}…  |  ` +
      latest.joined
        .map(
          (joined, i) =>
            `玩家 ${i + 1}${room?.mode === "duo" ? (i % 2 ? "（B）" : "（A）") : ""}：${joined ? `已加入，${latest!.ready[i] ? "已准备" : "未准备"}` : "等待加入"}`,
        )
        .join("  |  ");
    buttons["准备"].hidden =
      latest.ready[slot] || latest.processing || latest.battle_allocated;
    buttons["取消准备"].hidden = !latest.ready[slot];
  }
  try {
    const saved = JSON.parse(sessionStorage.getItem(roomStorage) ?? "null");
    if (
      saved?.controller === controllerBase() &&
      typeof saved.room?.room_id === "string" &&
      typeof saved.room?.token === "string" &&
      [1, 2, 3, 4].includes(saved.room?.player_slot)
    ) {
      room = saved.room;
      roomInput.value = room!.room_id;
      readyUnknown = true;
      status.textContent = "正在恢复房间";
    }
  } catch {
    /* Invalid session data is never trusted by Controller. */
  }
  renderState();
  let pollingRoom = false,
    signingChallenge = false,
    entering = false,
    failedGeneration: number | null = null;
  const challengeTimer = setInterval(() => {
    void (async () => {
      if (!active || !room || signingChallenge || pollingRoom) return;
      pollingRoom = true;
      try {
        const current = room,
          version = readyVersion;
        let r;
        try {
          r = await api("/rooms/" + current.room_id, "GET");
        } catch (error) {
          if (active && room === current) {
            const code = (error as Error & { status?: number }).status;
            if (code === 401 || code === 403 || code === 404) {
              room = null;
              rememberRoom();
              latest = null;
              readyUnknown = false;
              recoveryUnavailable = false;
              getLoadout.setLocked?.(false);
              renderState();
              status.textContent = "房间已失效，请重新创建或加入";
            } else {
              recoveryUnavailable = true;
              renderState();
              phase.textContent = "房间服务暂时无法连接，请检查连接后重试";
            }
          }
          return;
        }
        if (!active || room !== current || version !== readyVersion) return;
        readyUnknown = false;
        recoveryUnavailable = false;
        const changed =
          lastGeneration !== null && lastGeneration !== r.generation;
        if (changed) {
          pendingIntents.clear();
          failedGeneration = null;
        }
        lastGeneration = r.generation;
        if (!r.processing && !r.queue_length && !r.battle_allocated)
          pendingIntents.clear();
        if (!r.battle_allocated)
          try {
            sessionStorage.removeItem("cg-duo-finished-battle-v1");
          } catch {}
        latest = r;
        renderState();
        if (changed && !r.battle_allocated && !r.application_error)
          await queueAuthorization();
        if (
          r.battle_allocated &&
          !entering &&
          failedGeneration !== r.generation
        ) {
          entering = true;
          try {
            const e = await api("/rooms/" + current.room_id + "/entry", "GET");
            if (!active || room !== current) return;
            let finished: string | null = null;
            try {
              finished = sessionStorage.getItem("cg-duo-finished-battle-v1");
            } catch {}
            if (finished && e.battle_id === finished) {
              entering = false;
              status.textContent = "等待上一场对局清理";
              return;
            }
            status.textContent =
              room.mode === "duo" ? "等待四名玩家进入战斗" : "等待双方进入战斗";
            await enter(e);
          } catch (error) {
            entering = false;
            if (active && room === current) {
              failedGeneration = r.generation;
              status.textContent = battleConnectionMessage(error);
            }
          }
          return;
        }
        if (r.application_error === "authorization_rejected")
          status.textContent =
            "这项服务器授权未能通过验证；房间仍在，请联系授权提供者或更换授权后重试";
        else if (r.application_error === "config_mismatch")
          status.textContent = "客户端与服务器配置不同，请更新客户端配置后重试";
        else if (r.application_error === "signature_timeout")
          status.textContent = "授权签名等待超时，请重新选择授权文件后申请";
        else if (r.application_error === "loadout_invalid")
          status.textContent = "卡组未通过校验，请返回卡组编辑检查后重试";
        else if (r.application_error)
          status.textContent =
            "服务器当前无法使用；房间仍在，请稍后重试或更换授权";
        if (!r.challenge) return;
        signingChallenge = true;
        try {
          const c = r.challenge;
          const file = queuedFiles.get(JSON.stringify([c.server_id, c.pair_id]));
          if (!file || !crypto.subtle)
            throw Error("授权文件不可用，请重新选择后申请");
          if (revocations()[JSON.stringify([c.server_id, c.pair_id])])
            throw Error("此配对已在本机撤销");
          const nonce = crypto.getRandomValues(new Uint8Array(32)),
            now = Math.floor(Date.now() / 1000),
            hash = new Uint8Array(c.config_hash);
          const fields = {
            serverId: c.server_id,
            roomId: c.room_id,
            requestId: c.request_id,
            slot: c.player_slot,
            pairId: c.pair_id,
            configHash: hash,
            nonce,
            issuedAt: BigInt(now),
            expiresAt: BigInt(now + 60),
          };
          const signing = await localSigningKey(
            c.server_id,
            c.pair_id,
            c.battle_url,
            file,
          );
          const signature = new Uint8Array(
            await crypto.subtle.sign(
              "Ed25519",
              signing,
              applicationMessage(fields),
            ),
          );
          const app = {
            server_id: c.server_id,
            room_id: c.room_id,
            request_id: c.request_id,
            player_slot: c.player_slot,
            pair_id: c.pair_id,
            config_hash: c.config_hash,
            nonce: [...nonce],
            issued_at: now,
            expires_at: now + 60,
            a_signature: [...signature],
          };
          if (!active || room !== current) return;
          try {
            const signed = await api(
              "/rooms/" + current.room_id + "/sign",
              "POST",
              app,
            );
            if (!signed.allocated) status.textContent = "已签名，等待其他玩家";
          } catch (error) {
            pendingIntents.delete(JSON.stringify([c.server_id, c.pair_id]));
            throw error;
          }
        } finally {
          signingChallenge = false;
        }
      } finally {
        pollingRoom = false;
      }
    })().catch((e) => {
      status.textContent = friendly(e);
    });
  }, 1000);
  host.append(panel);
  authBusy = true;
  void (async () => {
    try {
      await refreshAuthorizations();
      for (const item of await listPending(controllerIdentity())) {
        if (!active) return;
        const result = await resumeOnlineAuthorization(api, item, () => {
          authStatus.textContent = "等待 服务器 管理员批准";
        });
        await refreshAuthorizations();
        selectAuthorization(result);
        authStatus.textContent = "授权已恢复";
      }
    } catch (error) {
      if (active) authStatus.textContent = friendly(error);
    } finally {
      authBusy = false;
    }
  })();
  return () => {
    active = false;
    clearInterval(syncTimer);
    clearInterval(challengeTimer);
    panel.remove();
    settings.remove();
    settingsButton.remove();
    authStatus.remove();
    savedChoice.remove();
    controllerBox.remove();
  };
}
