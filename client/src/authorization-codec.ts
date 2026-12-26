/** Canonical authorization v1 messages. No credential storage or transmission. */
const enc = new TextEncoder();
const bytes = (x: string) => enc.encode(x);
const cat = (...parts: Uint8Array[]) => {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
};
function str(s: string) {
  const b = bytes(s);
  if (!b.length || b.length > 256) throw Error("invalid_identifier");
  const n = new Uint8Array(4);
  new DataView(n.buffer).setUint32(0, b.length);
  return cat(n, b);
}
function u64(n: bigint) {
  const out = new Uint8Array(8);
  new DataView(out.buffer).setBigUint64(0, n);
  return out;
}
export function registrationMessage(r: {
  pairId: string;
  serverId: string;
  version: number;
  a: Uint8Array;
  b: Uint8Array;
}) {
  if (
    r.a.length !== 32 ||
    r.b.length !== 32 ||
    !Number.isInteger(r.version) ||
    r.version < 0 ||
    r.version > 0xffffffff
  )
    throw Error("invalid_registration");
  const v = new Uint8Array(4);
  new DataView(v.buffer).setUint32(0, r.version);
  return cat(
    bytes("CommonGround\0M5.4\0registration\0v1\0"),
    str(r.pairId),
    str(r.serverId),
    v,
    r.a,
    r.b,
  );
}
export function onlineMessage(
  request: string,
  message: string,
  codeHash: Uint8Array,
  registration: Uint8Array,
  aSignature: Uint8Array,
  bSignature: Uint8Array,
) {
  const text = bytes(message);
  if (
    [...message].length > 200 ||
    /[\u0000-\u001f\u007f-\u009f]/u.test(message) ||
    codeHash.length !== 32 ||
    aSignature.length !== 64 ||
    bSignature.length !== 64
  )
    throw Error("invalid_online_message");
  const size = new Uint8Array(4);
  new DataView(size.buffer).setUint32(0, text.length);
  return cat(
    bytes("CommonGround\0M5.13\0online\0v1\0"),
    str(request),
    size,
    text,
    codeHash,
    registration,
    aSignature,
    bSignature,
  );
}
export function receivedMessage(request: string, pair: string) {
  return cat(
    bytes("CommonGround\0M5.13\0received\0v1\0"),
    str(request),
    str(pair),
  );
}
export function applicationMessage(a: {
  serverId: string;
  roomId: string;
  requestId: string;
  slot: number;
  pairId: string;
  configHash: Uint8Array;
  nonce: Uint8Array;
  issuedAt: bigint;
  expiresAt: bigint;
}) {
  if (
    ![1, 2, 3, 4].includes(a.slot) ||
    a.configHash.length !== 32 ||
    a.nonce.length !== 32
  )
    throw Error("invalid_application");
  return cat(
    bytes("CommonGround\0M5.4\0application\0v1\0"),
    str(a.serverId),
    str(a.roomId),
    str(a.requestId),
    new Uint8Array([a.slot]),
    str(a.pairId),
    a.configHash,
    a.nonce,
    u64(a.issuedAt),
    u64(a.expiresAt),
  );
}
export function controllerMessage(
  application: Uint8Array,
  signature: Uint8Array,
) {
  if (signature.length !== 64) throw Error("invalid_signature");
  return cat(
    bytes("CommonGround\0M5.4\0controller-approval\0v1\0"),
    application,
    signature,
  );
}
export function revocationMessage(r: {
  serverId: string;
  pairId: string;
  actor: number;
  nonce: Uint8Array;
  issuedAt: bigint;
  expiresAt: bigint;
}) {
  if (![1, 2].includes(r.actor) || r.nonce.length !== 32)
    throw Error("invalid_revocation");
  return cat(
    bytes("CommonGround\0M5.4\0revocation\0v1\0"),
    str(r.serverId),
    str(r.pairId),
    new Uint8Array([r.actor]),
    r.nonce,
    u64(r.issuedAt),
    u64(r.expiresAt),
  );
}
