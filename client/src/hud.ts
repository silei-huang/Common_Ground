import type { Rect, LayoutData, LayoutConfig } from "./layout.ts";
import type { Private, Snapshot, Teammate } from "./model";
/** Readiness is scoped to the player who owns the companion. */
export function spell_copierReady(
  units: Snapshot["units"],
  owner: number,
): boolean {
  return (units ?? []).some(
    (u) =>
      u.name === "spell_copier" &&
      u.owner === owner &&
      u.health > 0 &&
      u.copy_cooldown === 0 &&
      !u.copying,
  );
}
export function cooldownProgress(remaining: number, full: number): number {
  return full > 0 ? Math.max(0, Math.min(1, 1 - remaining / full)) : 1;
}
export function shadeAngles(progress: number): [number, number] {
  const p = Math.max(0, Math.min(1, Number.isFinite(progress) ? progress : 0));
  return [-Math.PI / 2 + p * 2 * Math.PI, (3 * Math.PI) / 2];
}
export function drawProgressMask(
  ctx: CanvasRenderingContext2D,
  r: Rect,
  progress: number,
  color: string,
) {
  const p = Math.max(0, Math.min(1, progress));
  if (p >= 1) return;
  ctx.save();
  ctx.beginPath();
  ctx.rect(r.x, r.y, r.width, r.height);
  ctx.clip();
  ctx.fillStyle = color;
  if (p <= 0) ctx.fillRect(r.x, r.y, r.width, r.height);
  else {
    const [start, end] = shadeAngles(p),
      x = r.x + r.width / 2,
      y = r.y + r.height / 2;
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.arc(x, y, Math.hypot(r.width, r.height), start, end);
    ctx.closePath();
    ctx.fill();
  }
  ctx.restore();
}
function cardBase(ctx: CanvasRenderingContext2D, r: Rect, c: LayoutConfig) {
  ctx.fillStyle = c.colors.card;
  ctx.fillRect(r.x, r.y, r.width, r.height);
  ctx.strokeStyle = c.colors.cardBorder;
  ctx.lineWidth = c.lineWidth;
  ctx.strokeRect(r.x, r.y, r.width, r.height);
}
export function drawCardFace(
  ctx: CanvasRenderingContext2D,
  r: Rect,
  v: Private["hand"][number] | null,
  progress: number,
  c: LayoutConfig,
  next = false,
) {
  cardBase(ctx, r, c);
  if (v) {
    if (v.source_marker) {
      ctx.strokeStyle = v.source_marker === "randomized_book" ? "#f2c76d" : "#78bdf2";
      ctx.lineWidth = Math.max(2, c.lineWidth * 2);
      ctx.setLineDash([3, 2]);
      ctx.strokeRect(r.x + 2, r.y + 2, r.width - 4, r.height - 4);
      ctx.setLineDash([]);
    }
    const copied = v.kind === "spell_copy" && v.effect_kind != null;
    if (copied) {
      ctx.strokeStyle = "#dfb9ff";
      ctx.lineWidth = Math.max(2, c.lineWidth * 2);
      ctx.strokeRect(r.x + 3, r.y + 3, r.width - 6, r.height - 6);
    }
    const name = copied
      ? v.display_name.replace(/^复制·/, "")
      : v.display_name;
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "center";
    ctx.font = `${Math.max(9, (c.hudFont * r.width) / 100)}px sans-serif`;
    ctx.fillText(name, r.x + r.width / 2, r.y + r.height * 0.58, r.width - 8);
    if (v.category !== "companion") {
      ctx.textAlign = "left";
      ctx.fillText(
        String(v.cost),
        r.x + 4,
        r.y + Math.max(12, r.height * 0.2),
        r.width * 0.35,
      );
    }
  }
  drawProgressMask(ctx, r, progress, c.colors.overlay);
  if (v?.red_upgraded) {
    ctx.strokeStyle = "#ed6d53";
    ctx.lineWidth = Math.max(2, c.lineWidth * 2);
    ctx.strokeRect(r.x + 2, r.y + 2, r.width - 4, r.height - 4);
  }
  if (v?.expensive_spell_caster_bonus) {
    ctx.fillStyle = "#78dcff";
    ctx.beginPath();
    ctx.arc(r.x + r.width - 7, r.y + 7, 4, 0, 2 * Math.PI);
    ctx.fill();
  }
  if (next) {
    ctx.fillStyle = "#bd8245";
    ctx.beginPath();
    ctx.moveTo(r.x + r.width * 0.42, r.y);
    ctx.lineTo(r.x + r.width, r.y);
    ctx.lineTo(r.x + r.width, r.y + r.height * 0.24);
    ctx.closePath();
    ctx.fill();
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "right";
    ctx.font = `${Math.max(8, r.width * 0.16)}px sans-serif`;
    ctx.fillText(
      "下一张",
      r.x + r.width - 2,
      r.y + Math.max(9, r.height * 0.14),
      r.width * 0.55,
    );
  }
}
export function drawMoveCard(
  ctx: CanvasRenderingContext2D,
  r: Rect,
  p: Private,
  c: LayoutConfig,
) {
  for (let i = Math.min(2, Math.max(0, p.move_cards - 1)); i > 0; i--)
    cardBase(ctx, { ...r, x: r.x - i * 3, y: r.y - i * 3 }, c);
  cardBase(ctx, r, c);
  ctx.fillStyle = c.colors.text;
  if (p.temporary_apparition) {
    ctx.textAlign = "center";
    ctx.font = `${Math.max(9, (c.hudFont * r.width) / 100)}px sans-serif`;
    ctx.fillText("幻移", r.x + r.width / 2, r.y + r.height * 0.72, r.width - 4);
  }
  for (const [x, y] of [
    [0.38, 0.42],
    [0.63, 0.55],
  ]) {
    ctx.beginPath();
    ctx.ellipse(
      r.x + r.width * x,
      r.y + r.height * y,
      r.width * 0.09,
      r.height * 0.14,
      -0.4,
      0,
      Math.PI * 2,
    );
    ctx.fill();
  }
  ctx.textAlign = "right";
  ctx.font = `${Math.max(10, (c.hudFont * r.width) / 100)}px sans-serif`;
  ctx.fillText(
    `×${p.move_cards}`,
    r.x + r.width - 3,
    r.y + Math.max(12, r.height * 0.2),
  );
  drawProgressMask(
    ctx,
    r,
    p.move_cards > 0
      ? 1
      : p.move_regen_interval > 0
        ? p.move_regen_progress / p.move_regen_interval
        : 1,
    c.colors.overlay,
  );
}
export function drawCompanion(
  ctx: CanvasRenderingContext2D,
  r: Rect,
  p: Private,
  c: LayoutConfig,
  hidden = false,
) {
  if (!p.companion) return;
  for (
    let i = Math.min(2, Math.max(0, (p.companion_count ?? 1) - 1));
    i > 0;
    i--
  )
    cardBase(ctx, { ...r, x: r.x - i * 4, y: r.y - i * 4 }, c);
  if (!hidden)
    drawCardFace(
      ctx,
      r,
      p.companion,
      cooldownProgress(p.companion_remaining, p.companion_full),
      c,
    );
}
export function drawHand(
  ctx: CanvasRenderingContext2D,
  r: Rect,
  p: Private,
  index: number,
  c: LayoutConfig,
  blocked = false,
  hidden = false,
  copyReady = false,
) {
  const v = p.hand[index];
  if (hidden) return;
  drawCardFace(
    ctx,
    r,
    v ?? null,
    !v
      ? 1
      : !v.available && v.cost <= 0
        ? 0
        : v.cost <= 0
          ? 1
          : p.mana / v.cost,
    c,
  );
  if (v && blocked) drawProgressMask(ctx, r, 0, c.colors.overlay);
  if (
    v &&
    (v.kind === "killing_melon" || v.effect_kind === "killing_melon") &&
    p.killing_melon_layers !== undefined
  ) {
    ctx.save();
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "right";
    ctx.font = `${Math.max(9, r.width * 0.15)}px sans-serif`;
    ctx.fillText(`${p.killing_melon_layers}/4`, r.x + r.width - 3, r.y + r.height - 4);
    ctx.restore();
  }
  if (v && copyReady && v.spell_copier_copyable) {
    ctx.save();
    ctx.fillStyle = "#ffe65a";
    ctx.beginPath();
    ctx.arc(r.x + r.width / 2, r.y - 5, 3, 0, 2 * Math.PI);
    ctx.fill();
    ctx.restore();
  }
}
export function drawNext(
  ctx: CanvasRenderingContext2D,
  r: Rect,
  p: Private,
  c: LayoutConfig,
) {
  drawCardFace(ctx, r, p.preview, 1, c, true);
}
export function drawMana(
  ctx: CanvasRenderingContext2D,
  l: LayoutData,
  p: Private,
  cfg: LayoutConfig,
) {
  const r = l.mana;
  ctx.fillStyle = cfg.colors.manaBackground;
  ctx.fillRect(r.x, r.y, r.width, r.height);
  ctx.fillStyle = cfg.colors.manaFill;
  ctx.fillRect(
    r.x,
    r.y,
    r.width *
      Math.max(0, Math.min(1, p.mana_max > 0 ? p.mana / p.mana_max : 0)),
    r.height,
  );
  ctx.strokeStyle = cfg.colors.manaBackground;
  ctx.lineWidth = Math.max(1, l.scale);
  for (let i = 1; i < p.mana_max; i++) {
    const x = r.x + (r.width * i) / p.mana_max;
    ctx.beginPath();
    ctx.moveTo(x, r.y);
    ctx.lineTo(x, r.y + r.height);
    ctx.stroke();
  }
  ctx.fillStyle = cfg.colors.text;
  ctx.textAlign = "center";
  ctx.font = `${Math.max(10, 18 * l.scale)}px sans-serif`;
  ctx.fillText(String(Math.floor(p.mana)), r.x - 30 * l.scale, r.y + r.height);
}
export function drawHud(
  ctx: CanvasRenderingContext2D,
  l: LayoutData,
  p: Private,
  c: LayoutConfig,
  blocked = false,
  draggedId?: number,
  copyReady = false,
) {
  drawMoveCard(ctx, l.cards[0], p, c);
  drawCompanion(ctx, l.cards[1], p, c, p.companion?.id === draggedId);
  for (let i = 0; i < 4; i++)
    drawHand(
      ctx,
      l.cards[i + 2],
      p,
      i,
      c,
      blocked,
      p.hand[i]?.id === draggedId,
      copyReady,
    );
  drawNext(ctx, l.cards[6], p, c);
  drawMana(ctx, l, p, c);
  if (p.echo === "expensive_spell_caster") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText(
      `放大法术的 ${p.echo_cast_count ?? 0}/3`,
      l.echo.x,
      l.echo.y + l.echo.height / 2,
    );
  } else if (p.echo === "cheap_spell_caster") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText("放小法术的", l.echo.x, l.echo.y + l.echo.height / 2);
  } else if (p.echo === "teleporter") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText("乱跳难抓的", l.echo.x, l.echo.y + l.echo.height / 2);
  } else if (p.echo === "healer") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText(
      `挨打奶人的 ${p.healer_attacks ?? 0}`,
      l.echo.x,
      l.echo.y + l.echo.height / 2,
    );
  } else if (p.echo === "five_cost_animal_strengthener") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    const names = { knight: "马", bishop: "主", castle: "城" } as const;
    ctx.fillText(
      `五费一个的 ${(p.five_cost_animal_strengthener_pieces ?? []).map((x) => names[x]).join("")} · ${p.five_cost_animal_strengthener_preview ? names[p.five_cost_animal_strengthener_preview] : "—"} ${(p.five_cost_animal_strengthener_stored_mana ?? 0).toFixed(1)}`,
      l.echo.x,
      l.echo.y + l.echo.height / 2,
    );
  } else if (p.echo === "card_order_strengthener") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText(
      `三种调子的 ${(p.card_order_strengthener_sequence ?? []).join(" · ")}`,
      l.echo.x,
      l.echo.y + l.echo.height / 2,
    );
  } else if (p.echo === "dark_caster_commander") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText(
      `叠条喊人的 ${Math.max(0, Math.floor(p.dark_caster_commander_corruption ?? 0))}/${p.dark_caster_commander_max ?? 124}`,
      l.echo.x,
      l.echo.y + l.echo.height / 2,
    );
  } else if (p.echo === "bond_strengthener") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText("拉线强化的", l.echo.x, l.echo.y + l.echo.height / 2);
  } else if (p.echo === "three_colored") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText("红色·三种颜色的", l.echo.x, l.echo.y + l.echo.height / 2);
  } else if (p.echo === "big_animal_strengthener") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText("养大动物的", l.echo.x, l.echo.y + l.echo.height / 2);
  } else if (p.echo === "normal_attack_striker") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText("平A打人的", l.echo.x, l.echo.y + l.echo.height / 2);
  } else if (p.echo === "resource_converter") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText("到处乱走的", l.echo.x, l.echo.y + l.echo.height / 2);
  } else if (p.echo === "six_companion_carrier") {
    ctx.fillStyle = c.colors.text;
    ctx.textAlign = "left";
    ctx.font = `${Math.max(10, 12 * l.scale)}px sans-serif`;
    ctx.fillText("六个伙伴的", l.echo.x, l.echo.y + l.echo.height / 2);
  }
}

