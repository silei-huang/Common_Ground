/** Advisory world-space geometry from the configuration whose hash the server accepted. */
import { constrainCast } from "./projection.ts";
import type { Card, Point } from "./model.ts";

type Definition = Record<string, unknown>;
type Detail = {
  parameters: Record<string, unknown>;
  levels: Record<string, unknown>;
};
type Options = {
  card: Card;
  definition: Definition;
  detail: Detail;
  origin: Point;
  target: Point;
  facing: number;
  team: "a" | "b";
  width: number;
  height: number;
  mode?: "duo";
  overrides?: Record<string, Record<string, Record<string, number>>>;
  sourceRadius: number;
  reversed?: boolean;
  hostileTarget?: Point | null;
};
export type SummonPreview = {
  target: Point;
  range: number | null;
  minX: number;
  maxX: number;
  footprints: { center: Point; radius: number }[];
  uncertain: boolean;
  legal: boolean;
};
/** An uncertain result must not suggest that the requested point is a spawn. */
export function showSummonAimPoint(preview: SummonPreview, point: Point): boolean {
  return !preview.uncertain && !preview.footprints.some(
    body => Math.hypot(body.center.x - point.x, body.center.y - point.y) < 1e-9,
  );
}
export function showFallbackCastPreview(
  preview: SummonPreview | null,
  kind: string,
  placementUnavailable: boolean,
): boolean {
  return !placementUnavailable && (!preview || kind !== "point");
}
const num = (v: unknown): number | null =>
  typeof v === "number" && Number.isFinite(v) ? v : null;
const clamp = (p: Point, width: number, height: number): Point => ({
  x: Math.max(0, Math.min(width, p.x)),
  y: Math.max(0, Math.min(height, p.y)),
});

/** Mirror the existing server placement order without changing the sent command. */
export function summonPlacementPreview(o: Options): SummonPreview | null {
  const d = o.definition;
  const effect = String(d.effect_id ?? "");
  const category = String(d.category ?? "");
  if (category !== "summon" && category !== "companion" && effect !== "player_clone") return null;

  const level = o.card.effect_level ?? o.card.level;
  const keys = Object.keys(o.detail.levels).map(Number).filter(Number.isFinite).sort((a, b) => a - b);
  const lastLevel = keys.at(-1);
  const levelKey = o.detail.levels[String(level)] !== undefined || lastLevel === undefined || level <= lastLevel ? level : lastLevel;
  const levelValues = o.detail.levels[String(levelKey)];
  const overrideLevels = o.mode === "duo"
    ? o.overrides?.[String(d.kind ?? o.card.effect_kind ?? o.card.kind)]
    : undefined;
  const overrideKeys = Object.keys(overrideLevels ?? {}).map(Number).filter(Number.isFinite).sort((a, b) => a - b);
  const lastOverride = overrideKeys.at(-1);
  const overrideLevel = overrideLevels?.[String(level)] !== undefined || lastOverride === undefined || level <= Math.max(lastOverride, lastLevel ?? lastOverride)
    ? level : lastOverride;
  // Geometry fields are not among the server's continuous-growth fields; a
  // table's last geometry value is retained for levels above its maximum.
  const values: Record<string, unknown> = {
    ...o.detail.parameters,
    ...(levelValues && typeof levelValues === "object" ? levelValues : {}),
    ...overrideLevels?.[String(overrideLevel)],
  };
  const maxDistance = num(d.max_cast_distance);
  const range = category === "companion" ? maxDistance
    : values.clamp_target_range === 1 || (category === "summon" && maxDistance !== null)
      ? num(d.target_range) ?? maxDistance : null;
  const half = d.current_half_only === true;
  const minX = half && (category === "companion" ? o.team === "b" : o.origin.x > o.width / 2) ? o.width / 2 : 0;
  const maxX = half && minX === 0 ? o.width / 2 : o.width;
  const raw = range === null
    ? o.reversed ? clamp(o.target, o.width, o.height) : o.target
    : constrainCast(o.origin, o.target, range, o.width, o.height);
  const target = range === null ? raw : {
    x: Math.max(minX, Math.min(maxX, raw.x)),
    y: Math.max(0, Math.min(o.height, raw.y)),
  };
  const radius = effect === "player_clone" ? o.sourceRadius : num(values.radius);
  const footprints: SummonPreview["footprints"] = [];
  const add = (point: Point, r = radius) => {
    if (r !== null && r > 0) footprints.push({ center: clamp(point, o.width, o.height), radius: r });
  };
  let uncertain = false;
  const dx = target.x - o.origin.x, dy = target.y - o.origin.y;
  const length = Math.hypot(dx, dy);
  const direction = length > 1e-12 ? { x: dx / length, y: dy / length }
    : { x: Math.cos(o.facing), y: Math.sin(o.facing) };
  const normal = { x: -direction.y, y: direction.x };
  const offset = (forward: number, side: number): Point => ({
    x: target.x + direction.x * forward + normal.x * side,
    y: target.y + direction.y * forward + normal.y * side,
  });
  const value = (key: string) => num(values[key]);
  switch (effect) {
    case "control_immune_carrot":
      break; // Attached State; no independently placed body.
    case "animal_eater": {
      const enemy = o.hostileTarget, min = value("spawn_min"), ratio = value("spawn_ratio");
      if (!enemy || min === null || ratio === null) { uncertain = true; break; }
      const x = enemy.x - o.origin.x, y = enemy.y - o.origin.y;
      const distance = Math.hypot(x, y);
      const v = distance > 1e-12 ? { x: x / distance, y: y / distance }
        : { x: Math.cos(o.facing), y: Math.sin(o.facing) };
      const travel = Math.max(min, distance * ratio);
      add({ x: o.origin.x + v.x * travel, y: o.origin.y + v.y * travel });
      break;
    }
    case "ball_striker": {
      const distance = value("spawn_offset");
      if (distance === null) { uncertain = true; break; }
      add({ x: o.origin.x + direction.x * distance, y: o.origin.y + direction.y * distance });
      break;
    }
    case "twin_fighters":
    case "self_protecting_statue": {
      const side = value("formation_offset");
      if (side === null) { uncertain = true; break; }
      add(offset(0, side)); add(offset(0, -side)); break;
    }
    case "three_fighters": {
      const front = value("formation_forward"), side = value("formation_side");
      const leader = value("leader_radius"), aide = value("aide_radius");
      if (front === null || side === null || leader === null || aide === null) { uncertain = true; break; }
      add(target, leader); add(offset(front, side), aide); add(offset(front, -side), aide); break;
    }
    case "biting_flies": {
      const back = value("formation_back"), side = value("formation_side");
      if (back === null || side === null) { uncertain = true; break; }
      add(target); add(offset(-back, side)); add(offset(-back, -side)); break;
    }
    case "six_spiders": {
      const ring = value("formation_radius");
      if (ring === null) { uncertain = true; break; }
      add(target);
      for (let i = 0; i < 5; i++) {
        const angle = 2 * Math.PI * i / 5;
        add(offset(ring * Math.cos(angle), ring * Math.sin(angle)));
      }
      break;
    }
    case "one_book": add(o.origin); break;
    case "three_books": for (let i = 0; i < 3; i++) add(o.origin); break;
    default: if (radius !== null) add(target); else uncertain = true;
  }
  const legal = target.x >= minX && target.x <= maxX && target.y >= 0 && target.y <= o.height;
  return { target, range, minX, maxX, footprints, uncertain, legal };
}
