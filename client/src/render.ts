import {
  projectCircle,
  toScreen,
  toScreenEllipse,
  pathCorners,
} from "./projection.ts";
import type { Point, Projection } from "./projection.ts";
import type { Snapshot } from "./model";
import type { LayoutConfig } from "./layout.ts";

type Player = Snapshot["players"][number];
export { layout } from "./layout.ts";
export function polygon(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  points: Point[],
) {
  if (!points.length) return;
  ctx.beginPath();
  const first = toScreen(points[0], p);
  ctx.moveTo(first.x, first.y);
  for (const vertex of points.slice(1)) {
    const q = toScreen(vertex, p);
    ctx.lineTo(q.x, q.y);
  }
  ctx.closePath();
  ctx.stroke();
}
export function drawArena(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  s: Snapshot,
  cfg?: LayoutConfig,
) {
  ctx.strokeStyle = cfg?.colors.border ?? "#b7d0b8";
  ctx.lineWidth = cfg?.lineWidth ?? 2;
  polygon(ctx, p, [
    { x: 0, y: 0 },
    { x: s.width, y: 0 },
    { x: s.width, y: s.height },
    { x: 0, y: s.height },
  ]);
  const top = toScreen({ x: s.width / 2, y: 0 }, p),
    bottom = toScreen({ x: s.width / 2, y: s.height }, p);
  ctx.beginPath();
  ctx.moveTo(top.x, top.y);
  ctx.lineTo(bottom.x, bottom.y);
  ctx.stroke();
}
export function drawFieldBackground(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  color: string,
) {
  const corners = [
    { x: 0, y: 0 },
    { x: p.worldWidth, y: 0 },
    { x: p.worldWidth, y: p.worldHeight },
    { x: 0, y: p.worldHeight },
  ].map((v) => toScreen(v, p));
  ctx.save();
  ctx.fillStyle = color;
  ctx.beginPath();
  ctx.moveTo(corners[0].x, corners[0].y);
  for (const q of corners.slice(1)) ctx.lineTo(q.x, q.y);
  ctx.closePath();
  ctx.fill();
  ctx.restore();
}
export function drawCircle(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  center: Point,
  radius: number,
) {
  const ellipse = toScreenEllipse(
    projectCircle(center.x, center.y, radius, p.calibration),
    p,
  );
  ctx.beginPath();
  ctx.ellipse(
    ellipse.x,
    ellipse.y,
    ellipse.a,
    ellipse.b,
    ellipse.rotation,
    0,
    2 * Math.PI,
  );
  ctx.stroke();
}
/** Ground-space sector, projected only after its geometry is constructed. */
export function drawSector(ctx: CanvasRenderingContext2D, p: Projection, origin: Point, target: Point, radius: number, halfAngle: number) {
  const angle = Math.atan2(target.y - origin.y, target.x - origin.x);
  const points: Point[] = [origin];
  for (let i = 0; i <= 32; i++) {
    const a = angle - halfAngle + (2 * halfAngle * i) / 32;
    points.push({ x: origin.x + radius * Math.cos(a), y: origin.y + radius * Math.sin(a) });
  }
  const field = [
    { x: 0, y: 0 }, { x: p.worldWidth, y: 0 },
    { x: p.worldWidth, y: p.worldHeight }, { x: 0, y: p.worldHeight },
  ].map((v) => toScreen(v, p));
  ctx.save();
  ctx.beginPath();
  ctx.moveTo(field[0].x, field[0].y);
  for (const corner of field.slice(1)) ctx.lineTo(corner.x, corner.y);
  ctx.closePath();
  ctx.clip();
  polygon(ctx, p, points);
  ctx.restore();
}
export function drawUnit(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  player: Player,
  own: boolean,
) {
  const pos = toScreen(player.position, p),
    direction = toScreen(
      {
        x: player.position.x + Math.cos(player.facing) * player.hit_radius,
        y: player.position.y + Math.sin(player.facing) * player.hit_radius,
      },
      p,
    );
  ctx.strokeStyle = own ? "#65c9ff" : "#ffb06b";
  ctx.lineWidth = 2;
  drawCircle(ctx, p, player.position, player.hit_radius);
  ctx.fillStyle = ctx.strokeStyle;
  ctx.beginPath();
  ctx.arc(pos.x, pos.y, 3, 0, 2 * Math.PI);
  ctx.fill();
  ctx.beginPath();
  ctx.moveTo(pos.x, pos.y);
  ctx.lineTo(direction.x, direction.y);
  ctx.stroke();
  const width = 45,
    barY = pos.y - 20;
  ctx.fillStyle = "#551f26";
  ctx.fillRect(pos.x - width / 2, barY, width, 4);
  ctx.fillStyle = "#76e89b";
  ctx.fillRect(
    pos.x - width / 2,
    barY,
    width * Math.max(0, Math.min(1, player.health / player.max_health)),
    4,
  );
  const controls = [
    player.effects.block_move ? "禁移" : "",
    player.effects.block_cast ? "禁施" : "",
    player.effects.block_attack ? "禁攻" : "",
    player.effects.control_immune ? "免控" : "",
  ]
    .filter(Boolean)
    .join(" ");
  ctx.fillStyle = "#fff";
  ctx.font = "12px sans-serif";
  ctx.fillText(
    `${own ? "我" : `玩家 ${player.id}`} ${Math.max(0, player.health).toFixed(0)} ${controls}`,
    pos.x + 8,
    pos.y - 7,
  );
}
export function drawProjectile(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  shot: Snapshot["projectiles"][number],
  cfg?: LayoutConfig,
) {
  if (shot.visual === "storm_cloud") return;
  const pos = toScreen(shot.position, p);
  if (shot.visual === "broom_shadow") {
    ctx.save();
    ctx.globalAlpha = 0.7;
    ctx.strokeStyle = "#e8d9ff";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(pos.x - 7, pos.y + 3);
    ctx.lineTo(pos.x + 7, pos.y - 3);
    ctx.moveTo(pos.x - 7, pos.y + 3);
    ctx.lineTo(pos.x - 9, pos.y);
    ctx.moveTo(pos.x - 7, pos.y + 3);
    ctx.lineTo(pos.x - 8, pos.y + 6);
    ctx.stroke();
    ctx.restore();
    return;
  }
  if (shot.visual === "card_order_strengthener_note") {
    ctx.save();
    ctx.fillStyle = "#f7d978";
    ctx.beginPath();
    ctx.arc(pos.x, pos.y, 4, 0, 2 * Math.PI);
    ctx.fill();
    ctx.strokeStyle = "#fff3b8";
    ctx.beginPath();
    ctx.moveTo(pos.x + 3, pos.y);
    ctx.lineTo(pos.x + 3, pos.y - 7);
    ctx.lineTo(pos.x + 6, pos.y - 6);
    ctx.stroke();
    ctx.restore();
    return;
  }
  if (shot.visual === "water_shot") {
    ctx.save();
    ctx.fillStyle = "#91dcff";
    ctx.beginPath();
    ctx.arc(pos.x, pos.y, 4, 0, 2 * Math.PI);
    ctx.fill();
    ctx.restore();
    return;
  }
  if (shot.visual === "snail_shot") {
    ctx.save();
    ctx.fillStyle = "#ffd090";
    ctx.beginPath();
    ctx.arc(pos.x, pos.y, 4, 0, 2 * Math.PI);
    ctx.fill();
    ctx.restore();
    return;
  }
  if (shot.visual === "gobstone" || shot.visual === "gobstone_unstable") {
    ctx.save();
    ctx.fillStyle = shot.visual === "gobstone_unstable" ? "#ff8d51" : "#d2bb85";
    ctx.strokeStyle = "#fff3bd";
    ctx.lineWidth = shot.visual === "gobstone_unstable" ? 2 : 1;
    ctx.beginPath();
    ctx.arc(pos.x, pos.y, 4, 0, 2 * Math.PI);
    ctx.fill();
    ctx.stroke();
    ctx.restore();
    return;
  }
  if (shot.visual === "damage_increaser_bolt") {
    ctx.save();
    ctx.fillStyle = "#dfb4ff";
    ctx.beginPath();
    ctx.arc(pos.x, pos.y, 4, 0, 2 * Math.PI);
    ctx.fill();
    ctx.restore();
    return;
  }
  if (shot.visual === "gift_box_throw") {
    ctx.save();
    ctx.fillStyle = "#c35ca5";
    ctx.fillRect(pos.x - 5, pos.y - 5, 10, 10);
    ctx.strokeStyle = "#ffe4a3";
    ctx.strokeRect(pos.x - 5, pos.y - 5, 10, 10);
    ctx.restore();
    return;
  }
  if (
    shot.visual === "multi_ice_snowman" ||
    shot.visual === "snowball_snowman"
  ) {
    ctx.save();
    ctx.fillStyle = "#e8faff";
    ctx.strokeStyle = "#8ebdd1";
    ctx.beginPath();
    ctx.arc(pos.x, pos.y + 2, 5, 0, 2 * Math.PI);
    ctx.arc(pos.x, pos.y - 4, 3, 0, 2 * Math.PI);
    ctx.fill();
    ctx.stroke();
    ctx.restore();
    return;
  }
  if (shot.visual === "multi_ice_marker") {
    ctx.save();
    ctx.strokeStyle = "#d2f6ff";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(pos.x - 5, pos.y);
    ctx.lineTo(pos.x + 5, pos.y);
    ctx.moveTo(pos.x, pos.y - 5);
    ctx.lineTo(pos.x, pos.y + 5);
    ctx.stroke();
    ctx.restore();
    return;
  }
  if (shot.visual === "charged_truck") {
    ctx.save();
    ctx.fillStyle = "#8ed4f5";
    ctx.fillRect(pos.x - 8, pos.y - 4, 16, 8);
    ctx.strokeStyle = "#e5f7ff";
    ctx.strokeRect(pos.x - 8, pos.y - 4, 16, 8);
    ctx.beginPath();
    ctx.moveTo(pos.x - 2, pos.y - 6);
    ctx.lineTo(pos.x + 1, pos.y - 1);
    ctx.lineTo(pos.x - 1, pos.y + 1);
    ctx.lineTo(pos.x + 3, pos.y + 6);
    ctx.stroke();
    ctx.restore();
    return;
  }
  if (shot.visual === "teleport_afterimage") {
    ctx.save();
    ctx.globalAlpha = 0.6;
    ctx.fillStyle = shot.team === "a" ? "#91dcff" : "#ffa59c";
    ctx.beginPath();
    ctx.arc(
      pos.x,
      pos.y,
      Math.max(4, cfg?.unitPointRadius ?? 3),
      0,
      2 * Math.PI,
    );
    ctx.fill();
    ctx.strokeStyle = "#e4f5ff";
    ctx.lineWidth = 1;
    ctx.stroke();
    ctx.restore();
    return;
  }
  if (shot.visual === "bird") {
    ctx.fillStyle = "#ffe781";
    ctx.beginPath();
    ctx.moveTo(pos.x, pos.y - 5);
    ctx.lineTo(pos.x - 4, pos.y + 3);
    ctx.lineTo(pos.x + 4, pos.y + 3);
    ctx.closePath();
    ctx.fill();
    return;
  }
  if (shot.visual === "hiding_fog") {
    ctx.save();
    ctx.fillStyle = "rgba(203,225,228,0.9)";
    for (const [dx, dy, r] of [
      [-4, 1, 4],
      [0, -2, 5],
      [5, 1, 3],
    ]) {
      ctx.beginPath();
      ctx.arc(pos.x + dx, pos.y + dy, r, 0, 2 * Math.PI);
      ctx.fill();
    }
    ctx.restore();
    return;
  }
  if (
    shot.visual === "bouncing_dart" ||
    shot.visual === "bouncing_aoe" ||
    shot.visual === "explosive_firework"
  ) {
    ctx.save();
    ctx.strokeStyle =
      shot.visual === "bouncing_dart"
        ? "#dae9ff"
        : shot.visual === "bouncing_aoe"
          ? "#ffcf67"
          : "#ff9866";
    ctx.lineWidth = 2;
    ctx.beginPath();
    if (shot.visual === "bouncing_dart") {
      ctx.moveTo(pos.x - 6, pos.y + 4);
      ctx.lineTo(pos.x + 6, pos.y - 4);
    } else if (shot.visual === "bouncing_aoe") {
      ctx.moveTo(pos.x - 5, pos.y);
      ctx.lineTo(pos.x + 5, pos.y);
      ctx.moveTo(pos.x, pos.y - 5);
      ctx.lineTo(pos.x, pos.y + 5);
    } else {
      ctx.moveTo(pos.x - 4, pos.y + 5);
      ctx.lineTo(pos.x, pos.y - 5);
      ctx.lineTo(pos.x + 4, pos.y + 5);
      ctx.closePath();
    }
    ctx.stroke();
    ctx.restore();
    return;
  }
  // Special projectile shapes above already return; only point visuals remain.
  ctx.fillStyle =
    shot.visual === "healer_heal" || shot.visual === "area_heal"
      ? "#8fe4ae"
      : shot.visual === "normal_attack_striker_attack"
        ? "#6fcaff"
        : shot.visual === "weather_cloud"
          ? "#aabed1"
          : shot.visual === "mana_orb"
            ? "#8dbdff"
            : shot.visual === "normal_blue"
              ? (cfg?.colors.projectileBlue ?? "#61beff")
              : shot.visual === "normal_orange"
                ? (cfg?.colors.projectileOrange ?? "#ffa04d")
                : (cfg?.colors.point ?? "#fff");
  ctx.beginPath();
  ctx.arc(pos.x, pos.y, cfg?.unitPointRadius ?? 3, 0, 2 * Math.PI);
  ctx.fill();
}
export function drawMove(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  start: Point,
  target: Point,
) {
  const a = toScreen(start, p),
    b = toScreen(target, p);
  ctx.strokeStyle = "#d4e9a9";
  ctx.lineWidth = 1;
  ctx.setLineDash([5, 4]);
  ctx.beginPath();
  ctx.moveTo(a.x, a.y);
  ctx.lineTo(b.x, b.y);
  ctx.stroke();
  ctx.setLineDash([]);
}
// Placeholder geometry for virtual test cards only; these are not card mechanics.
export const VIRTUAL_PREVIEW = { radius: 8, pathWidth: 4 } as const;
export function drawPreview(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  start: Point,
  target: Point,
) {
  ctx.strokeStyle = "#f3dc88";
  ctx.lineWidth = 1;
  drawCircle(ctx, p, target, VIRTUAL_PREVIEW.radius);
  const a = toScreen(start, p),
    b = toScreen(target, p);
  ctx.beginPath();
  ctx.moveTo(a.x, a.y);
  ctx.lineTo(b.x, b.y);
  ctx.stroke();
  polygon(ctx, p, pathCorners(start, target, VIRTUAL_PREVIEW.pathWidth));
}

