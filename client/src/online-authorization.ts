import {
  onlineMessage,
  receivedMessage,
  registrationMessage,
} from "./authorization-codec";

export interface LocalAuthorization {
  id: string;
  controller: string;
  server_id: string;
  server_url: string;
  pair_id: string;
  a_public: string;
  private_pkcs8: string;
}
type Api = (path: string, method: string, body?: unknown) => Promise<any>;
type Pending = {
  id: string;
  controller: string;
  authorization: LocalAuthorization;
  payload: {
    request_id: string;
    a_signature: number[];
    proof: number[];
    code: string | null;
  };
};
const hex = (b: Uint8Array) =>
  Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
const b64 = (b: Uint8Array) =>
  btoa(Array.from(b, (x) => String.fromCharCode(x)).join(""));
function openDatabase(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open("common-ground-authorizations-v1", 2);
    request.onupgradeneeded = () => {
      if (!request.result.objectStoreNames.contains("authorizations"))
        request.result.createObjectStore("authorizations", { keyPath: "id" });
      if (!request.result.objectStoreNames.contains("pending"))
        request.result.createObjectStore("pending", { keyPath: "id" });
    };
    let blocked = false;
    request.onblocked = () => {
      blocked = true;
      reject(Error("本地授权数据库被其他页面占用，请关闭旧页面后重试"));
    };
    request.onsuccess = () => {
      if (blocked) { request.result.close(); return; }
      request.result.onversionchange = () => request.result.close();
      resolve(request.result);
    };
    request.onerror = () => reject(request.error);
  });
}
export async function saveAuthorization(
  value: LocalAuthorization,
): Promise<void> {
  const db = await openDatabase();
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction("authorizations", "readwrite");
      tx.objectStore("authorizations").put(value);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}
export async function listAuthorizations(
  controller: string,
): Promise<LocalAuthorization[]> {
  const db = await openDatabase();
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction("authorizations", "readonly"),
        request = tx.objectStore("authorizations").getAll();
      request.onsuccess = () =>
        resolve(
          (request.result as LocalAuthorization[]).filter(
            (x) => x.controller === controller,
          ),
        );
      request.onerror = () => reject(request.error);
    });
  } finally {
    db.close();
  }
}
async function storePending(value: Pending): Promise<void> {
  const db = await openDatabase();
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction("pending", "readwrite");
      tx.objectStore("pending").put(value);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}
export async function listPending(controller: string): Promise<Pending[]> {
  const db = await openDatabase();
  try {
    return await new Promise((resolve, reject) => {
      const request = db
        .transaction("pending", "readonly")
        .objectStore("pending")
        .getAll();
      request.onsuccess = () =>
        resolve(
          (request.result as Pending[]).filter(
            (x) => x.controller === controller,
          ),
        );
      request.onerror = () => reject(request.error);
    });
  } finally {
    db.close();
  }
}
async function finalizePending(value: Pending): Promise<void> {
  const db = await openDatabase();
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction("authorizations", "readwrite");
      tx.objectStore("authorizations").put(value.authorization);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}
async function discardPending(id: string): Promise<void> {
  const db = await openDatabase();
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction("pending", "readwrite");
      tx.objectStore("pending").delete(id);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}
