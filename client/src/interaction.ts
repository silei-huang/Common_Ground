import { contains } from "./layout.ts";
import type { LayoutData } from "./layout.ts";
import type { Card, Input, Private } from "./model.ts";
/** Old servers reject unknown fields, so only send the optional source after advertisement. */
export function moveCommand(target: { x: number; y: number }, source: "ground_click" | "card_drag", supported: boolean): Input {
  return supported ? { type: "move", source, ...target } : { type: "move", ...target };
}
export type Selection = {
  type: "cast_card" | "cast_companion" | "move";
  card_id: number;
};
/** Resolve the slots from the last frame the player could see. */
export function visibleSelections(p: Private): (Selection | null)[] {
  return [
    p.move_cards > 0 ? { type: "move", card_id: 0 } : null,
    p.companion && p.companion_ready ? { type: "cast_companion", card_id: p.companion.id } : null,
    ...Array.from({ length: 4 }, (_, i) => p.hand[i] ? { type: "cast_card" as const, card_id: p.hand[i].id } : null),
    null,
  ];
}
export type Drag = {
  pointer: number;
  selection: Selection;
  point: { x: number; y: number };
};
/** The server decides queue eligibility; don't suppress a valid request solely
 * because the current cast makes the presentation flag unavailable. */
export function canRequestAutoCard(
  card: Card,
  p: Private,
  owner:
    | { health: number; downed?: boolean; effects: { block_cast: boolean } }
    | undefined,
): boolean {
  if (!owner || owner.health <= 0 || owner.downed || owner.effects.block_cast)
    return false;
  if (card.available) return true;
  if (!p.casting || (card.kind === "spell_copy" && !card.effect_kind))
    return false;
  const tolerance =
    32 * Number.EPSILON * Math.max(Math.abs(p.mana), Math.abs(card.cost), 1);
  return p.mana + tolerance >= card.cost;
}
export function isBattlePoint(
  layout: LayoutData,
  point: { x: number; y: number },
): boolean {
  const epsilon = 1e-7;
  return (
    point.x >= -epsilon &&
    point.x <= layout.cancel.width + epsilon &&
    point.y >= -epsilon &&
    point.y <= layout.cancel.y + layout.cancel.height + epsilon
  );
}
export function isHudPoint(
  layout: LayoutData,
  point: { x: number; y: number },
): boolean {
  return (
    contains(layout.echo, point) ||
    contains(layout.mana, point) ||
    layout.cards.some((r) => contains(r, point))
  );
}
export class Interaction {
  drag: Drag | null = null;
  private tapStart: { x: number; y: number } | null = null;
  private lastTap: {
    id: number;
    type: Selection["type"];
    time: number;
  } | null = null;
  private static readonly doubleTapMs = 350;
  discardTapHistory() {
    this.lastTap = null;
  }
  begin(
    pointer: number,
    point: { x: number; y: number },
    layout: LayoutData,
    slots: (Selection | null)[],
  ): "drag" | "move" | "none" {
    if (this.drag) return "none";
    for (let i = 0; i < layout.cards.length; i++) {
      if (contains(layout.cards[i], point)) {
        const selection = slots[i];
        if (selection) {
          this.drag = { pointer, selection, point };
          this.tapStart = point;
          return "drag";
        }
        this.lastTap = null;
        return "none";
      }
    }
    this.lastTap = null;
    return !isHudPoint(layout, point) && isBattlePoint(layout, point)
      ? "move"
      : "none";
  }
  update(pointer: number, point: { x: number; y: number }) {
    if (this.drag?.pointer === pointer) {
      this.drag.point = point;
      if (
        this.tapStart &&
        Math.hypot(point.x - this.tapStart.x, point.y - this.tapStart.y) > 8
      )
        this.tapStart = null;
    }
  }
  doubleTap(
    pointer: number,
    point: { x: number; y: number },
    layout: LayoutData,
    time: number,
  ): Selection | null {
    if (this.drag?.pointer !== pointer) return null;
    const drag = this.drag,
      start = this.tapStart;
    this.tapStart = null;
    if (
      !drag ||
      drag.pointer !== pointer ||
      !start ||
      drag.selection.type === "move" ||
      Math.hypot(point.x - start.x, point.y - start.y) > 8 ||
      !layout.cards.some((r) => contains(r, point) && contains(r, start))
    ) {
      this.lastTap = null;
      return null;
    }
    const selection = drag.selection,
      previous = this.lastTap;
    if (
      previous &&
      previous.id === selection.card_id &&
      previous.type === selection.type &&
      time >= previous.time &&
      time - previous.time <= Interaction.doubleTapMs
    ) {
      this.lastTap = null;
      return selection;
    }
    this.lastTap = { id: selection.card_id, type: selection.type, time };
    return null;
  }
  end(
    pointer: number,
    point: { x: number; y: number },
    layout: LayoutData,
  ): Selection | null {
    if (this.drag?.pointer !== pointer) return null;
    const selected = this.drag.selection;
    this.drag = null;
    return isBattlePoint(layout, point) && !isHudPoint(layout, point)
      ? selected
      : null;
  }
  cancel(pointer?: number) {
    if (pointer === undefined || this.drag?.pointer === pointer) {
      this.drag = null;
      this.tapStart = null;
      this.lastTap = null;
    }
  }
}
