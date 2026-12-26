/** Local deck editing model. The server remains the authority for legality. */
export type LoadoutCard = { kind: string; level: number };
import { isEchoId, type Echo } from "./echo-identity.ts";
export type { Echo } from "./echo-identity.ts";
export type PlayerLoadout = {
  cards: LoadoutCard[];
  companions: LoadoutCard[];
  echo: Echo;
};
export type Definitions = Record<string, Record<string, unknown>>;
export function validateLoadout(
  value: PlayerLoadout,
  defs: Definitions,
): string[] {
  const errors: string[] = [];
  if (value.cards.length !== 8) errors.push("普通卡必须恰好为 8 张");
  if (value.companions.length > 3) errors.push("伙伴不能超过 3 张");
  if (
    value.echo != null &&
    !isEchoId(value.echo)
  )
    errors.push("无效回响");
  const seen = new Set<string>();
  for (const [cards, companion] of [
    [value.cards, false],
    [value.companions, true],
  ] as const)
    for (const card of cards) {
      const d = defs[card.kind];
      if (seen.has(card.kind)) errors.push(`重复卡牌：${card.kind}`);
      seen.add(card.kind);
      if (
        !d ||
        (!companion && !["spell", "summon"].includes(String(d.category))) ||
        (companion && d.category !== "companion")
      ) {
        errors.push(`无效卡牌：${card.kind}`);
        continue;
      }
      const minimum = Math.max(
        Number(d.minimum_level ?? 1),
        Number(
          (d.parameters as Record<string, number> | undefined)?.base_level ?? 1,
        ),
      );
      const levels = d.levels as Record<string, unknown> | undefined;
      if (
        !Number.isSafeInteger(card.level) ||
        card.level < minimum ||
        (levels &&
          Object.keys(levels).length > 0 &&
          !Object.hasOwn(levels, String(card.level)))
      )
        errors.push(`等级不受支持：${card.kind} ${card.level}`);
    }
  return errors;
}
