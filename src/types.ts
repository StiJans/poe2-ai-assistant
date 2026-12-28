export type GameLocale = "en" | "ru";
export type ItemRarity =
  | "normal"
  | "magic"
  | "rare"
  | "unique"
  | "currency"
  | "gem"
  | "quest"
  | "unknown";

export type VerdictAction = "trash" | "sell" | "craft" | "keep";

export interface AppSettings {
  ui_language: string;
  ai_language: string;
  league: string;
  hotkey: string;
  passive_hotkey: string;
  one_click_copy: boolean;
  advanced_mod_copy: boolean;
  only_when_poe2_focused: boolean;
  min_value_exalted: number;
  auto_hide_seconds: number;
  ai_enabled: boolean;
  ai_auto_evaluate: boolean;
  ai_skip_priced_items: boolean;
  ai_provider_preset: string;
  ai_base_url: string;
  fast_model: string;
  smart_model: string;
  market_source: string;
  ggg_client_id: string;
  ggg_character_name: string;
  trade_tolerance_pct: number;
  trade_status: string;
  ocr_vision_fallback: boolean;
  pob2_install_path: string;
  tree_json_path: string;
  enable_eval_log: boolean;
  send_anomaly_reports: boolean;
}

export interface MarketSyncInfo {
  league: string;
  source: string;
  divine_to_exalted: number;
  item_count: number;
  updated_at: number;
}

export interface EquippedSlotSummary {
  slot: string;
  name: string;
  base_type: string;
  weapon_dps: number | null;
  spirit: number | null;
}

export interface BuildContext {
  name: string;
  class_name: string;
  ascendancy: string;
  level: number;
  source: string;
  main_skill: string;
  dps: number | null;
  ehp: number | null;
  life: number | null;
  energy_shield: number | null;
  spirit: number | null;
  fire_res: number;
  cold_res: number;
  lightning_res: number;
  chaos_res: number;
  strength: number;
  dexterity: number;
  intelligence: number;
  passive_node_ids: number[];
  equipped: Record<string, EquippedSlotSummary>;
  notes: string;
  imported_at: number;
}

export interface GggCharacterSummary {
  name: string;
  class: string;
  league: string;
  level: number;
}

export interface BuildFitNote {
  kind: "positive" | "warning" | "neutral";
  text: string;
}

export interface BuildFitReport {
  build_name: string;
  notes: BuildFitNote[];
  has_upgrade_signal: boolean;
}

export interface SettingsPayload {
  settings: AppSettings;
  has_api_key: boolean;
  has_ggg_token: boolean;
  os_name: string;
  market_meta: MarketSyncInfo | null;
  active_build: BuildContext | null;
}

export interface ItemMod {
  text: string;
  kind: "implicit" | "enchant" | "rune" | "explicit" | "fractured" | "desecrated";
  affix_type: "prefix" | "suffix" | null;
  tier: number | null;
  mod_name: string | null;
  values: number[];
  roll_pct: number | null;
  roll_range?: string | null;
  is_overroll: boolean;
}

export interface WeaponStats {
  physical_dps: number;
  elemental_dps: number;
  total_dps: number;
  attacks_per_second: number;
  crit_chance: number | null;
}

export interface ItemRequirements {
  level: number | null;
  strength: number | null;
  dexterity: number | null;
  intelligence: number | null;
}

export interface ItemDefences {
  armour: number | null;
  evasion: number | null;
  energy_shield: number | null;
  block_chance: number | null;
}

export interface ParsedItem {
  locale: GameLocale;
  item_class: string;
  rarity: ItemRarity;
  name: string;
  base_type: string;
  canonical_lookup_name: string;
  item_level: number | null;
  quality: number | null;
  spirit: number | null;
  sockets: number;
  stack_size: [number, number] | null;
  requirements: ItemRequirements;
  defences: ItemDefences;
  weapon_stats: WeaponStats | null;
  mods: ItemMod[];
  open_prefixes: number | null;
  open_suffixes: number | null;
  avg_roll_pct: number | null;
  has_overroll: boolean;
  corrupted: boolean;
  mirrored: boolean;
  unidentified: boolean;
  split: boolean;
  raw_text: string;
}

export interface CachedPrice {
  item_name: string;
  category: string;
  exalted_value: number;
  divine_value: number;
  chaos_value: number | null;
  source: string;
  updated_at: number;
}

export type RollQuality = "top" | "good" | "mid" | "weak" | "penalty";

export interface TierBand {
  tier: number;
  start_pct: number;
  end_pct: number;
  lo: number;
  hi: number;
  ilvl: number;
}

export interface ScoreFactor {
  label: string;
  points: number;
  quality: RollQuality;
  tier: number | null;
  affix_kind?: string | null;
  is_hybrid?: boolean;
  roll_pct?: number | null;
  min_value?: number | null;
  max_value?: number | null;
  tier_bands?: TierBand[];
  is_avg_bounds?: boolean;
}

export interface PossibleUniqueCandidate {
  name: string;
  exalted_value: number;
  divine_value: number;
}

