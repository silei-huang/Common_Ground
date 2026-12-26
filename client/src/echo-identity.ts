/** Client-side echo identity; server remains authoritative. */
export const echoIds = [
  "expensive_spell_caster",
  "cheap_spell_caster",
  "six_companion_carrier",
  "resource_converter",
  "teleporter",
  "normal_attack_striker",
  "healer",
  "five_cost_animal_strengthener",
  "big_animal_strengthener",
  "three_colored",
  "bond_strengthener",
  "dark_caster_commander",
  "card_order_strengthener",
] as const;
export type Echo = (typeof echoIds)[number] | null;
export function isEchoId(value: unknown): value is NonNullable<Echo> {
  return echoIds.some((id) => id === value);
}
