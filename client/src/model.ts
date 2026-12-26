import type { Echo } from "./echo-identity.ts";
export type Point = { x: number; y: number };
export type PlacementPreview = {
  effect_id: string;
  category: "summon" | "companion" | "spell";
  max_cast_distance: number | null;
  target_range: number | null;
  current_half_only: boolean;
  parameters: Record<string, number>;
};
export type Card = {
  id: number;
  kind: string;
  level: number;
  cost: number;
  display_name: string;
  category: string;
  target_mode: string;
  max_cast_distance?: number | null;
  cast_half_only?: boolean;
  friendly_target_range?: number | null;
  preview_type:
    | "point"
    | "circle"
    | "path"
    | "direction"
    | "polygon"
    | "none"
    | "strip";
  source_marker?: "randomized_book" | "card_stealer" | null;
  spell_copier_copyable?: boolean;
  expensive_spell_caster_bonus?: boolean;
  red_upgraded?: boolean;
  effect_level?: number | null;
  effect_kind?: string | null;
  preview_radius: number | null;
  preview_width: number | null;
  available: boolean;
  placement?: PlacementPreview | null;
};
export type Private = {
  move_source_supported?: boolean;
  card_shared?: boolean;
  card_order_strengthener_sequence?: number[];
  dark_caster_commander_corruption?: number;
  dark_caster_commander_max?: number;
  killing_melon_layers?: number;
  echo?: Echo;
  echo_cast_count?: number;
  healer_attacks?: number;
  five_cost_animal_strengthener_pieces?: ("knight" | "bishop" | "castle")[];
  five_cost_animal_strengthener_preview?: "knight" | "bishop" | "castle";
  five_cost_animal_strengthener_stored_mana?: number;
  steal_notices?: [number, string][];
  card_notices?: [number, string, number][];
  mana: number;
  mana_max: number;
  move_cards: number;
  hand: Card[];
  preview: Card | null;
  companion: Card | null;
  companion_spawn_radius?: number | null;
  companion_count: number;
  companion_ready: boolean;
  companion_remaining: number;
  companion_full: number;
  move_regen_progress: number;
  move_regen_interval: number;
  move_active: boolean;
  temporary_apparition?: boolean;
  temporary_apparition_range?: number;
  move_window_active: boolean;
  move_window_duration: number;
  move_window_remaining: number;
  casting: boolean;
  cast_queue_rejections: number;
};
export type Teammate = Private & { player_id: number };
export type Snapshot = {
  teammate?: Teammate;
  peer_connected?: boolean;
  connected_slots?: boolean[];
  type: "snapshot";
  mode?: "duo";
  rescue_duration?: number;
  seq: number;
  ack_token: string;
  tick: number;
  elapsed: number;
  mana_accelerated: boolean;
  result:
    | { outcome: "winner"; player_id: number }
    | { outcome: "team_winner"; team: "a" | "b" }
    | { outcome: "draw" }
    | null;
  width: number;
  height: number;
  private: Private;
  visual_effects: {
    id: number;
    kind: string;
    origin: Point;
    direction: Point;
    width: number;
    tick: number;
    amount: number;
  }[];
  cast_visuals: { origin: Point; direction: Point; width: number }[];
  area_visuals?: {
    half_angle?: number;
    center: Point;
    radius: number;
    progress: number;
    visual: string;
    health?: number;
    max_health?: number;
    source?: Point;
  }[];
  units?: {
    id: number;
    crystal_count?: number;
    control_immune_carrot_count?: number;
    owner?: number;
    name: string;
    level?: number;
    heal_target?: boolean;
    position: Point;
    height?: "air" | "ground";
    placement_radius?: number;
    team: "a" | "b";
    hit_radius: number;
    health: number;
    max_health: number;
    shield?: number;
    facing: number;
    copy_cooldown?: number | null;
    copying?: boolean;
    invisible?: boolean;
    healing_reduced?: boolean;
    lift_progress?: number | null;
  }[];
  projectiles: {
    id: number;
    position: Point;
    team: "a" | "b";
    visual: string;
    placement_radius?: number;
  }[];
  players: {
    id: number;
    crystal_count?: number;
    control_immune_carrot_count?: number;
    team?: "a" | "b";
    downed?: boolean;
    knockdowns?: number;
    rescue_progress?: number;
    rescuing?: number;
    rescue_available?: boolean;
    protection_remaining?: number;
    position: Point;
    placement_radius?: number;
    target: Point;
    facing: number;
    hit_radius: number;
    health: number;
    max_health: number;
    shield?: number;
    height?: "air" | "ground";
    lift_progress?: number | null;
    effects: {
      block_move: boolean;
      block_cast: boolean;
      block_attack: boolean;
      control_immune: boolean;
      reverse_targets?: boolean;
      invisible?: boolean;
      healing_taken_multiplier?: number;
    };
  }[];
};
export type Input =
  | { type: "rescue"; target_player: number }
  | { type: "move"; x: number; y: number; source?: "ground_click" | "card_drag" | "card_aim" | "hud_tap" }
  | {
      type: "cast_card" | "cast_companion";
      card_id: number;
      x: number;
      y: number;
      target_self?: boolean;
    }
  | { type: "auto_cast_card" | "auto_cast_companion"; card_id: number };
