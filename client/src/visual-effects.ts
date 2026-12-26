import type { Snapshot } from "./model";
import type { Projection } from "./projection.ts";
import { clippedForwardStrip, toScreen } from "./projection.ts";
import { worldToView } from "./viewpoint.ts";
import { drawCircle } from "./render.ts";

type Effect = Snapshot["visual_effects"][number];
export type EffectTiming = { fillAlpha: number; edgeAlpha: number };
const defaults: EffectTiming = { fillAlpha: 0.34, edgeAlpha: 0.9 };
type Active = {
  effect: Effect;
  received: number;
  start: number;
  rendered: boolean;
};
// Keep event recognition and the first-draw retention policy in one place.
// Unknown protocol kinds remain safely ignored for forward compatibility.
const supportedEffects = new Set([
  "damage", "heal", "mana", "cat_impact", "random_lightning", "storm_start",
  "lightning_miss", "sand_impact", "fire_crab_flame", "sling_shot",
  "killing_melon_impact", "control_immune_carrot_attack", "gift_box_impact", "animal_eater_vanish", "water_impact", "dragon_fire_impact", "ancient_fire_impact", "invincible_mover_impact",
]);
const retainUntilFirstDraw = new Set([
  "sling_shot", "killing_melon_impact", "control_immune_carrot_attack", "gift_box_impact", "water_impact", "dragon_fire_impact", "ancient_fire_impact", "invincible_mover_impact",
]);
const lifetime = (kind: string) =>
  kind === "animal_eater_vanish"
    ? 2000
    : kind === "storm_start"
      ? 400
      : kind === "sling_shot" ||
          kind === "killing_melon_impact" ||
          kind === "control_immune_carrot_attack" ||
          kind === "gift_box_impact"
          || kind === "water_impact" || kind === "dragon_fire_impact" || kind === "ancient_fire_impact" || kind === "invincible_mover_impact"
        ? 200
        : kind === "fire_crab_flame"
          ? 350
          : kind === "sand_impact" ||
              kind === "cat_impact" ||
              kind === "random_lightning" ||
              kind === "lightning_miss"
            ? 200
            : 1000;
/** Draw the authoritative set of currently active cast indicators. */
export function drawCastVisuals(
  ctx: CanvasRenderingContext2D,
  p: Projection,
  player: number | null,
  casts: Snapshot["cast_visuals"],
  style: EffectTiming = defaults,
) {
  for (const cast of casts) {
    const origin = worldToView(cast.origin, p.worldWidth, player),
      end = worldToView(
        {
          x: cast.origin.x + cast.direction.x,
          y: cast.origin.y + cast.direction.y,
        },
        p.worldWidth,
        player,
      );
    const vertices = clippedForwardStrip(
      origin,
      end,
      cast.width,
      p.worldWidth,
      p.worldHeight,
    );
    if (vertices.length < 3) continue;
    ctx.save();
    ctx.beginPath();
    vertices.forEach((v, i) => {
      const q = toScreen(v, p);
      if (i === 0) ctx.moveTo(q.x, q.y);
      else ctx.lineTo(q.x, q.y);
    });
    ctx.closePath();
    ctx.fillStyle = "#ff3030";
    ctx.globalAlpha = Math.max(0, Math.min(1, style.fillAlpha));
    ctx.fill();
    ctx.strokeStyle = "#ff3030";
    ctx.globalAlpha = Math.max(0, Math.min(1, style.edgeAlpha));
    ctx.lineWidth = 2;
    ctx.stroke();
    ctx.restore();
  }
}
/** Public, per-operation number events are retained until the first drawable frame. */
export class VisualEffects {
  private seen = new Set<number>();
  private active: Active[] = [];
  private clockTick: number | null = null;
  private clockAt = 0;
  private clockWall = 0;
  private received = 0;
  private rendered = 0;
  private latestId: number | null = null;
  private delayMs: number | null = null;
  private renderedId: number | null = null;
  constructor(_timing: EffectTiming = defaults) {}
  clearActive() {
    this.active = [];
  }
  diagnostics() {
    return {
      received: this.received,
      rendered: this.rendered,
      latestId: this.latestId,
      renderedId: this.renderedId,
      pending: this.active.filter((e) => !e.rendered).length,
      delayMs: this.delayMs,
    };
  }
  accept(
    effects: Effect[],
    now: number,
    snapshotTick?: number,
    wallNow = Date.now(),
  ) {
    const current = snapshotTick ?? Math.max(0, ...effects.map((e) => e.tick));
    const estimate =
      this.clockTick === null
        ? current
        : Math.max(
            current,
            this.clockTick +
              (Math.max(0, now - this.clockAt, wallNow - this.clockWall) * 60) /
                1000,
          );
    this.clockTick = estimate;
    this.clockAt = now;
    this.clockWall = wallNow;
    for (const item of this.active)
      item.start = Math.min(
        item.start,
        now - Math.max(0, ((estimate - item.effect.tick) * 1000) / 60),
      );
    for (const effect of effects) {
      if (this.seen.has(effect.id)) continue;
      this.seen.add(effect.id);
      if (!supportedEffects.has(effect.kind)) continue;
      const age = Math.max(0, ((estimate - effect.tick) * 1000) / 60);
      if (
        age >= lifetime(effect.kind) &&
        (!retainUntilFirstDraw.has(effect.kind) ||
          age > 1500)
      )
        continue;
      this.received++;
      this.latestId = effect.id;
      this.active.push({
        effect,
        received: now,
        start:
          retainUntilFirstDraw.has(effect.kind) && age >= lifetime(effect.kind)
            ? now
            : now - age,
        rendered: false,
      });
    }
    if (this.seen.size > 8192) {
      const keep = new Set(effects.map((e) => e.id));
      this.seen = keep;
    }
  }