const liftPixels = (progress: number | null | undefined) =>
  progress == null ? 0 : Math.max(0, 4 * progress * (1 - progress)) * 15;
function drawControlImmuneCarrotMarkers(
  ctx: CanvasRenderingContext2D,
  pos: Point,
  raw: number | undefined,
) {
  const count = Math.max(0, Math.floor(raw ?? 0)),
    shown = Math.min(6, count);
  if (!shown) return;
  ctx.save();
  ctx.fillStyle = "#80b96d";
  ctx.strokeStyle = "#355d36";
  for (let i = 0; i < shown; i++) {
    ctx.beginPath();
    ctx.arc(
      pos.x + (i - (shown <= 3 ? 1 : (shown - 1) / 2)) * 7,
      pos.y + 8,
      3,
      0,
      2 * Math.PI,
    );
    ctx.fill();
    ctx.stroke();
  }
  if (count > shown) {
    ctx.font = "10px sans-serif";
    ctx.textAlign = "left";
    ctx.fillText(`+${count - shown}`, pos.x + shown * 4, pos.y + 12);
  }
  ctx.restore();
}
function drawCrystalMarkers(
  ctx: CanvasRenderingContext2D,
  pos: Point,
  raw: number | undefined,
) {
  const count = Math.min(96, raw ?? 0);
  if (count <= 0) return;
  ctx.save();
  ctx.fillStyle = "#c6e8ff";
  ctx.strokeStyle = "#6aaad9";
  for (let i = 0; i < count; i++) {
    const ring = Math.floor(i / 6),
      n = Math.min(6, count - ring * 6),
      angle = ((i % 6) * 2 * Math.PI) / n - Math.PI / 2,
      r = 10 + ring * 5;
    ctx.beginPath();
    ctx.arc(
      pos.x + Math.cos(angle) * r,
      pos.y - 10 + Math.sin(angle) * r,
      2.5,
      0,
      2 * Math.PI,
    );
    ctx.fill();
    ctx.stroke();
  }
  ctx.restore();
}
export function drawUnitBody(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  player: Player,
  own: boolean,
  cfg: LayoutConfig,
) {
  const pos = toScreen(player.position, p);
  ctx.fillStyle = own ? cfg.colors.friendly : cfg.colors.enemy;
  ctx.beginPath();
  ctx.arc(
    pos.x,
    pos.y - liftPixels(player.lift_progress),
    cfg.unitPointRadius,
    0,
    2 * Math.PI,
  );
  ctx.fill();
  if (player.height === "air") {
    ctx.strokeStyle = ctx.fillStyle;
    ctx.beginPath();
    ctx.arc(pos.x, pos.y, cfg.unitPointRadius + 4, 0, 2 * Math.PI);
    ctx.stroke();
    ctx.fillStyle = cfg.colors.text;
    ctx.fillText("空", pos.x + 8, pos.y + 12);
  }
  drawCrystalMarkers(ctx, pos, player.crystal_count);
  drawControlImmuneCarrotMarkers(ctx, pos, player.control_immune_carrot_count);
}
export function drawCompanionVisual(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  unit: NonNullable<Snapshot["units"]>[number],
  ownTeam: boolean,
  cfg: LayoutConfig,
) {
  let screen = toScreen(unit.position, p);
  ctx.save();
  if (unit.name === "big_shield") {
    const e = toScreenEllipse(
      projectCircle(
        unit.position.x,
        unit.position.y,
        unit.hit_radius,
        p.calibration,
      ),
      p,
    );
    screen = { x: e.x, y: e.y - Math.max(e.a, e.b) + cfg.healthOffset - 4 };
    drawHealthBar(
      ctx,
      screen,
      unit.health,
      unit.max_health,
      ownTeam ? "ally" : "enemy",
      "",
      cfg,
      unit.shield,
      unit.level,
    );
    ctx.restore();
    return;
  }
  ctx.strokeStyle = ownTeam ? cfg.colors.healthAlly : cfg.colors.healthEnemy;
  ctx.lineWidth = 2;
  drawCircle(ctx, p, unit.position, unit.hit_radius);
  ctx.fillStyle = ctx.strokeStyle;
  ctx.beginPath();
  ctx.arc(
    screen.x,
    screen.y - liftPixels(unit.lift_progress) - (unit.height === "air" ? 8 : 0),
    5,
    0,
    2 * Math.PI,
  );
  ctx.fill();
  drawCrystalMarkers(ctx, screen, unit.crystal_count);
  drawControlImmuneCarrotMarkers(ctx, screen, unit.control_immune_carrot_count);
  if (unit.height === "air") {
    ctx.strokeStyle = ctx.fillStyle;
    ctx.beginPath();
    ctx.arc(screen.x, screen.y, 8, 0, 2 * Math.PI);
    ctx.stroke();
  }
  const name =
    unit.name === "teleporting_companion"
      ? "传送伙伴"
      : unit.name === "resource_painter"
        ? "画家"
        : unit.name === "spell_copier"
          ? "大敏"
          : unit.name;
  drawHealthBar(
    ctx,
    screen,
    unit.health,
    unit.max_health,
    ownTeam ? "ally" : "enemy",
    name,
    cfg,
    unit.shield,
    unit.level,
  );
  if (unit.name === "spell_copier" && unit.copy_cooldown != null) {
    ctx.fillStyle = cfg.colors.text;
    ctx.font = `${cfg.hudFont}px sans-serif`;
    ctx.textAlign = "center";
    ctx.fillText(
      unit.copying ? "复制前摇" : `复制 ${unit.copy_cooldown.toFixed(1)}s`,
      screen.x,
      screen.y - cfg.healthOffset - 18,
    );
  }
  ctx.restore();
}

