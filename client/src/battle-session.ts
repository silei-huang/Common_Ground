import { browserBattleAddress } from "./controller-address.ts";
import type { BattleEntry } from "./launcher";

export const battleSessionKey = "cg-battle-session-v1";
export type BattleSession = {
  battle_id: string;
  player_slot: number;
  battle_url: string;
  resume_token: string;
};
export type BufferedSocket = WebSocket & {
  __cgBufferedFrame?: string;
  __cgSelfTarget?: boolean;
};
export function saveBattleSession(entry: BattleEntry, token: unknown) {
  if (typeof token !== "string" || !/^[0-9a-f]{64}$/.test(token))
    throw Error("无效恢复凭据");
  sessionStorage.setItem(
    battleSessionKey,
    JSON.stringify({
      battle_id: entry.battle_id,
      player_slot: entry.player_slot,
      battle_url: entry.battle_url,
      resume_token: token,
    }),
  );
}
export function readBattleSession(): BattleSession | null {
  try {
    const x = JSON.parse(sessionStorage.getItem(battleSessionKey) ?? "null");
    if (
      x &&
      typeof x.battle_id === "string" &&
      [1, 2, 3, 4].includes(x.player_slot) &&
      typeof x.battle_url === "string" &&
      typeof x.resume_token === "string" &&
      /^[0-9a-f]{64}$/.test(x.resume_token)
    )
      return x;
  } catch {}
  return null;
}
export async function resumeBattle(
  session: BattleSession,
  onSocket?: (ws: WebSocket) => void,
): Promise<WebSocket> {
  const ws = new WebSocket(
    browserBattleAddress(session.battle_url, location.protocol),
  );
  onSocket?.(ws);
  try {
    await new Promise<void>((resolve, reject) => {
      const deadline = setTimeout(() => reject(Error("战斗恢复超时")), 8000);
      const fail = () => {
        clearTimeout(deadline);
        reject(Error("战斗恢复失败"));
      };
      ws.onopen = () =>
        ws.send(
          JSON.stringify({
            type: "resume_battle",
            version: 1,
            battle_id: session.battle_id,
            player_slot: session.player_slot,
            ticket: session.resume_token,
          }),
        );
      ws.onerror = fail;
      ws.onclose = fail;
      ws.onmessage = (event) => {
        try {
          const m = JSON.parse(String(event.data));
          if (m.type === "error") {
            fail();
            return;
          }
          if (m.type === "welcome") {
            if (m.player_id !== session.player_slot) throw Error("slot");
            (ws as BufferedSocket).__cgSelfTarget = m.self_target === true;
            saveBattleSession({ ...session, ticket: "" }, m.resume_token);
          } else if (m.type === "snapshot") {
            ws.send(
              JSON.stringify({ type: "ack", seq: m.seq, token: m.ack_token }),
            );
            if (m.tick > 0 || m.result) {
              (ws as BufferedSocket).__cgBufferedFrame = String(event.data);
              clearTimeout(deadline);
              resolve();
            }
          }
        } catch {
          fail();
        }
      };
    });
    return ws;
  } catch (error) {
    ws.close();
    throw error;
  }
}
