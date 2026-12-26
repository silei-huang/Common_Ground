/** Display-only ordering; stable kind IDs break ties independently of locale. */
export type DeckSort =
  | "cost_asc"
  | "cost_desc"
  | "level_asc"
  | "level_desc"
  | "quality_asc"
  | "quality_desc";
const quality: Record<string, number> = {
  common: 0,
  rare: 1,
  epic: 2,
  legendary: 3,
  forbidden: 4,
  abyss: 4,
  radiant: 5,
};
export function sortCatalog<T extends Record<string, unknown>>(
  entries: [string, T][],
  sort: DeckSort,
  level: (kind: string) => number,
): [string, T][] {
  const [field, direction] = sort.split("_");
  const sign = direction === "desc" ? -1 : 1;
  const value = ([id, def]: [string, T]) =>
    field === "cost"
      ? Number(def.base_cost ?? 0)
      : field === "level"
        ? level(id)
        : (quality[String(def.quality)] ?? 6);
  return entries
    .slice()
    .sort(
      (a, b) =>
        sign * (value(a) - value(b)) ||
        (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0),
    );
}
