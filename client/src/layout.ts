import { makePaddedProjection, projectPoint } from "./projection.ts";
import type { Calibration, Projection } from "./projection.ts";
import type { Snapshot } from "./model";
export function layout(
  width: number,
  height: number,
  s: Snapshot,
  calibration?: Calibration,
): Projection {
  return makePaddedProjection(
    s.width,
    s.height,
    width,
    height,
    24,
    calibration,
  );
}

export type Rect = { x: number; y: number; width: number; height: number };
export type LayoutConfig = {
  desktop: Design;
  mobile: Design;
  fieldWidth: number;
  offsets: number[];
  widths: number[];
  colors: Record<string, string>;
  targetRadius: number;
  previewRadius: number;
  previewWidth: number;
  lineWidth: number;
  unitPointRadius: number;
  healthWidth: number;
  healthOffset: number;
  healthHeight: number;
  hudFont: number;
  timerFont: number;
  manaNotice: { duration: number; text: string; y: number };
  disarmEffect: { fillAlpha: number; edgeAlpha: number };
};
type Design = {
  width: number;
  height: number;
  fieldTop: number;
  cardTop: number;
  cardBottom: number;
  manaY: number;
  cancelTop: number;
  colors?: Record<string, string>;
};
export type LayoutData = {
  projection: Projection;
  cards: Rect[];
  cancel: Rect;
  field: Rect;
  mana: Rect;
  echo: Rect;
  timer: { x: number; y: number };
  scale: number;
  mode: "mobile" | "desktop";
};
export function computeLayout(
  width: number,
  height: number,
  mode: "mobile" | "desktop",
  cfg: LayoutConfig,
  world: { width: number; height: number; mode?: "duo" },
  calibration: Calibration,
): LayoutData {
  if (!(width > 0 && height > 0)) throw new RangeError("invalid viewport");
  const d = cfg[mode],
    scale = Math.min(width / d.width, height / d.height),
    cx = width / 2,
    top = (height - d.height * scale) / 2;
  const cards = cfg.offsets.map((offset, i) => {
    const w = cfg.widths[i] * scale;
    const h =
      (d.cardBottom - d.cardTop - (i === 0 ? 15 : i === 6 ? 34 : 0)) * scale;
    return {
      x: cx + offset * scale - w / 2,
      y: top + d.cardBottom * scale - h,
      width: w,
      height: h,
    };
  });
  // Reserve the entire HUD/cancellation band before sizing the projected field.
  const hudTop = Math.min(
    ...cards.map((card) => card.y),
    top + d.cancelTop * scale,
  );
  // Reserve room for the read-only allied action bar in duo. Both the
  // projected arena and its inverse use the resulting viewport unchanged.
  const teammateBottom =
    world.mode === "duo"
      ? Math.max(66, 70 * scale) +
        (Math.max(
          top + d.manaY * scale + 6 * scale,
          ...cards.map((card) => card.y + card.height),
        ) -
          Math.min(...cards.map((card) => card.y))) *
          0.5 +
        8 * scale
      : 0;
  const fieldTop = Math.max(60, top + 34 * scale, teammateBottom);
  const corners = [
    projectPoint(0, 0, calibration),
    projectPoint(world.width, 0, calibration),
    projectPoint(0, world.height, calibration),
    projectPoint(world.width, world.height, calibration),
  ];
  const left = Math.min(...corners.map((p) => p.x)),
    right = Math.max(...corners.map((p) => p.x)),
    upper = Math.min(...corners.map((p) => p.y)),
    lower = Math.max(...corners.map((p) => p.y));
  const projectedScale = Math.max(
    1,
    Math.min(
      (width - 16 * scale) / (right - left),
      (hudTop - fieldTop - 8 * scale) / (lower - upper),
    ),
  );
  const fieldWidth = projectedScale * (right - left),
    fieldHeight = projectedScale * (lower - upper);
  const fieldY =
      fieldTop + Math.max(0, (hudTop - 8 * scale - fieldTop - fieldHeight) / 2),
    fieldX = cx - fieldWidth / 2;
  const projection: Projection = {
    scale: projectedScale,
    offsetX: fieldX - left * projectedScale,
    offsetY: fieldY - upper * projectedScale,
    worldWidth: world.width,
    worldHeight: world.height,
    calibration,
  };
  return {
    projection,
    cards,
    cancel: { x: 0, y: hudTop, width, height: Math.max(0, height - hudTop) },
    field: { x: fieldX, y: fieldY, width: fieldWidth, height: fieldHeight },
    mana: {
      x: cx - 195 * scale,
      y: top + d.manaY * scale - 6 * scale,
      width: 390 * scale,
      height: 12 * scale,
    },
    echo: {
      x: cards[0].x - 70 * scale,
      y: cards[0].y,
      width: 65 * scale,
      height: cards[0].height,
    },
    timer: { x: cx, y: top + 25 * scale },
    scale,
    mode,
  };
}
export function contains(r: Rect, p: { x: number; y: number }): boolean {
  return (
    p.x >= r.x && p.x <= r.x + r.width && p.y >= r.y && p.y <= r.y + r.height
  );
}