export function drawHitCircle(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  player: Player,
  own: boolean,
  cfg: LayoutConfig,
) {
  ctx.strokeStyle = own ? cfg.colors.friendly : cfg.colors.enemy;
  ctx.lineWidth = cfg.lineWidth;
  drawCircle(ctx, p, player.position, player.hit_radius);
}
export function drawFacing(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  player: Player,
  own: boolean,
  cfg: LayoutConfig,
) {
  const a = toScreen(player.position, p),
    b = toScreen(
      {
        x: player.position.x + Math.cos(player.facing) * player.hit_radius,
        y: player.position.y + Math.sin(player.facing) * player.hit_radius,
      },
      p,
    );
  ctx.strokeStyle = own ? cfg.colors.friendly : cfg.colors.enemy;
  ctx.beginPath();
  ctx.moveTo(a.x, a.y);
  ctx.lineTo(b.x, b.y);
  ctx.stroke();
}
export type RelativeRelation = "self" | "ally" | "enemy";
export function healthColor(
  relation: RelativeRelation,
  cfg: LayoutConfig,
): string {
  return relation === "self"
    ? cfg.colors.healthSelf
    : relation === "ally"
      ? cfg.colors.healthAlly
      : cfg.colors.healthEnemy;
}
export function drawHealthBar(
  ctx: CanvasRenderingContext2D,
  pos: Point,
  health: number,
  maxHealth: number,
  relation: RelativeRelation,
  name: string,
  cfg: LayoutConfig,
  shield?: number,
  level?: number,
) {
  const w = cfg.healthWidth,
    h = cfg.healthHeight,
    x = pos.x - w / 2,
    y = pos.y - cfg.healthOffset;
  ctx.save();
  ctx.fillStyle = cfg.colors.healthBackground;
  ctx.fillRect(x, y, w, h);
  ctx.fillStyle = healthColor(relation, cfg);
  ctx.fillRect(x, y, w * Math.max(0, Math.min(1, health / maxHealth)), h);
  ctx.strokeStyle = "#131c1c";
  ctx.lineWidth = 1;
  ctx.strokeRect(x - 0.5, y - 0.5, w + 1, h + 1);
  ctx.fillStyle = healthColor(relation, cfg);
  ctx.font = `${cfg.hudFont}px sans-serif`;
  ctx.textAlign = "left";
  ctx.fillText(String(Math.max(0, Math.round(health))), x + w + 4, y + h);
  ctx.fillStyle = cfg.colors.text;
  if (level !== undefined) {
    ctx.textAlign = "right";
    ctx.fillText(String(level), x - 4, y + h);
  }
  ctx.textAlign = "center";
  ctx.fillText(name, pos.x, y - 4);
  if (shield && shield > 0) {
    ctx.fillStyle = "#9cd7ff";
    ctx.fillText(`+${Math.round(shield)}`, pos.x, y - 16);
  }
  ctx.restore();
}
export function drawHealth(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  player: Player,
  relation: RelativeRelation | boolean,
  cfg: LayoutConfig,
) {
  const r =
    typeof relation === "boolean" ? (relation ? "self" : "enemy") : relation;
  drawHealthBar(
    ctx,
    toScreen(player.position, p),
    player.health,
    player.max_health,
    r,
    r === "self" ? "我" : `玩家 ${player.id}`,
    cfg,
    player.shield,
  );
}
export function drawDownedStatus(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  player: Player,
  cfg: LayoutConfig,
) {
  if (!player.downed) return;
  const pos = toScreen(player.position, p);
  ctx.save();
  ctx.fillStyle = cfg.colors.text;
  ctx.font = `${cfg.hudFont}px sans-serif`;
  ctx.textAlign = "center";
  ctx.fillText(
    (player.knockdowns ?? 0) >= 3 ? "观战" : "倒地",
    pos.x,
    pos.y + 25,
  );
  ctx.restore();
}
export function drawRescueBeam(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  from: Point,
  to: Point,
) {
  const a = toScreen(from, p),
    b = toScreen(to, p);
  ctx.save();
  ctx.strokeStyle = "#ffe78b";
  ctx.lineWidth = 3;
  ctx.beginPath();
  ctx.moveTo(a.x, a.y);
  ctx.lineTo(b.x, b.y);
  ctx.stroke();
  ctx.restore();
}

