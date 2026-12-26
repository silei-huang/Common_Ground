/** Intersect explicitly configured levels with the confirmed rarity limits. */
export function legalCardLevels(def: Record<string, unknown>): number[] {
  const rarity =
    (
      {
        common: 1,
        rare: 3,
        epic: 6,
        legendary: 9,
        radiant: 9,
        abyss: 9,
      } as Record<string, number>
    )[String(def.quality)] ?? 1;
  const min = Math.max(
    rarity,
    Number(def.minimum_level ?? 1),
    Number(
      (def.parameters as Record<string, number> | undefined)?.base_level ?? 1,
    ),
  );
  const declared = Object.keys((def.levels ?? {}) as object);
  if (declared.length)
    return declared
      .map(Number)
      .filter((n) => Number.isInteger(n) && n >= min && n <= 18)
      .sort((a, b) => a - b);
  return Array.from({ length: Math.max(0, 19 - min) }, (_, i) => min + i);
}
