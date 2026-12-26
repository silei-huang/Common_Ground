import type { Card, Point, Snapshot } from "./model";
import { toScreen } from "./projection.ts";
import type { Projection } from "./projection.ts";
import { worldToView } from "./viewpoint.ts";

/** Identify an explicit self selection; the server still validates the cast. */
export function selfTargetIntent(
  snapshot: Snapshot,
  card: Card | undefined,
  playerId: number | null,
  target: Point,
  pointer: Point,
  projection: Projection,
  bodyRadius: number,
): boolean {
  if (playerId === null || card?.friendly_target_range == null) return false;
  const own = snapshot.players.find((p) => p.id === playerId);
  if (!own || own.health <= 0) return false;
  const distance = Math.hypot(
    target.x - own.position.x,
    target.y - own.position.y,
  );
  const search =
    card.preview_type === "circle" ? Math.max(0, card.preview_radius ?? 0) : 0;
  const team = own.team ?? (playerId === 1 ? "a" : "b");
  const screen = toScreen(
    worldToView(own.position, snapshot.width, team === "b" ? 2 : 1),
    projection,
  );
  if (
    distance > own.hit_radius + search &&
    Math.hypot(pointer.x - screen.x, pointer.y - screen.y) > bodyRadius
  )
    return false;
  return (
    !snapshot.players.some(
      (p) =>
        p.id !== playerId &&
        p.team === team &&
        !p.downed &&
        Math.hypot(target.x - p.position.x, target.y - p.position.y) <=
          p.hit_radius + search &&
        (Math.hypot(target.x - p.position.x, target.y - p.position.y) <
          distance ||
          (Math.hypot(target.x - p.position.x, target.y - p.position.y) ===
            distance &&
            p.id < playerId)),
    ) &&
    !(snapshot.units ?? []).some(
      (u) =>
        u.team === team &&
        u.heal_target !== false &&
        u.health > 0 &&
        Math.hypot(target.x - u.position.x, target.y - u.position.y) <=
          u.hit_radius + search &&
        (Math.hypot(target.x - u.position.x, target.y - u.position.y) <
          distance ||
          (Math.hypot(target.x - u.position.x, target.y - u.position.y) ===
            distance &&
            u.id < playerId)),
    )
  );
}
