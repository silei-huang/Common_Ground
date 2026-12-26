import { isSnapshot, validPlacement } from "./snapshot.ts";
import type { Snapshot } from "./model.ts";
/** One connection owns one dictionary. Unknown/corrupt references fail closed. */
export class CardDictionary {
  private templates = new Map<number, Record<string, unknown>>();
  private effects = new Map<string, Record<string, unknown>>();
  private placements = new Map<number, Record<string, unknown>>();
  private manaMin = 0;
  private owner: number | null = null;
  private definitions: Record<string, Record<string, unknown>>;
  constructor(definitions: Record<string, Record<string, unknown>> = {}) {
    this.definitions = definitions;
  }
  restore(input: any): Snapshot {
    if (!input?.private || input.private.card_format !== "ids-v1") {
      if (!isSnapshot(input)) throw Error("invalid full snapshot");
      return input;
    }
    const p = input.private,
      staged = new Map(this.templates),
      stagedEffects = new Map(this.effects),
      stagedPlacements = new Map(this.placements);
    if (p.placement_registrations !== undefined && !Array.isArray(p.placement_registrations))
      throw Error("invalid placement registrations");
    for (const entry of p.placement_registrations ?? []) {
      if (!entry || !Number.isSafeInteger(entry.id) || entry.id <= 0 ||
          !entry.geometry || !validPlacement(entry.geometry))
        throw Error("invalid placement registration");
      const old = stagedPlacements.get(entry.id);
      if (old && JSON.stringify(old) !== JSON.stringify(entry.geometry))
        throw Error("conflicting placement registration");
      stagedPlacements.set(entry.id, entry.geometry);
    }
    if (stagedPlacements.size > 8192) throw Error("placement dictionary capacity");
    if (
      p.card_effect_registrations !== undefined &&
      !Array.isArray(p.card_effect_registrations)
    )
      throw Error("invalid effect registrations");
    for (const entry of p.card_effect_registrations ?? []) {
      if (
        !entry ||
        typeof entry.kind !== "string" ||
        !entry.kind ||
        !entry.metadata ||
        typeof entry.metadata !== "object" ||
        Array.isArray(entry.metadata) ||
        Object.keys(entry.metadata).some(
          (k) =>
            ![
              "display_name",
              "target_mode",
              "max_cast_distance",
              "cast_half_only",
              "friendly_target_range",
              "preview_type",
              "preview_radius",
              "preview_width",
              "spell_copier_copyable",
            ].includes(k),
        )
      )
        throw Error("invalid effect registration");
      const old = stagedEffects.get(entry.kind);
      if (old && JSON.stringify(old) !== JSON.stringify(entry.metadata))
        throw Error("conflicting effect registration");
      stagedEffects.set(entry.kind, entry.metadata);
    }
    if (stagedEffects.size > 8192) throw Error("effect dictionary capacity");
    const exceptions = p.card_exceptions ?? 0;
    if (
      !Number.isSafeInteger(exceptions) ||
      exceptions < 0 ||
      exceptions > 63 ||
      !Array.isArray(p.hand)
    )
      throw Error("invalid compact cards");
    const manaMin = p.card_mana_min ?? this.manaMin,
      ownerId = p.card_owner ?? this.owner;
    if (
      typeof manaMin !== "number" ||
      !Number.isFinite(manaMin) ||
      !Number.isSafeInteger(ownerId)
    )
      throw Error("missing card context");
    const owner = input.players?.find((v: any) => v.id === ownerId);
    if (!owner) throw Error("missing card owner");
    if (
      p.card_registrations !== undefined &&
      !Array.isArray(p.card_registrations)
    )
      throw Error("invalid registrations");
    for (const card of p.card_registrations ?? []) {
      if (
        !card ||
        !Number.isSafeInteger(card.id) ||
        card.id < 0 ||
        "available" in card
      )
        throw Error("invalid registration");
      let full = card;
      if (
        p.card_shared === true &&
        typeof card.kind === "string" &&
        this.definitions[card.kind]
      ) {
        const def = this.definitions[card.kind];
        const defaults = {
          cost: def.base_cost,
          display_name: def.display_name,
          quality: def.quality ?? null,
          category: def.category,
          target_mode: def.target_mode,
          max_cast_distance:
            def.category === "companion"
              ? (def.max_cast_distance ?? null)
              : def.effect_id === "big_shield"
                ? (def.target_range ?? null)
                : null,
          friendly_target_range: def.friendly_target_range ?? null,
          preview_type: def.preview_type,
          preview_radius: def.preview_radius ?? null,
          preview_width: def.preview_width ?? null,
        };
        full = { ...defaults, ...card };
      }
      const old = staged.get(card.id);
      if (old && JSON.stringify(old) !== JSON.stringify(full))
        throw Error("conflicting registration");
      staged.set(card.id, full);
    }
    if (staged.size > 8192) throw Error("card dictionary capacity");
    const extra = p.card_overrides ?? {};
    if (!extra || typeof extra !== "object" || Array.isArray(extra))
      throw Error("invalid overrides");
    const restore = (id: unknown, index: number) => {
      if (!Number.isSafeInteger(id) || Number(id) < 0)
        throw Error("invalid card id");
      const base = staged.get(Number(id));
      if (!base) throw Error("unknown card id");
      const patch = extra[String(id)] ?? {};
      if (
        !patch ||
        typeof patch !== "object" ||
        Array.isArray(patch) ||
        "id" in patch ||
        "available" in patch
      )
        throw Error("invalid patch");
      const ref = patch.effect_ref;
      if (
        ref !== undefined &&
        (typeof ref !== "string" ||
          !stagedEffects.has(ref) ||
          (patch.effect_kind !== undefined && patch.effect_kind !== ref))
      )
        throw Error("unknown effect reference");
      const { effect_ref, ...fields } = patch;
      const card = {
        ...base,
        ...(ref === undefined ? {} : stagedEffects.get(ref)),
        ...fields,
      };
      const placementRef = card.placement_ref;
      if (placementRef !== undefined && placementRef !== null) {
        if (!Number.isSafeInteger(placementRef) || !stagedPlacements.has(placementRef))
          throw Error("unknown placement reference");
        card.placement = stagedPlacements.get(placementRef);
      } else if (placementRef === null) {
        card.placement = null;
      }
      delete card.placement_ref;
      if (ref !== undefined && card.effect_kind !== ref)
        throw Error("effect identity mismatch");
      const cost = card.cost;
      if (typeof cost !== "number" || !Number.isFinite(cost))
        throw Error("invalid cost");
      const mana = p.mana,
        tolerance =
          32 * Number.EPSILON * Math.max(Math.abs(mana), Math.abs(cost), 1);
      let available =
        (card.kind !== "spell_copy" || card.effect_kind != null) &&
        !p.casting &&
        mana - manaMin + tolerance >= cost;
      if (index < p.hand.length || index === p.hand.length + 1)
        available =
          available &&
          !input.result &&
          owner.health > 0 &&
          !owner.effects.block_cast;
      if (index === p.hand.length + 1)
        available = available && p.companion_ready;
      if ((exceptions & (1 << index)) !== 0) available = !available;
      return { ...card, available };
    };
    const hand = p.hand.map((id: unknown, i: number) => restore(id, i));
    const preview =
      p.preview === null ? null : restore(p.preview, p.hand.length);
    const companion =
      p.companion === null ? null : restore(p.companion, p.hand.length + 1);
    const restored = { ...input, private: { ...p, hand, preview, companion } };
    if (!isSnapshot(restored)) throw Error("invalid restored snapshot");
    this.templates = staged;
    this.effects = stagedEffects;
    this.placements = stagedPlacements;
    this.manaMin = manaMin;
    this.owner = ownerId;
    return restored;
  }
}
