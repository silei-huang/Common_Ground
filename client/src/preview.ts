import type { Point, Projection } from "./projection.ts";
import { toScreen, pathCorners, clippedForwardStrip } from "./projection.ts";
import { drawCircle, drawSector, polygon } from "./render.ts";
export type Preview = {
  kind:
    | "point"
    | "circle"
    | "direction"
    | "path"
    | "polygon"
    | "none"
    | "strip";
  radius?: number;
  width?: number;
  directionSpread?: number;
  directionHalfAngle?: number;
  directionRadius?: number;
  vertices?: Point[];
};
/** Advisory display only: the server receives the original input and reverses it once. */
export function indicatedTarget(
  origin: Point,
  target: Point,
  reverse: boolean,
): Point {
  return reverse
    ? { x: 2 * origin.x - target.x, y: 2 * origin.y - target.y }
    : { ...target };
}
export function previewForCard(kind: string): Preview {
  if (kind === "test_stop") return { kind: "path" };
  if (kind === "test_keep") return { kind: "circle" };
  return { kind: "point" };
}
export function drawCastPreview(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  preview: Preview,
  source: Point,
  target: Point,
  defaultRadius: number,
  defaultWidth: number,
) {
  switch (preview.kind) {
    case "none":
      break;
    case "point":
      drawCircle(ctx, p, target, 1);
      break;
    case "circle":
      drawCircle(ctx, p, target, preview.radius ?? defaultRadius);
      break;
    case "path":
      polygon(
        ctx,
        p,
        pathCorners(source, target, preview.width ?? defaultWidth),
      );
      break;
    case "strip":
      polygon(
        ctx,
        p,
        clippedForwardStrip(
          source,
          target,
          preview.width ?? defaultWidth,
          p.worldWidth,
          p.worldHeight,
          preview.radius,
        ),
      );
      break;
    case "direction": {
      if (preview.directionHalfAngle !== undefined && preview.directionRadius !== undefined) {
        drawSector(ctx, p, source, target, preview.directionRadius, preview.directionHalfAngle);
        break;
      }
      const a = toScreen(source, p);
      const dx = target.x - source.x, dy = target.y - source.y;
      const spread = preview.directionSpread;
      ctx.beginPath();
      for (const angle of spread === undefined ? [0] : [-spread, 0, spread]) {
        const c = Math.cos(angle), s = Math.sin(angle);
        const b = toScreen({ x: source.x + dx*c - dy*s, y: source.y + dx*s + dy*c }, p);
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
      }
      ctx.stroke();
      break;
    }
    case "polygon":
      polygon(ctx, p, preview.vertices ?? []);
      break;
  }
}

export function drawCastRange(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  source: Point,
  radius: number,
  maxX = p.worldWidth,
) {
  ctx.save();
  ctx.strokeStyle = "#f3dc88";
  ctx.setLineDash([5, 4]);
  ctx.beginPath();
  let open = false;
  for (let i = 0; i <= 128; i++) {
    const a = (2 * Math.PI * i) / 128,
      v = {
        x: source.x + radius * Math.cos(a),
        y: source.y + radius * Math.sin(a),
      };
    if (v.x < 0 || v.x > maxX || v.y < 0 || v.y > p.worldHeight) {
      open = false;
      continue;
    }
    const q = toScreen(v, p);
    if (open) ctx.lineTo(q.x, q.y);
    else {
      ctx.moveTo(q.x, q.y);
      open = true;
    }
  }
  ctx.stroke();
  ctx.restore();
}

/** Draw the intersection of a cast disk and its legal rectangular bounds. */
export function placementRangePolygon(source: Point, radius: number, minX: number, maxX: number, height: number): Point[] {
  let points = Array.from({length: 192}, (_, i) => {
    const angle = 2 * Math.PI * i / 192;
    return {x: source.x + radius * Math.cos(angle), y: source.y + radius * Math.sin(angle)};
  });
  for (const [axis, bound, greater] of [['x', minX, true], ['x', maxX, false], ['y', 0, true], ['y', height, false]] as const) {
    const next: Point[] = [];
    for (let i = 0; i < points.length; i++) {
      const a = points[i], b = points[(i + 1) % points.length];
      const inside = (v: Point) => greater ? v[axis] >= bound : v[axis] <= bound;
      if (inside(a)) next.push(a);
      if (inside(a) !== inside(b)) {
        const t = (bound - a[axis]) / (b[axis] - a[axis]);
        next.push({x: a.x + (b.x-a.x)*t, y: a.y + (b.y-a.y)*t});
      }
    }
    points = next;
  }
  return points;
}
export function drawPlacementRange(ctx: CanvasRenderingContext2D, p: Projection, source: Point, radius: number, minX: number, maxX: number) {
  ctx.save();
  ctx.strokeStyle = '#f3dc88';
  ctx.setLineDash([5, 4]);
  polygon(ctx, p, placementRangePolygon(source, radius, minX, maxX, p.worldHeight));
  ctx.restore();
}

/** Mirrors the server occupancy rule; preview remains advisory until command acceptance. */
export function placementAllowed(
  target: Point,
  radius: number,
  occupants: { position: Point; placement_radius?: number }[],
): boolean {
  return occupants.every(
    (o) =>
      o.placement_radius === undefined ||
      Math.hypot(target.x - o.position.x, target.y - o.position.y) >=
        radius + o.placement_radius,
  );
}