  draw(
    ctx: CanvasRenderingContext2D,
    p: Projection,
    player: number | null,
    now: number,
    scale = 1,
  ) {
    for (const [index, active] of this.active.entries()) {
      if (now < active.received) continue;
      const { effect } = active;
      const firstFrame = !active.rendered,
        duration = lifetime(effect.kind);
      if (
        firstFrame &&
        retainUntilFirstDraw.has(effect.kind) &&
        now - active.start >= duration &&
        now - active.received <= 1500
      )
        active.start = now;
      const start = active.start;
      active.rendered = true;
      if (now < start || now - start >= duration) continue;
      if (effect.kind === "storm_start") {
        const q = toScreen(worldToView(effect.origin, p.worldWidth, player), p);
        ctx.save();
        ctx.strokeStyle = "#c7baff";
        ctx.globalAlpha = 0.65;
        ctx.beginPath();
        ctx.arc(q.x, q.y, 8 + ((now - start) / 400) * 8, 0, 2 * Math.PI);
        ctx.stroke();
        ctx.restore();
        if (firstFrame) {
          this.rendered++;
          this.renderedId = effect.id;
          this.delayMs = Math.max(0, now - active.received);
        }
        continue;
      }
      if (effect.kind === "random_lightning" || effect.kind === "lightning_miss") {
        const q = toScreen(worldToView(effect.origin, p.worldWidth, player), p);
        ctx.save();
        ctx.strokeStyle = effect.amount >= 5 ? "#f4d679" : "#bfd9ff";
        ctx.lineWidth = effect.amount >= 5 ? 4 : 2;
        ctx.beginPath();
        ctx.moveTo(q.x - 8, q.y - 65);
        ctx.lineTo(q.x + 4, q.y - 42);
        ctx.lineTo(q.x - 5, q.y - 30);
        ctx.lineTo(q.x, effect.kind === "lightning_miss" ? q.y - 30 : q.y);
        ctx.stroke();
        ctx.restore();
        if (firstFrame) {
          this.rendered++;
          this.renderedId = effect.id;
          this.delayMs = Math.max(0, now - active.received);
        }
        continue;
      }
      if (effect.kind === "animal_eater_vanish") {
        const q = toScreen(worldToView(effect.origin, p.worldWidth, player), p),
          t = (now - start) / duration;
        ctx.save();
        ctx.globalAlpha = 1 - t;
        ctx.strokeStyle = "#d3b6ff";
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.arc(q.x, q.y, 4 + 12 * t, 0, 2 * Math.PI);
        ctx.stroke();
        ctx.restore();
        if (firstFrame) {
          this.rendered++;
          this.renderedId = effect.id;
          this.delayMs = Math.max(0, now - active.received);
        }
        continue;
      }
      if (effect.kind === "water_impact" || effect.kind === "dragon_fire_impact" || effect.kind === "ancient_fire_impact" || effect.kind === "invincible_mover_impact") {
        ctx.save();
        ctx.strokeStyle = effect.kind === "water_impact" ? "#91dcff" : effect.kind === "invincible_mover_impact" ? "#bf9be5" : "#ff9a50";
        ctx.lineWidth = 2;
        drawCircle(ctx, p, worldToView(effect.origin, p.worldWidth, player), effect.width);
        ctx.restore();
        if (firstFrame) {
          this.rendered++;
          this.renderedId = effect.id;
          this.delayMs = Math.max(0, now - active.received);
        }
        continue;
      }
      if (effect.kind === "sand_impact" || effect.kind === "gift_box_impact") {
        const center = worldToView(effect.origin, p.worldWidth, player);
        const q = toScreen(center, p);
        ctx.save();
        ctx.strokeStyle =
          effect.kind === "gift_box_impact" ? "#f5a8e6" : "#ffd37e";
        ctx.lineWidth = 4;
        ctx.beginPath();
        ctx.arc(q.x, q.y, 12 + (now - start) * 0.08, 0, 2 * Math.PI);
        ctx.stroke();
        ctx.restore();
        if (firstFrame) {
          this.rendered++;
          this.renderedId = effect.id;
          this.delayMs = Math.max(0, now - active.received);
        }
        continue;
      }
      if (
        effect.kind === "sling_shot" ||
        effect.kind === "killing_melon_impact" ||
        effect.kind === "control_immune_carrot_attack"
      ) {
        let distance = Math.max(0, effect.amount);
        for (const [pos, dir, max] of [
          [effect.origin.x, effect.direction.x, p.worldWidth],
          [effect.origin.y, effect.direction.y, p.worldHeight],
        ]) {
          if (dir > 0) distance = Math.min(distance, (max - pos) / dir);
          else if (dir < 0) distance = Math.min(distance, -pos / dir);
        }
        distance = Math.max(0, distance);
        const a = toScreen(worldToView(effect.origin, p.worldWidth, player), p),
          b = toScreen(
            worldToView(
              {
                x: effect.origin.x + effect.direction.x * distance,
                y: effect.origin.y + effect.direction.y * distance,
              },
              p.worldWidth,
              player,
            ),
            p,
          );
        ctx.save();
        ctx.strokeStyle =
          effect.kind === "killing_melon_impact"
            ? "#7cff83"
            : effect.kind === "control_immune_carrot_attack"
              ? "#8bc974"
              : "#ffd67a";
        ctx.globalAlpha = 0.8;
        ctx.lineWidth = 3;
        ctx.beginPath();
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.stroke();
        ctx.restore();
        if (firstFrame) {
          this.rendered++;
          this.renderedId = effect.id;
          this.delayMs = Math.max(0, now - active.received);
        }
        continue;
      }
      if (effect.kind === "fire_crab_flame") {
        const angle = Math.atan2(effect.direction.y, effect.direction.x),
          center = toScreen(
            worldToView(effect.origin, p.worldWidth, player),
            p,
          );
        ctx.save();
        ctx.fillStyle = "#ff923b";
        ctx.globalAlpha = 0.4;
        ctx.beginPath();
        ctx.moveTo(center.x, center.y);
        for (let i = 0; i <= 12; i++) {
          const a = angle - effect.amount + (2 * effect.amount * i) / 12,
            world = {
              x: Math.max(
                0,
                Math.min(
                  p.worldWidth,
                  effect.origin.x + Math.cos(a) * effect.width,
                ),
              ),
              y: Math.max(
                0,
                Math.min(
                  p.worldHeight,
                  effect.origin.y + Math.sin(a) * effect.width,
                ),
              ),
            },
            q = toScreen(worldToView(world, p.worldWidth, player), p);
          ctx.lineTo(q.x, q.y);
        }
        ctx.closePath();
        ctx.fill();
        ctx.restore();
        if (firstFrame) {
          this.rendered++;
          this.renderedId = effect.id;
          this.delayMs = Math.max(0, now - active.received);
        }
        continue;
      }
      if (effect.kind === "cat_impact") {
        const progress = (now - start) / duration,
          center = effect.origin,
          radius = effect.width,
          n = effect.amount === 3 ? 16 : 10;
        const outer = radius * (1 - progress),
          inner = outer * 0.48;
        ctx.save();
        ctx.strokeStyle = effect.amount === 3 ? "#fff2b0" : "#ffe67b";
        ctx.lineWidth = effect.amount === 3 ? 3 : 2;
        ctx.globalAlpha = 0.9;
        ctx.beginPath();
        for (let i = 0; i < n; i++) {
          const angle = (2 * Math.PI * i) / n,
            a = {
              x: center.x + Math.cos(angle) * outer,
              y: center.y + Math.sin(angle) * outer,
            },
            b = {
              x: center.x + Math.cos(angle) * inner,
              y: center.y + Math.sin(angle) * inner,
            },
            pa = toScreen(worldToView(a, p.worldWidth, player), p),
            pb = toScreen(worldToView(b, p.worldWidth, player), p);
          ctx.moveTo(pa.x, pa.y);
          ctx.lineTo(pb.x, pb.y);
        }
        ctx.stroke();
        ctx.restore();
        if (firstFrame) {
          this.rendered++;
          this.renderedId = effect.id;
          this.delayMs = Math.max(0, now - active.received);
        }
        continue;
      }
      const pos = toScreen(worldToView(effect.origin, p.worldWidth, player), p),
        amount = String(Number(effect.amount.toPrecision(10)));
      ctx.save();
      ctx.textAlign = "center";
      ctx.font = `bold ${Math.max(12, 20 * scale)}px sans-serif`;
      ctx.lineWidth = 3;
      ctx.strokeStyle = "#171717";
      ctx.fillStyle =
        effect.kind === "heal"
          ? "#6cf59a"
          : effect.kind === "mana"
            ? "#8dbdff"
            : "#ffdf75";
      const y =
        pos.y -
        22 * scale -
        ((now - start) / 1000) * 30 * scale -
        (index % 4) * 14 * scale;
      ctx.strokeText(
        `${effect.kind === "damage" ? "-" : "+"}${amount}`,
        pos.x,
        y,
      );
      ctx.fillText(
        `${effect.kind === "damage" ? "-" : "+"}${amount}`,
        pos.x,
        y,
      );
      ctx.restore();
      if (firstFrame) {
        this.rendered++;
        this.renderedId = effect.id;
        this.delayMs = Math.max(0, now - active.received);
      }
    }
    this.active = this.active.filter(
      (e) => now - e.start < lifetime(e.effect.kind),
    );
  }
}
