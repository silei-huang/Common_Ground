import { isEchoId } from "./echo-identity.ts";
import type { Snapshot } from "./model";
const number = (v: unknown): v is number =>
  typeof v === "number" && Number.isFinite(v);
const point = (v: any) => v && number(v.x) && number(v.y);
export const validPlacement = (p: any) => p == null || (
  typeof p === "object" && typeof p.effect_id === "string" && p.effect_id.length > 0 &&
  ["summon", "companion", "spell"].includes(p.category) &&
  (p.max_cast_distance == null || (number(p.max_cast_distance) && p.max_cast_distance >= 0)) &&
  (p.target_range == null || (number(p.target_range) && p.target_range >= 0)) &&
  typeof p.current_half_only === "boolean" && p.parameters &&
  typeof p.parameters === "object" && !Array.isArray(p.parameters) &&
  Object.values(p.parameters).every(number)
);
const card = (c: any) =>
  !!c &&
  Number.isSafeInteger(c.id) &&
  typeof c.kind === "string" &&
  (c.red_upgraded === undefined || typeof c.red_upgraded === "boolean") &&
  Number.isSafeInteger(c.level) &&
  number(c.cost) &&
  typeof c.display_name === "string" &&
  typeof c.category === "string" &&
  validPlacement(c.placement) &&
  c.target_mode === "point" &&
  (c.max_cast_distance == null ||
    (number(c.max_cast_distance) && c.max_cast_distance >= 0)) &&
  (c.cast_half_only === undefined || typeof c.cast_half_only === "boolean") &&
  ["point", "circle", "path", "direction", "polygon", "none", "strip"].includes(
    c.preview_type,
  ) &&
  typeof c.available === "boolean" &&
  (c.effect_level == null ||
    (Number.isSafeInteger(c.effect_level) && c.effect_level > 0)) &&
  (c.effect_kind == null || typeof c.effect_kind === "string") &&
  (c.source_marker == null ||
    c.source_marker === "randomized_book" ||
    c.source_marker === "card_stealer") &&
  (c.spell_copier_copyable === undefined ||
    typeof c.spell_copier_copyable === "boolean") &&
  (c.expensive_spell_caster_bonus === undefined || typeof c.expensive_spell_caster_bonus === "boolean") &&
  (c.friendly_target_range == null ||
    (number(c.friendly_target_range) && c.friendly_target_range >= 0)) &&
  (c.preview_radius == null ||
    (number(c.preview_radius) && c.preview_radius >= 0)) &&
  (c.preview_width == null ||
    (number(c.preview_width) && c.preview_width >= 0));
const ronData = (p: any) => {
  const piece = (x: any) => x === "knight" || x === "bishop" || x === "castle";
  return (
    (p.five_cost_animal_strengthener_pieces === undefined ||
      (Array.isArray(p.five_cost_animal_strengthener_pieces) &&
        p.five_cost_animal_strengthener_pieces.length <= 3 &&
        p.five_cost_animal_strengthener_pieces.every(piece))) &&
    (p.five_cost_animal_strengthener_preview === undefined || piece(p.five_cost_animal_strengthener_preview)) &&
    (p.five_cost_animal_strengthener_stored_mana === undefined ||
      (number(p.five_cost_animal_strengthener_stored_mana) && p.five_cost_animal_strengthener_stored_mana >= 0))
  );
};
const card_order_strengthenerData = (p: any) =>
  p.card_order_strengthener_sequence === undefined ||
  (Array.isArray(p.card_order_strengthener_sequence) &&
    p.card_order_strengthener_sequence.length <= 2 &&
    p.card_order_strengthener_sequence.every(
      (x: unknown) =>
        Number.isSafeInteger(x) && Number(x) >= 0 && Number(x) <= 4294967295,
    ));