export async function resumeOnlineAuthorization(
  api: Api,
  pending: Pending,
  onPending: () => void,
): Promise<LocalAuthorization> {
  let result = await api("/online/complete", "POST", pending.payload);
  if (result.status === "pending") {
    onPending();
    for (let i = 0; i < 120 && result.status === "pending"; i++) {
      await new Promise((r) => setTimeout(r, 1000));
      result = await api("/online/status", "POST", {
        request_id: pending.payload.request_id,
      });
    }
  }
  if (result.status === "rejected") {
    await discardPending(pending.id);
    throw Error(
      pending.payload.code === null
        ? "授权申请被拒绝"
        : "授权码无效、已使用或已过期",
    );
  }
  if (result.status !== "approved") throw Error("授权申请超时或未完成");
  await finalizePending(pending);
  // The local transaction has committed. A best-effort confirmation lets the
  // Controller discard its temporary B-key copy; failure retains recoverability.
  try {
    const raw = Uint8Array.from(
      atob(pending.authorization.private_pkcs8),
      (c) => c.charCodeAt(0),
    );
    try {
      const key = await crypto.subtle.importKey(
        "pkcs8",
        raw,
        { name: "Ed25519" },
        false,
        ["sign"],
      );
      const signature = new Uint8Array(
        await crypto.subtle.sign(
          "Ed25519",
          key,
          receivedMessage(pending.id, pending.authorization.pair_id),
        ),
      );
      const ack = await api("/online/complete", "POST", {
        ...pending.payload,
        received_signature: [...signature],
      });
      if (ack.status === "approved") await discardPending(pending.id);
    } finally {
      raw.fill(0);
    }
  } catch {
    /* Retain the pending confirmation for a later retry. */
  }
  return pending.authorization;
}
/** A remains in browser storage; Server receives public registration and signatures only. */
export async function requestOnlineAuthorization(
  api: Api,
  controller: string,
  serverId: string,
  message: string,
  code: string | null,
  onPending: () => void,
): Promise<LocalAuthorization> {
  if (!crypto.subtle) throw Error("需要 HTTPS 或本机安全上下文才能申请授权");
  if (code !== null && !/^[0-9a-f]{64}$/i.test(code))
    throw Error("授权码格式无效");
  const keys = (await crypto.subtle.generateKey({ name: "Ed25519" }, true, [
    "sign",
    "verify",
  ])) as CryptoKeyPair;
  const publicKey = new Uint8Array(
    await crypto.subtle.exportKey("raw", keys.publicKey),
  );
  const requestId = hex(crypto.getRandomValues(new Uint8Array(16)));
  const begin = await api("/online/begin", "POST", {
    request_id: requestId,
    server_id: serverId,
    a_public: [...publicKey],
    message,
  });
  if (
    begin.request_id !== requestId ||
    begin.server_id !== serverId ||
    typeof begin.pair_id !== "string" ||
    typeof begin.server_url !== "string" ||
    !Array.isArray(begin.b_public) ||
    !Array.isArray(begin.b_signature)
  )
    throw Error("控制端授权响应无效");
  const b = new Uint8Array(begin.b_public),
    bSignature = new Uint8Array(begin.b_signature);
  const registration = registrationMessage({
    pairId: begin.pair_id,
    serverId,
    version: 1,
    a: publicKey,
    b,
  });
  const bKey = await crypto.subtle.importKey(
    "raw",
    b,
    { name: "Ed25519" },
    false,
    ["verify"],
  );
  if (!(await crypto.subtle.verify("Ed25519", bKey, bSignature, registration)))
    throw Error("控制端签名无效");
  const aSignature = new Uint8Array(
    await crypto.subtle.sign("Ed25519", keys.privateKey, registration),
  );
  const digest =
    code === null
      ? new Uint8Array(32)
      : new Uint8Array(
          await crypto.subtle.digest(
            "SHA-256",
            new Uint8Array(code.match(/../g)!.map((x) => parseInt(x, 16))),
          ),
        );
  const proof = new Uint8Array(
    await crypto.subtle.sign(
      "Ed25519",
      keys.privateKey,
      onlineMessage(
        requestId,
        message,
        digest,
        registration,
        aSignature,
        bSignature,
      ),
    ),
  );
  const payload = {
    request_id: requestId,
    a_signature: [...aSignature],
    proof: [...proof],
    code,
  };
  const raw = new Uint8Array(
    await crypto.subtle.exportKey("pkcs8", keys.privateKey),
  );
  try {
    const value = {
      id: controller + "\u0000" + serverId + "\u0000" + begin.pair_id,
      controller,
      server_id: serverId,
      server_url: begin.server_url,
      pair_id: begin.pair_id,
      a_public: hex(publicKey),
      private_pkcs8: b64(raw),
    };
    const pending = {
      id: requestId,
      controller,
      authorization: value,
      payload,
    };
    await storePending(pending);
    return await resumeOnlineAuthorization(api, pending, onPending);
  } finally {
    raw.fill(0);
  }
}