export function drawMovePath(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  start: Point,
  target: Point,
  cfg: LayoutConfig,
) {
  const a = toScreen(start, p),
    b = toScreen(target, p);
  ctx.strokeStyle = cfg.colors.path;
  ctx.lineWidth = cfg.lineWidth / 2;
  ctx.setLineDash([5, 4]);
  ctx.beginPath();
  ctx.moveTo(a.x, a.y);
  ctx.lineTo(b.x, b.y);
  ctx.stroke();
  ctx.setLineDash([]);
}
export function drawMoveTarget(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  target: Point,
  radius: number,
  remaining: number | null,
  cfg: LayoutConfig,
) {
  const e = toScreenEllipse(
    projectCircle(target.x, target.y, radius, p.calibration),
    p,
  );
  ctx.strokeStyle = cfg.colors.target;
  ctx.lineWidth = cfg.lineWidth;
  ctx.beginPath();
  ctx.ellipse(e.x, e.y, e.a, e.b, e.rotation, 0, 2 * Math.PI);
  ctx.stroke();
  const c = toScreen(target, p);
  ctx.fillStyle = cfg.colors.point;
  ctx.beginPath();
  ctx.arc(c.x, c.y, 2, 0, 2 * Math.PI);
  ctx.fill();
  if (remaining !== null && remaining > 0) {
    const fraction = Math.max(0, Math.min(1, remaining));
    const angle = (logical: number) => {
      const v = toScreen(
        {
          x: target.x + radius * Math.cos(logical),
          y: target.y + radius * Math.sin(logical),
        },
        p,
      );
      const dx = v.x - e.x,
        dy = v.y - e.y,
        co = Math.cos(e.rotation),
        si = Math.sin(e.rotation);
      return Math.atan2((-dx * si + dy * co) / e.b, (dx * co + dy * si) / e.a);
    };
    const start = angle(-Math.PI / 2 + (1 - fraction) * 2 * Math.PI);
    let end = angle(-Math.PI / 2);
    while (end <= start) end += 2 * Math.PI;
    ctx.strokeStyle = cfg.colors.accent;
    ctx.beginPath();
    ctx.ellipse(e.x, e.y, e.a, e.b, e.rotation, start, end);
    ctx.stroke();
  }
}
// Each ordinary area declares its colour and eligibility together. Special
// paths/links retain their own drawing functions below.
const areaFillColors: Readonly<Record<string, string>> = {
  biting_cat: "rgba(255, 214, 107, 0.10)", mist_area: "rgba(190,210,215,0.24)",
  big_shield: "rgba(105,180,250,0.16)", swell_area: "rgba(180,120,230,0.18)",
  weather_area: "rgba(130,150,170,0.16)", nest_poison: "rgba(111,190,105,0.22)",
  snow_area: "rgba(200,230,255,0.22)", freeze_area: "rgba(200,230,255,0.22)",
};
const areaStrokeColors: Readonly<Record<string, string>> = {
  heat_buff: "#ffbe65",
  essence_area: "#77d9a0", healing_drip: "#77d9a0", mist_area: "#b5c8ce",
  linked_damage_channel: "#ef606b", chain_lock: "#ffd65b", big_shield: "#8dc9ff",
  inflate_control: "#efa8f3", swell_area: "#c08be9", weather_area: "#aabed1",
  nest_poison: "#82d683", storm_dot: "#8ed4f5", card_order_strengthener_mana: "#f7d978",
  snow_area: "#cdeeff", freeze_area: "#cdeeff", firework_area: "#ffae61",
  ancient_fire_1: "#ff9f65", ancient_fire_2: "#ff9f65", ancient_fire_3: "#ff9f65", ancient_fire_4: "#ff9f65",
  invincible_mover: "#bf9be5",
  invincible_mover_weak: "#bf9be5",
};

