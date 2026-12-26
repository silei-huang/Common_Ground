import type { Point } from "./model";
/** The server always uses world coordinates; player two sees a horizontal reflection. */
export function worldToView(
  point: Point,
  width: number,
  playerId: number | null,
): Point {
  return playerId === 2 ? { x: width - point.x, y: point.y } : { ...point };
}
export const viewToWorld = worldToView;
export function facingToView(angle: number, playerId: number | null): number {
  return playerId === 2 ? Math.atan2(Math.sin(angle), -Math.cos(angle)) : angle;
}
