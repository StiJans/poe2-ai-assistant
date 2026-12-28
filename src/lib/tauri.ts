import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AiModelsResult,
  AppSettings,
  AskAiResult,
  BuildContext,
  CachedPrice,
  CheckResult,
  CraftSessionLog,
  GggCharacterSummary,
  MarketSyncInfo,
  OverlayEvent,
  ParsedItem,
  PassiveCheckResult,
  SettingsPayload,
  TradeEstimate,
  UpdateCheckResult,
  UpdateProgress,
} from "../types";

export const api = {
  getSettings: () => invoke<SettingsPayload>("get_settings"),
  saveSettings: (settings: AppSettings, apiKey?: string) =>
    invoke<SettingsPayload>("save_settings", {
      settings,
      apiKey: apiKey !== undefined ? apiKey : null,
    }),
  syncMarket: (force: boolean) =>
    invoke<MarketSyncInfo>("sync_market", { force }),
  fetchLeagues: () => invoke<string[]>("fetch_leagues"),
  testAiConnection: (baseUrl: string, model: string, apiKey?: string) =>
    invoke<string>("test_ai_connection", {
      baseUrl,
      model,
      apiKey: apiKey && apiKey.trim().length > 0 ? apiKey.trim() : null,
    }),
  fetchAiModels: (baseUrl: string, apiKey?: string, currentModel?: string) =>
    invoke<AiModelsResult>("fetch_ai_models", {
      baseUrl,
      apiKey: apiKey && apiKey.trim().length > 0 ? apiKey.trim() : null,
      currentModel: currentModel && currentModel.trim().length > 0 ? currentModel.trim() : null,
    }),
  evaluateRawItem: (rawText: string, showOverlay: boolean) =>
    invoke<CheckResult>("evaluate_raw_item", { rawText, showOverlay }),
  importPob2Build: (input: string) =>
    invoke<BuildContext>("import_pob2_build", { input }),
  clearActiveBuild: () => invoke<void>("clear_active_build"),
  gggOauthConnect: (clientId: string) =>
    invoke<GggCharacterSummary[]>("ggg_oauth_connect", { clientId }),
  gggListCharacters: () =>
    invoke<GggCharacterSummary[]>("ggg_list_characters"),
  gggRefreshCharacter: (characterName: string) =>
    invoke<BuildContext>("ggg_refresh_character", { characterName }),
  searchTradeSimilar: (
    item: ParsedItem,
    selectedMods: string[],
    statusOption?: string,
    thisBaseOnly?: boolean
  ) =>
    invoke<TradeEstimate>("search_trade_similar", {
      item,
      selectedMods,
      statusOption: statusOption ?? null,
      thisBaseOnly: thisBaseOnly ?? false,
    }),
  askAiForItem: (
    item: ParsedItem,
    marketPrice: CachedPrice | null,
    divineToExalted: number | null,
    tradeEstimate: TradeEstimate | null
  ) =>
    invoke<AskAiResult>("ask_ai_for_item", {
      item,
      marketPrice,
      divineToExalted,
      tradeEstimate,
    }),
  getTradeCooldownSecs: () => invoke<number>("get_trade_cooldown_secs"),
  flagEvalItem: (payload: {
    item_name: string;
    base_type: string;
    item_class: string;
    rarity: string;
    locale: string;
    verdict_action: string;
    score: number | null;
    summary: string;
    engine?: string;
    price_info?: string | null;
    trade_url?: string | null;
    breakdown?: string | null;
    raw_clipboard: string;
  }) => invoke<void>("flag_eval_item", { payload }),
  getEvalLogPath: () => invoke<string>("get_eval_log_path"),
  evaluatePassiveText: (input: string, showOverlay: boolean) =>
    invoke<PassiveCheckResult>("evaluate_passive_text", { input, showOverlay }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  hideOverlay: () => invoke<void>("hide_overlay"),
  getLastOverlayEvent: () => invoke<OverlayEvent | null>("get_last_overlay_event"),
  setOverlayPinned: (pinned: boolean) => invoke<void>("set_overlay_pinned", { pinned }),
  openSettings: () => invoke<void>("open_settings"),
  getAppVersion: () => invoke<string>("get_app_version"),
  clearCache: () => invoke<void>("clear_cache"),
  getCraftLog: () => invoke<CraftSessionLog[]>("get_craft_log"),
  clearCraftLog: () => invoke<void>("clear_craft_log"),
  checkForUpdate: () => invoke<UpdateCheckResult>("check_for_update"),
  installUpdate: () => invoke<void>("install_update"),
  onUpdaterProgress: (cb: (p: UpdateProgress) => void): Promise<UnlistenFn> =>
    listen<UpdateProgress>("updater:progress", (ev) => cb(ev.payload)),
  onOverlayEvent: (cb: (payload: OverlayEvent) => void): Promise<UnlistenFn> =>
    listen<OverlayEvent>("overlay:event", (ev) => cb(ev.payload)),
  onOverlayDismiss: (cb: () => void): Promise<UnlistenFn> =>
    listen<void>("overlay:dismiss", () => cb()),
  onOverlayMouseMoved: (cb: () => void): Promise<UnlistenFn> =>
    listen<void>("overlay:mouse-moved", () => cb()),
  onCacheCleared: (cb: () => void): Promise<UnlistenFn> =>
    listen<void>("cache:cleared", () => cb()),
  onCraftLogUpdated: (cb: () => void): Promise<UnlistenFn> =>
    listen<void>("craft-log:updated", () => cb()),
};