export function isSnapshot(v: any): v is Snapshot {
  return (
    !!v &&
    (v.teammate === undefined ||
      (v.mode === "duo" &&
        Number.isSafeInteger(v.teammate.player_id) &&
        number(v.teammate.mana) &&
        number(v.teammate.mana_max) &&
        v.teammate.mana_max >= 0 &&
        (v.teammate.echo === null || isEchoId(v.teammate.echo)) &&
        ronData(v.teammate) &&
        card_order_strengthenerData(v.teammate) &&
        Number.isSafeInteger(v.teammate.echo_cast_count) &&
        (v.teammate.healer_attacks === undefined ||
          (Number.isSafeInteger(v.teammate.healer_attacks) &&
            v.teammate.healer_attacks >= 0)) &&
        Array.isArray(v.teammate.hand) &&
        v.teammate.hand.length <= 4 &&
        v.teammate.hand.every(card) &&
        (v.teammate.preview === null || card(v.teammate.preview)) &&
        (v.teammate.companion === null || card(v.teammate.companion)) &&
        Number.isSafeInteger(v.teammate.move_cards) &&
        number(v.teammate.move_regen_progress) &&
        number(v.teammate.move_regen_interval) &&
        number(v.teammate.companion_remaining) &&
        number(v.teammate.companion_full) &&
        Number.isSafeInteger(v.teammate.companion_count) &&
        typeof v.teammate.casting === "boolean")) &&
    v.type === "snapshot" &&
    Number.isSafeInteger(v.seq) &&
    v.seq >= 0 &&
    typeof v.ack_token === "string" &&
    /^[0-9a-f]{32}$/.test(v.ack_token) &&
    Number.isSafeInteger(v.tick) &&
    v.tick >= 0 &&
    number(v.elapsed) &&
    v.elapsed >= 0 &&
    typeof v.mana_accelerated === "boolean" &&
    (v.result === null ||
      v.result?.outcome === "draw" ||
      (v.result?.outcome === "winner" &&
        Number.isSafeInteger(v.result.player_id)) ||
      (v.result?.outcome === "team_winner" &&
        (v.result.team === "a" || v.result.team === "b"))) &&
    (v.connected_slots === undefined ||
      (v.mode === "duo" &&
        Array.isArray(v.connected_slots) &&
        v.connected_slots.length === 4 &&
        v.connected_slots.every((x: any) => typeof x === "boolean"))) &&
    (v.mode === undefined || v.mode === "duo") &&
    (v.mode !== "duo" ||
      (number(v.rescue_duration) &&
        v.rescue_duration > 0 &&
        Array.isArray(v.players) &&
        v.players.length >= 2 &&
        v.players.length <= 4 &&
        new Set(v.players.map((p: any) => p.id)).size === v.players.length &&
        v.players.every(
          (p: any) =>
            (p.team === "a" || p.team === "b") &&
            typeof p.downed === "boolean" &&
            Number.isSafeInteger(p.knockdowns) &&
            p.knockdowns >= 0 &&
            (p.protection_remaining === undefined ||
              (number(p.protection_remaining) &&
                p.protection_remaining >= 0)) &&
            (p.rescue_progress === undefined ||
              (number(p.rescue_progress) && p.rescue_progress >= 0)) &&
            (p.rescuing === undefined ||
              (Number.isSafeInteger(p.rescuing) && p.rescuing > 0)) &&
            (p.rescue_available === undefined ||
              typeof p.rescue_available === "boolean"),
        ))) &&
    number(v.width) &&
    v.width > 0 &&
    number(v.height) &&
    v.height > 0 &&
    Array.isArray(v.players) &&
    v.players.every(
      (p: any) =>
        p &&
        Number.isSafeInteger(p.id) &&
        (p.crystal_count === undefined ||
          (Number.isSafeInteger(p.crystal_count) && p.crystal_count >= 0)) &&
        (p.control_immune_carrot_count === undefined ||
          (Number.isSafeInteger(p.control_immune_carrot_count) &&
            p.control_immune_carrot_count >= 0)) &&
        point(p.position) &&
        (p.placement_radius === undefined ||
          (number(p.placement_radius) && p.placement_radius >= 0)) &&
        point(p.target) &&
        number(p.facing) &&
        number(p.hit_radius) &&
        p.hit_radius >= 0 &&
        number(p.health) &&
        number(p.max_health) &&
        p.max_health > 0 &&
        (p.shield === undefined || (number(p.shield) && p.shield >= 0)) &&
        (p.height === undefined ||
          p.height === "air" ||
          p.height === "ground") &&
        (p.lift_progress == null ||
          (number(p.lift_progress) &&
            p.lift_progress >= 0 &&
            p.lift_progress <= 1)) &&
        p.effects &&
        ["block_move", "block_cast", "block_attack", "control_immune"].every(
          (k) => typeof p.effects[k] === "boolean",
        ) &&
        (p.effects.reverse_targets === undefined ||
          typeof p.effects.reverse_targets === "boolean"),
    ) &&
    (v.area_visuals === undefined ||
      (Array.isArray(v.area_visuals) &&
        v.area_visuals.every(
          (e: any) =>
            e &&
            point(e.center) &&
            number(e.radius) &&
            e.radius >= 0 &&
            number(e.progress) &&
            e.progress >= 0 &&
            e.progress <= 1 &&
            typeof e.visual === "string" &&
            (e.half_angle === undefined || (number(e.half_angle) && e.half_angle > 0 && e.half_angle <= Math.PI)) &&
            (e.health === undefined || (number(e.health) && e.health >= 0)) &&
            (e.max_health === undefined ||
              (number(e.max_health) && e.max_health > 0)) &&
            (e.source === undefined || point(e.source)),
        ))) &&
    Array.isArray(v.cast_visuals) &&
    v.cast_visuals.every(
      (e: any) =>
        e &&
        point(e.origin) &&
        point(e.direction) &&
        number(e.width) &&
        e.width >= 0,
    ) &&
    Array.isArray(v.visual_effects) &&
    v.visual_effects.every(
      (e: any) =>
        e &&
        Number.isSafeInteger(e.id) &&
        typeof e.kind === "string" &&
        point(e.origin) &&
        point(e.direction) &&
        number(e.width) &&
        e.width >= 0 &&
        Number.isSafeInteger(e.tick) &&
        number(e.amount) &&
        e.amount >= 0,
    ) &&
    (v.units === undefined ||
      (Array.isArray(v.units) &&
        v.units.every(
          (u: any) =>
            u &&
            Number.isSafeInteger(u.id) &&
            (u.crystal_count === undefined ||
              (Number.isSafeInteger(u.crystal_count) &&
                u.crystal_count >= 0)) &&
            (u.control_immune_carrot_count === undefined ||
              (Number.isSafeInteger(u.control_immune_carrot_count) &&
                u.control_immune_carrot_count >= 0)) &&
            (u.owner === undefined ||
              (Number.isSafeInteger(u.owner) && u.owner > 0)) &&
            typeof u.name === "string" &&
            (u.heal_target === undefined ||
              typeof u.heal_target === "boolean") &&
            (u.level === undefined ||
              (Number.isSafeInteger(u.level) && u.level > 0)) &&
            point(u.position) &&
            (u.height === undefined ||
              u.height === "air" ||
              u.height === "ground") &&
            (u.placement_radius === undefined ||
              (number(u.placement_radius) && u.placement_radius >= 0)) &&
            (u.team === "a" || u.team === "b") &&
            number(u.hit_radius) &&
            u.hit_radius >= 0 &&
            number(u.health) &&
            number(u.max_health) &&
            u.max_health > 0 &&
            (u.shield === undefined || (number(u.shield) && u.shield >= 0)) &&
            number(u.facing) &&
            (u.copy_cooldown == null ||
              (number(u.copy_cooldown) && u.copy_cooldown >= 0)) &&
            (u.copying === undefined || typeof u.copying === "boolean") &&
            (u.invisible === undefined || typeof u.invisible === "boolean") &&
            (u.lift_progress == null ||
              (number(u.lift_progress) &&
                u.lift_progress >= 0 &&
                u.lift_progress <= 1)),
        ))) &&
    Array.isArray(v.projectiles) &&
    v.projectiles.every(
      (p: any) =>
        p &&
        Number.isSafeInteger(p.id) &&
        point(p.position) &&
        (p.team === "a" || p.team === "b") &&
        typeof p.visual === "string" &&
        (p.placement_radius === undefined ||
          (number(p.placement_radius) && p.placement_radius >= 0)),
    ) &&
    v.private &&
    (v.private.dark_caster_commander_corruption === undefined ||
      (number(v.private.dark_caster_commander_corruption) &&
        v.private.dark_caster_commander_corruption >= 0)) &&
    (v.private.dark_caster_commander_max === undefined ||
      (Number.isSafeInteger(v.private.dark_caster_commander_max) && v.private.dark_caster_commander_max > 0)) &&
    (v.private.killing_melon_layers === undefined ||
      (Number.isSafeInteger(v.private.killing_melon_layers) &&
        v.private.killing_melon_layers >= 0 &&
        v.private.killing_melon_layers <= 4)) &&
    (v.private.echo == null || isEchoId(v.private.echo)) &&
    ronData(v.private) &&
    card_order_strengthenerData(v.private) &&
    (v.private.echo_cast_count === undefined ||
      (Number.isSafeInteger(v.private.echo_cast_count) &&
        v.private.echo_cast_count >= 0 &&
        v.private.echo_cast_count <= 2)) &&
    (v.private.healer_attacks === undefined ||
      (Number.isSafeInteger(v.private.healer_attacks) &&
        v.private.healer_attacks >= 0)) &&
    (v.private.card_notices === undefined ||
      (Array.isArray(v.private.card_notices) &&
        v.private.card_notices.every(
          (e: any) =>
            Array.isArray(e) &&
            e.length === 3 &&
            Number.isSafeInteger(e[0]) &&
            e[0] > 0 &&
            typeof e[1] === "string" &&
            Number.isSafeInteger(e[2]) &&
            e[2] >= 0,
        ))) &&
    (v.private.steal_notices === undefined ||
      (Array.isArray(v.private.steal_notices) &&
        v.private.steal_notices.every(
          (e: any) =>
            Array.isArray(e) &&
            Number.isSafeInteger(e[0]) &&
            e[0] > 0 &&
            typeof e[1] === "string",
        ))) &&
    (v.private.companion_spawn_radius == null ||
      (number(v.private.companion_spawn_radius) &&
        v.private.companion_spawn_radius >= 0)) &&
    number(v.private.mana) &&
    number(v.private.mana_max) &&
    v.private.mana_max >= 0 &&
    number(v.private.companion_full) &&
    v.private.companion_full >= 0 &&
    number(v.private.move_regen_progress) &&
    number(v.private.move_regen_interval) &&
    v.private.move_regen_interval > 0 &&
    typeof v.private.move_active === "boolean" &&
    (v.private.move_source_supported === undefined || typeof v.private.move_source_supported === "boolean") &&
    (v.private.temporary_apparition === undefined ||
      typeof v.private.temporary_apparition === "boolean") &&
    (v.private.temporary_apparition_range === undefined ||
      (number(v.private.temporary_apparition_range) &&
        v.private.temporary_apparition_range > 0)) &&
    typeof v.private.move_window_active === "boolean" &&
    number(v.private.move_window_duration) &&
    number(v.private.move_window_remaining) &&
    Number.isSafeInteger(v.private.move_cards) &&
    Array.isArray(v.private.hand) &&
    v.private.hand.every(card) &&
    (v.private.preview === null || card(v.private.preview)) &&
    (v.private.companion === null || card(v.private.companion)) &&
    Number.isSafeInteger(v.private.companion_count) &&
    v.private.companion_count >= 0 &&
    typeof v.private.companion_ready === "boolean" &&
    number(v.private.companion_remaining) &&
    typeof v.private.casting === "boolean" &&
    Number.isSafeInteger(v.private.cast_queue_rejections) &&
    v.private.cast_queue_rejections >= 0
  );
}