export interface CraftStep {
  currency_id: string;
  currency_name: string;
  icon_url?: string | null;
  price_ex?: number | null;
  hit_pct?: number | null;
  hit_approx?: boolean;
  tag: string;
  text: string;
  tooltip: string;
}

export interface CraftPlan {
  primary: CraftStep[];
  advanced?: CraftStep[];
}

export interface CraftValueDelta {
  mod_text: string;
  prev_text: string;
}

export interface CraftDiff {
  prev_score: number;
  cur_score: number;
  score_delta: number;
  prev_grade: string;
  cur_grade: string;
  added_mods: string[];
  removed_mods: string[];
  changed_mods: CraftValueDelta[];
  became_corrupted: boolean;
  sockets_delta: number;
  orb_id?: string;
  orb_name_en?: string;
  orb_name_ru?: string;
  outcome: "win" | "neutral" | "miss";
  summary_en: string;
  summary_ru: string;
}

export interface CraftLogStep {
  step_num: number;
  prev_score: number;
  cur_score: number;
  score_delta: number;
  grade: string;
  open_prefixes: number | null;
  open_suffixes: number | null;
  orb_id?: string;
  orb_name_en?: string;
  orb_name_ru?: string;
  orb_icon_url?: string | null;
  outcome: "win" | "neutral" | "miss";
  summary_en: string;
  summary_ru: string;
  added_mods: string[];
  added_factors?: ScoreFactor[];
  removed_mods: string[];
  ts: number;
}

export interface CraftSessionLog {
  id: string;
  item_name: string;
  base_type: string;
  item_class: string;
  item_level: number | null;
  current_score: number;
  current_grade: string;
  started_at: number;
  updated_at: number;
  steps: CraftLogStep[];
}

export interface ItemVerdict {
  action: VerdictAction;
  action_label?: string | null;
  summary: string;
  craft_advice: string | null;
  key_mods: string[];
  highlights: string[];
  local_score: number | null;
  score_grade: string | null;
  score_breakdown: ScoreFactor[];
  estimated_tier: string;
  model_used: string;
  from_ai: boolean;
}

export interface TradeListingSummary {
  price_amount: number;
  price_currency: string;
  exalted_equivalent: number;
  indexed: string;
  status: string;
  ilvl?: number | null;
  corrupted?: boolean;
  sockets?: number;
  has_enchant?: boolean;
}

export interface TradeEstimate {
  query_id: string;
  trade_url: string;
  total_matches: number;
  sample_count: number;
  trimmed_outliers: number;
  min_exalted: number;
  median_exalted: number;
  max_exalted: number;
  matched_mods: string[];
  base_filters?: string[];
  status_option?: string;
  this_base_only?: boolean;
  listings: TradeListingSummary[];
}

export interface CheckResult {
  item: ParsedItem;
  market_price: CachedPrice | null;
  divine_to_exalted: number | null;
  chaos_to_exalted?: number | null;
  verdict: ItemVerdict;
  build_fit: BuildFitReport | null;
  craft_plan?: CraftPlan | null;
  craft_diff?: CraftDiff | null;
  craft_steps?: CraftLogStep[];
  possible_uniques?: PossibleUniqueCandidate[];
  trade_status?: string;
  poe2db_url: string;
  latency_ms: number;
}

export interface NearbyNodeSuggestion {
  name: string;
  steps: number;
  dps_delta_pct: number;
  ehp_delta_pct: number;
  dps_per_point: number;
}

export interface NodeDeltaReport {
  node_name: string;
  matched_in_tree: boolean;
  is_notable: boolean;
  is_keystone: boolean;
  stats: string[];
  points_cost: number;
  dps_delta_pct: number;
  ehp_delta_pct: number;
  dps_per_point: number;
  ehp_per_point: number;
  res_deltas: [number, number, number, number];
  attr_deltas: [number, number, number];
  spirit_delta: number;
  closes_res_gaps: string[];
  better_nearby: NearbyNodeSuggestion[];
  recommendation: "take" | "situational" | "skip";
  engine_used: string;
}

export interface PassiveCheckResult {
  report: NodeDeltaReport;
  verdict_text: string;
  ocr_engine: string;
  from_ai: boolean;
  latency_ms: number;
}

export interface UpdateCheckResult {
  current_version: string;
  available: boolean;
  version: string | null;
  body: string | null;
  configured: boolean;
}

export interface UpdateProgress {
  downloaded: number;
  total: number | null;
}

export interface AiModelOption {
  id: string;
  hint: string;
}

export interface AiModelsResult {
  models: AiModelOption[];
  current_available: boolean;
}

export interface AskAiResult {
  verdict: ItemVerdict;
  remaining_today: number | null;
  daily_limit: number | null;
  used_cloud: boolean;
  latency_ms: number;
}

export type OverlayEvent =
  | { status: "loading"; item_name: string | null }
  | {
      status: "result";
      result: CheckResult;
      auto_hide_seconds: number;
      min_value_exalted: number;
    }
  | {
      status: "passive";
      result: PassiveCheckResult;
      auto_hide_seconds: number;
    }
  | { status: "error"; message: string };