export function teammateHudRect(l: LayoutData): Rect {
  const factor = 0.5,
    minX = Math.min(l.echo.x, l.mana.x),
    minY = Math.min(...l.cards.map((r) => r.y));
  const maxX = Math.max(
      l.mana.x + l.mana.width,
      ...l.cards.map((r) => r.x + r.width),
    ),
    maxY = Math.max(
      l.mana.y + l.mana.height,
      ...l.cards.map((r) => r.y + r.height),
    );
  return {
    x: 12 * l.scale,
    y: Math.max(50, 54 * l.scale),
    width: (maxX - minX) * factor,
    height: (maxY - minY) * factor,
  };
}
/** Reuse the complete HUD in a scaled, read-only canvas region. */
export function drawTeammate(
  ctx: CanvasRenderingContext2D,
  l: LayoutData,
  t: Teammate,
  c: LayoutConfig,
  blocked = false,
  copyReady = false,
) {
  const factor = 0.5,
    rect = teammateHudRect(l),
    minX = Math.min(l.echo.x, l.mana.x),
    minY = Math.min(...l.cards.map((r) => r.y));
  ctx.save();
  ctx.translate(rect.x - minX * factor, rect.y - minY * factor);
  ctx.scale(factor, factor);
  drawHud(ctx, l, t, c, blocked || t.casting, undefined, copyReady);
  ctx.restore();
}