/** Faint ground-only fill, clipped to the projected battlefield. */
export function drawAreaFills(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  player: number | null,
  areas: NonNullable<Snapshot["area_visuals"]>,
) {
  const cats = areas.filter((area) => Object.hasOwn(areaFillColors, area.visual));
  if (!cats.length) return;
  ctx.save();
  ctx.beginPath();
  [
    { x: 0, y: 0 },
    { x: p.worldWidth, y: 0 },
    { x: p.worldWidth, y: p.worldHeight },
    { x: 0, y: p.worldHeight },
  ].forEach((point, i) => {
    const q = toScreen(point, p);
    if (i === 0) ctx.moveTo(q.x, q.y);
    else ctx.lineTo(q.x, q.y);
  });
  ctx.closePath();
  ctx.clip();
  ctx.fillStyle = "rgba(255, 214, 107, 0.10)";
  for (const area of cats) {
    ctx.fillStyle = areaFillColors[area.visual];
    const x = player === 2 ? p.worldWidth - area.center.x : area.center.x;
    const e = toScreenEllipse(
      projectCircle(x, area.center.y, area.radius, p.calibration),
      p,
    );
    ctx.beginPath();
    ctx.ellipse(e.x, e.y, e.a, e.b, e.rotation, 0, 2 * Math.PI);
    ctx.fill();
  }
  ctx.restore();
}
/** A projected logical ring segment; its direction is determined by viewer reflection. */
export function drawAreaVisuals(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  player: number | null,
  areas: NonNullable<Snapshot["area_visuals"]>,
) {
  for (const area of areas) {
    if (area.visual === "heat_channel" && area.source) {
      const mirror = (v: Point) => ({ x: player === 2 ? p.worldWidth - v.x : v.x, y: v.y });
      ctx.save();
      ctx.strokeStyle = "#ff9c54";
      ctx.lineWidth = 2;
      drawSector(ctx, p, mirror(area.center), mirror(area.source), area.radius, area.half_angle ?? Math.PI / 3);
      ctx.restore();
      continue;
    }
    if (area.visual === "bond_strengthener_link" && area.source) {
      const origin = area.center,
        target = area.source,
        angle = Math.atan2(target.y - origin.y, target.x - origin.x),
        mirror = (v: Point) => ({
          x: player === 2 ? p.worldWidth - v.x : v.x,
          y: v.y,
        }),
        a = toScreen(mirror(origin), p),
        b = toScreen(mirror(target), p);
      ctx.save();
      ctx.strokeStyle = "#b9a6ff";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.stroke();
      ctx.beginPath();
      for (let i = 0; i <= 12; i++) {
        const t = angle - 0.35 + (0.7 * i) / 12,
          q = toScreen(
            mirror({
              x: origin.x + area.radius * Math.cos(t),
              y: origin.y + area.radius * Math.sin(t),
            }),
            p,
          );
        if (i === 0) ctx.moveTo(q.x, q.y);
        else ctx.lineTo(q.x, q.y);
      }
      ctx.stroke();
      ctx.restore();
      continue;
    }
    if (
      (area.visual === "blowing_wind" || area.visual === "multi_ice" || area.visual === "water_channel" || area.visual === "boar_charge") &&
      area.source
    ) {
      const start =
          player === 2
            ? { x: p.worldWidth - area.center.x, y: area.center.y }
            : area.center,
        end =
          player === 2
            ? { x: p.worldWidth - area.source.x, y: area.source.y }
            : area.source;
      ctx.save();
      const boundary = [
        { x: 0, y: 0 },
        { x: p.worldWidth, y: 0 },
        { x: p.worldWidth, y: p.worldHeight },
        { x: 0, y: p.worldHeight },
      ].map((q) => toScreen(q, p));
      ctx.beginPath();
      ctx.moveTo(boundary[0].x, boundary[0].y);
      for (const q of boundary.slice(1)) ctx.lineTo(q.x, q.y);
      ctx.closePath();
      ctx.clip();
      ctx.strokeStyle = area.visual === "multi_ice" ? "#d2f6ff" : "#a8e4ef";
      ctx.lineWidth = 2;
      ctx.setLineDash([8, 5]);
      polygon(ctx, p, pathCorners(start, end, area.radius * 2));
      ctx.setLineDash([]);
      ctx.restore();
      continue;
    }
    if (area.visual === "flock_orbit") {
      const n = Math.max(0, Math.min(6, Math.floor(area.health ?? 0)));
      ctx.save();
      ctx.fillStyle = "#e4d7ff";
      ctx.strokeStyle = "#8876b0";
      for (let i = 0; i < n; i++) {
        const angle = area.progress * 6 * Math.PI + (i * 2 * Math.PI) / 6,
          world = {
            x: area.center.x + area.radius * Math.cos(angle),
            y: area.center.y + area.radius * Math.sin(angle),
          },
          q = toScreen(
            { x: player === 2 ? p.worldWidth - world.x : world.x, y: world.y },
            p,
          );
        ctx.beginPath();
        ctx.arc(q.x, q.y, 3, 0, 2 * Math.PI);
        ctx.fill();
        ctx.stroke();
      }
      ctx.restore();
      continue;
    }
    if (Object.hasOwn(areaStrokeColors, area.visual)) {
      ctx.save();
      ctx.strokeStyle = areaStrokeColors[area.visual];
      ctx.lineWidth = 2;
      const center =
        player === 2
          ? { x: p.worldWidth - area.center.x, y: area.center.y }
          : area.center;
      drawCircle(ctx, p, center, area.radius);
      if (area.visual.startsWith("ancient_fire_")) {
        const q = toScreen(center, p);
        ctx.fillStyle = "#ffe2a7";
        ctx.textAlign = "center";
        ctx.font = "bold 14px sans-serif";
        ctx.fillText(area.visual.slice(-1), q.x, q.y);
      }
      if (area.visual === "invincible_mover_weak") {
        const q = toScreen(center, p);
        ctx.fillStyle = "#e6d4ff";
        ctx.textAlign = "center";
        ctx.font = "bold 12px sans-serif";
        ctx.fillText("虚弱", q.x, q.y - 12);
      }
      if (
        (area.visual === "healing_drip" || area.visual === "linked_damage_channel") &&
        area.source
      ) {
        const source =
            player === 2
              ? { x: p.worldWidth - area.source.x, y: area.source.y }
              : area.source,
          a = toScreen(source, p),
          b = toScreen(center, p);
        ctx.beginPath();
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.stroke();
      }
      ctx.restore();
      continue;
    }
    if (area.visual === "exploding_sand") {
      ctx.save();
      ctx.strokeStyle = "#ed9355";
      ctx.lineWidth = 2;
      ctx.setLineDash([6, 4]);
      const center =
        player === 2
          ? { x: p.worldWidth - area.center.x, y: area.center.y }
          : area.center;
      drawCircle(ctx, p, center, area.radius);
      ctx.restore();
      continue;
    }
    if (area.visual !== "biting_cat") continue;
    ctx.save();
    ctx.lineWidth = 3;
    ctx.strokeStyle = "#887a64";
    const center =
      player === 2
        ? { x: p.worldWidth - area.center.x, y: area.center.y }
        : area.center;
    drawCircle(ctx, p, center, area.radius);
    if (area.progress <= 0) {
      ctx.restore();
      continue;
    }
    ctx.strokeStyle = "#ffd66b";
    ctx.beginPath();
    const count = Math.max(1, Math.ceil(64 * area.progress));
    for (let i = 0; i <= count; i++) {
      const angle = (-2 * Math.PI * area.progress * i) / count;
      const logical = {
        x: area.center.x + area.radius * Math.cos(angle),
        y: area.center.y + area.radius * Math.sin(angle),
      };
      const view =
        player === 2 ? { x: p.worldWidth - logical.x, y: logical.y } : logical;
      const q = toScreen(view, p);
      if (i === 0) ctx.moveTo(q.x, q.y);
      else ctx.lineTo(q.x, q.y);
    }
    ctx.stroke();
    ctx.restore();
  }
}
