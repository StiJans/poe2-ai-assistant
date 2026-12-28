import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, Download, Globe, RefreshCw, Trash2, X } from "lucide-react";
import { api } from "../lib/tauri";
import { resolveUiLang, translations } from "../i18n";
import type {
  AiModelOption,
  AppSettings,
  BuildContext,
  CheckResult,
  CraftSessionLog,
  GggCharacterSummary,
  MarketSyncInfo,
  UpdateCheckResult,
} from "../types";

const ENABLE_BUILD_FEATURES = false;
const ENABLE_GGG_OAUTH = false;
const ENABLE_TEST_TAB = import.meta.env.DEV;

const PROVIDER_PRESETS: Record<
  string,
  { label: string; baseUrl: string; fast: string; smart: string; models: string[] }
> = {
  gemini: {
    label: "Google Gemini (Free / $0.10 per 1k)",
    baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai",
    fast: "gemini-2.5-flash-lite",
    smart: "gemini-2.5-flash",
    models: ["gemini-2.5-flash-lite", "gemini-2.5-flash"],
  },
  openai: {
    label: "OpenAI (gpt-4o-mini)",
    baseUrl: "https://api.openai.com/v1",
    fast: "gpt-4o-mini",
    smart: "gpt-4o",
    models: ["gpt-4o-mini", "gpt-4.1-mini", "gpt-5-mini", "gpt-4o"],
  },
  openrouter: {
    label: "OpenRouter",
    baseUrl: "https://openrouter.ai/api/v1",
    fast: "google/gemini-2.5-flash-lite",
    smart: "anthropic/claude-sonnet-4.6",
    models: [
      "google/gemini-2.5-flash-lite",
      "openai/gpt-4o-mini",
      "openai/gpt-5-mini",
      "deepseek/deepseek-chat-v3.1",
      "anthropic/claude-haiku-4.5",
      "anthropic/claude-sonnet-4.6",
      "openrouter/auto",
    ],
  },
  deepseek: {
    label: "DeepSeek",
    baseUrl: "https://api.deepseek.com/v1",
    fast: "deepseek-chat",
    smart: "deepseek-reasoner",
    models: ["deepseek-chat", "deepseek-reasoner"],
  },
  ollama: {
    label: "Ollama (Local)",
    baseUrl: "http://localhost:11434/v1",
    fast: "qwen2.5:7b",
    smart: "qwen2.5:14b",
    models: ["qwen2.5:7b", "qwen2.5:14b", "llama3.1:8b"],
  },
  lmstudio: {
    label: "LM Studio (Local)",
    baseUrl: "http://localhost:1234/v1",
    fast: "local-model",
    smart: "local-model",
    models: ["local-model"],
  },
  custom: {
    label: "Custom OpenAI-compatible",
    baseUrl: "https://api.openai.com/v1",
    fast: "gpt-4o-mini",
    smart: "gpt-4o",
    models: ["gpt-4o-mini"],
  },
};

const SAMPLES = {
  enBow: `Item Class: Bows
Rarity: Rare
Bramble Volley
Expert Dualstring Bow
--------
Quality: +20% (augmented)
Physical Damage: 124-236 (augmented)
Elemental Damage: 28-54 (augmented)
Critical Hit Chance: 6.50%
Attacks per Second: 1.45 (augmented)
--------
Requirements:
Level: 78
Dex: 212
--------
Sockets: S S
--------
Item Level: 82
--------
Bow Attacks fire an additional Arrow (implicit)
--------
40% increased Physical Damage (rune)
--------
{ Prefix Modifier "Cruel" (Tier: 2) — Damage, Physical, Attack }
142% increased Physical Damage
{ Prefix Modifier "Flaring" (Tier: 1) — Damage, Physical, Attack }
Adds 24 to 45 Physical Damage
{ Suffix Modifier "of Celebration" (Tier: 1) — Attack, Speed }
21% increased Attack Speed
{ Suffix Modifier "of the Fox" (Tier: 2) — Critical }
+1.50% to Critical Hit Chance`,

  ruAmulet: `Класс предмета: Амулеты
Редкость: Редкий
Символ бури
Звёздный амулет
--------
Дух: 48
--------
Требования:
Уровень: 64
--------
Уровень предмета: 80
--------
+18 ко всем характеристикам (собственное)
--------
+82 к максимуму здоровья
+34% к сопротивлению молнии
+28% к сопротивлению огню
+2 к уровню всех умений чар`,

  trashBoots: `Item Class: Boots
Rarity: Rare
Rotting Treads
Wrapped Sandals
--------
Item Level: 54
--------
+12 to Accuracy Rating
Regenerate 3 Life per second
+14% to Cold Resistance`,

  waystone: `Item Class: Waystones
Rarity: Rare
Doom Corridor
Waystone (Tier 15)
--------
Item Level: 80
--------
-12% maximum Player Resistances
Monsters deal 28% extra Damage as Chaos
Monsters penetrate 15% Elemental Resistances
+180% Waystone Drop Chance`,

  ruCurrency: `Класс предмета: Валюта
Редкость: Валюта
Сфера возвышения
--------
Размер стопки: 14/20
--------
Добавляет редкое свойство к редкому предмету`,

  ruOverroll: `Класс предмета: Кольца
Редкость: Уникальный
Полярный круг
Кольцо с сапфиром
--------
Требуется: Уровень 12
--------
Уровень предмета: 79
--------
{ Собственное свойство — Стихийный, Холод, Сопротивление }
+30(20-30)% к сопротивлению холоду
--------
{ Уникальное свойство — Урон, Стихийный, Холод }
32(20-30)% увеличение урона от холода
{ Уникальное свойство — Мана }
+48(40-60) к максимуму маны
{ Уникальное свойство — Характеристика }
+10(10-15) к силе
--------
Осквернено`,
};

const inputCls =
  "w-full rounded-[4px] border border-[#2f2c33] bg-[#101014] px-3 py-2 text-[13px] text-[#ece7dc] placeholder:text-[#666057] transition focus:border-[#c8a662] focus:outline-none";

const btnSecondaryCls =
  "rounded-[4px] border border-[#35313a] bg-[#1c1b22] px-3.5 py-2 text-[13px] font-medium text-[#e0dbd0] transition hover:border-[#594d3b] hover:bg-[#25232b] disabled:opacity-50";

const btnPrimaryCls =
  "rounded-[4px] border border-[#b5924d] bg-gradient-to-b from-[#dfc07a] to-[#bf9950] px-4 py-2 text-[13px] font-semibold text-[#14110b] shadow-sm transition hover:from-[#ebd08e] hover:to-[#cca55a] disabled:opacity-50";

export function SettingsWindow() {
  const [tab, setTab] = useState<"setup" | "craft" | "build" | "test">("setup");
  const [craftSessions, setCraftSessions] = useState<CraftSessionLog[]>([]);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [hasApiKey, setHasApiKey] = useState(false);
  const [hasGggToken, setHasGggToken] = useState(false);
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [marketMeta, setMarketMeta] = useState<MarketSyncInfo | null>(null);
  const [activeBuild, setActiveBuild] = useState<BuildContext | null>(null);
  const [leagues, setLeagues] = useState<string[]>([]);
  const [savedToast, setSavedToast] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [clearingCache, setClearingCache] = useState(false);
  const [liveModels, setLiveModels] = useState<AiModelOption[]>([]);
  const [loadingModels, setLoadingModels] = useState(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const lastSavedJsonRef = useRef<string | null>(null);
  const savedBadgeTimerRef = useRef<number | null>(null);

  // Build tab state
  const [pobInput, setPobInput] = useState("");
  const [importingBuild, setImportingBuild] = useState(false);
  const [gggChars, setGggChars] = useState<GggCharacterSummary[]>([]);
  const [gggBusy, setGggBusy] = useState(false);

  // Test tab state
  const [rawItem, setRawItem] = useState(SAMPLES.ruAmulet);
  const [testingItem, setTestingItem] = useState(false);
  const [testResult, setTestResult] = useState<CheckResult | null>(null);
  const [passiveTestInput, setPassiveTestInput] = useState("Wildstorm");
  const [testingPassive, setTestingPassive] = useState(false);

  // Auto-updater state
  const [appVersion, setAppVersion] = useState("0.1.1");
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [downloadPct, setDownloadPct] = useState<number | null>(null);

  useEffect(() => {
    void api.getSettings().then((payload) => {
      lastSavedJsonRef.current = JSON.stringify(payload.settings);
      setSettings(payload.settings);
      setHasApiKey(payload.has_api_key);
      setHasGggToken(payload.has_ggg_token);
      setMarketMeta(payload.market_meta);
      setActiveBuild(payload.active_build);
    });
    void api.getAppVersion().then(setAppVersion).catch(() => {});
    void api.getCraftLog().then(setCraftSessions).catch(() => {});
    // Silent non-blocking update check on startup
    void api
      .checkForUpdate()
      .then((res) => {
        if (res.available) setUpdateInfo(res);
      })
      .catch(() => {});

    let disposed = false;
    let unlisten: (() => void) | null = null;
    let unlistenCraftLog: (() => void) | null = null;
    void api
      .onUpdaterProgress((p) => {
        if (!disposed && p.total && p.total > 0) {
          setDownloadPct(Math.min(100, Math.round((p.downloaded / p.total) * 100)));
        }
      })
      .then((fn) => {
        if (disposed) {
          fn();
          return;
        }
        unlisten = fn;
      });
    void api
      .onCraftLogUpdated(() => {
        if (disposed) return;
        void api
          .getCraftLog()
          .then((list) => {
            if (!disposed) setCraftSessions(list);
          })
          .catch(() => {});
      })
      .then((fn) => {
        if (disposed) {
          fn();
          return;
        }
        unlistenCraftLog = fn;
      });
    return () => {
      disposed = true;
      if (unlisten) unlisten();
      if (unlistenCraftLog) unlistenCraftLog();
    };
  }, []);

  const flashSavedBadge = () => {
    setSavedToast(true);
    if (savedBadgeTimerRef.current !== null) {
      window.clearTimeout(savedBadgeTimerRef.current);
    }
    savedBadgeTimerRef.current = window.setTimeout(() => {
      setSavedToast(false);
      savedBadgeTimerRef.current = null;
    }, 1800);
  };

  // Debounced auto-save on settings change
  useEffect(() => {
    if (!settings) return;
    const serialized = JSON.stringify(settings);
    if (lastSavedJsonRef.current === null || serialized === lastSavedJsonRef.current) {
      return;
    }
    const id = window.setTimeout(() => {
      void api
        .saveSettings(settings)
        .then((payload) => {
          lastSavedJsonRef.current = JSON.stringify(payload.settings);
          setHasApiKey(payload.has_api_key);
          setHasGggToken(payload.has_ggg_token);
          setMarketMeta(payload.market_meta);
          flashSavedBadge();
        })
        .catch((e) => setErrorMsg(String(e)));
    }, 450);
    return () => window.clearTimeout(id);
  }, [settings]);

  // Auto-dismiss non-error toasts
  useEffect(() => {
    if (!statusMsg) return;
    const id = window.setTimeout(() => setStatusMsg(null), 3500);
    return () => window.clearTimeout(id);
  }, [statusMsg]);

  // Fetch provider models and replace retired/missing model IDs
  useEffect(() => {
    if (!settings?.ai_enabled) return;
    const preset = settings.ai_provider_preset;
    const canFetchWithoutKey =
      preset === "openrouter" || preset === "ollama" || preset === "lmstudio";
    if (!canFetchWithoutKey && !hasApiKey && !apiKeyInput.trim()) {
      setLiveModels([]);
      return;
    }
    let cancelled = false;
    setLoadingModels(true);
    void api
      .fetchAiModels(settings.ai_base_url, apiKeyInput, settings.fast_model)
      .then((res) => {
        if (cancelled) return;
        setLiveModels(res.models);
        if (!res.current_available && res.models.length > 0) {
          const best =
            res.models.find((m) => m.id !== "openrouter/auto")?.id ?? res.models[0].id;
          setSettings((prev) => (prev ? { ...prev, fast_model: best } : prev));
        }
      })
      .catch(() => {
        if (!cancelled) setLiveModels([]);
      })
      .finally(() => {
        if (!cancelled) setLoadingModels(false);
      });
    return () => {
      cancelled = true;
    };
  }, [settings?.ai_enabled, settings?.ai_provider_preset, settings?.ai_base_url, hasApiKey]);

  if (!settings) {
    return (
      <div className="flex h-full items-center justify-center bg-[#0d0d10] text-sm text-[#9c958a]">
        Loading...
      </div>
    );
  }

  const lang = resolveUiLang(settings.ui_language);
  const t = translations[lang];

  const persistApiKeyIfTyped = async () => {
    if (!apiKeyInput.trim()) return;
    setErrorMsg(null);
    try {
      const payload = await api.saveSettings(settings, apiKeyInput);
      lastSavedJsonRef.current = JSON.stringify(payload.settings);
      setSettings(payload.settings);
      setHasApiKey(payload.has_api_key);
      setApiKeyInput("");
      flashSavedBadge();
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  const handleSyncMarket = async () => {
    setSyncing(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      await api.saveSettings(settings);
      const info = await api.syncMarket(true);
      setMarketMeta(info);
      setStatusMsg(
        `${info.item_count} items · ${info.source} (1 Div = ${info.divine_to_exalted.toFixed(1)} Ex)`
      );
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setSyncing(false);
    }
  };

  const handleClearCache = async () => {
    if (clearingCache) return;
    setClearingCache(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      await api.clearCache();
      setMarketMeta(null);
      setCraftSessions([]);
      setStatusMsg(t.cacheCleared);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setClearingCache(false);
    }
  };

  const handleFetchLeagues = async () => {
    setErrorMsg(null);
    try {
      const list = await api.fetchLeagues();
      setLeagues(list);
      if (list.length > 0 && !list.includes(settings.league)) {
        setSettings({ ...settings, league: list[0] });
      }
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  const handleRefreshModels = async () => {
    setLoadingModels(true);
    setErrorMsg(null);
    try {
      const res = await api.fetchAiModels(
        settings.ai_base_url,
        apiKeyInput,
        settings.fast_model
      );
      setLiveModels(res.models);
      if (!res.current_available && res.models.length > 0) {
        const best =
          res.models.find((m) => m.id !== "openrouter/auto")?.id ?? res.models[0].id;
        setSettings((prev) => (prev ? { ...prev, fast_model: best } : prev));
        setStatusMsg(
          lang === "ru"
            ? `Модель обновлена на актуальную: ${best}`
            : `Updated retired model to: ${best}`
        );
      } else {
        setStatusMsg(
          lang === "ru"
            ? `Загружено моделей: ${res.models.length}`
            : `Loaded ${res.models.length} models`
        );
      }
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setLoadingModels(false);
    }
  };

  const handleTestAi = async () => {
    setErrorMsg(null);
    setStatusMsg(t.testing);
    try {
      const msg = await api.testAiConnection(
        settings.ai_base_url,
        settings.fast_model,
        apiKeyInput
      );
      // Persist AI mode, model, and API key immediately once connection succeeds
      const payload = await api.saveSettings(
        settings,
        apiKeyInput.trim().length > 0 ? apiKeyInput : undefined
      );
      lastSavedJsonRef.current = JSON.stringify(payload.settings);
      setSettings(payload.settings);
      setHasApiKey(payload.has_api_key);
      setApiKeyInput("");
      flashSavedBadge();
      setStatusMsg(msg);
    } catch (e) {
      setStatusMsg(null);
      setErrorMsg(String(e));
    }
  };

  const handleImportPob = async () => {
    setImportingBuild(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const b = await api.importPob2Build(pobInput);
      setActiveBuild(b);
      setPobInput("");
      setStatusMsg(`Imported: ${b.name}`);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setImportingBuild(false);
    }
  };

  const handleClearBuild = async () => {
    await api.clearActiveBuild();
    setActiveBuild(null);
  };

  const handleGggConnect = async () => {
    setGggBusy(true);
    setErrorMsg(null);
    try {
      const chars = await api.gggOauthConnect(settings.ggg_client_id);
      setHasGggToken(true);
      setGggChars(chars);
      if (chars.length > 0 && !settings.ggg_character_name) {
        setSettings({ ...settings, ggg_character_name: chars[0].name });
      }
      setStatusMsg(`GGG OAuth connected (${chars.length} characters)`);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setGggBusy(false);
    }
  };

  const handleGggList = async () => {
    setGggBusy(true);
    setErrorMsg(null);
    try {
      const chars = await api.gggListCharacters();
      setGggChars(chars);
      if (chars.length > 0 && !settings.ggg_character_name) {
        setSettings({ ...settings, ggg_character_name: chars[0].name });
      }
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setGggBusy(false);
    }
  };

  const handleGggRefresh = async () => {
    setGggBusy(true);
    setErrorMsg(null);
    try {
      const b = await api.gggRefreshCharacter(settings.ggg_character_name);
      setActiveBuild(b);
      setStatusMsg(`Updated from GGG: ${b.name}`);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setGggBusy(false);
    }
  };

  const handleEvaluate = async (showOverlay: boolean) => {
    setTestingItem(true);
    setErrorMsg(null);
    try {
      await api.saveSettings(
        settings,
        apiKeyInput.trim().length > 0 ? apiKeyInput : undefined
      );
      const res = await api.evaluateRawItem(rawItem, showOverlay);
      setTestResult(res);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setTestingItem(false);
    }
  };

  const handleEvaluatePassive = async () => {
    setTestingPassive(true);
    setErrorMsg(null);
    try {
      await api.saveSettings(
        settings,
        apiKeyInput.trim().length > 0 ? apiKeyInput : undefined
      );
      await api.evaluatePassiveText(passiveTestInput, true);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setTestingPassive(false);
    }
  };

  const handleCheckUpdate = async () => {
    setCheckingUpdate(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const res = await api.checkForUpdate();
      setUpdateInfo(res);
      if (!res.configured) {
        setStatusMsg(t.updateNotConfigured);
      } else if (!res.available) {
        setStatusMsg(`${t.upToDate} (v${res.current_version})`);
      }
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleInstallUpdate = async () => {
    setInstallingUpdate(true);
    setDownloadPct(0);
    setErrorMsg(null);
    try {
      await api.installUpdate();
    } catch (e) {
      setErrorMsg(String(e));
      setInstallingUpdate(false);
      setDownloadPct(null);
    }
  };

  const visibleTabs: Array<"setup" | "craft" | "build" | "test"> = ["setup", "craft"];
  if (ENABLE_BUILD_FEATURES) visibleTabs.push("build");
  if (ENABLE_TEST_TAB) visibleTabs.push("test");

  return (
    <div
      className="flex h-full flex-col bg-[#0d0d10] text-[#ece7dc]"
      onContextMenu={(e) => {
        const tag = (e.target as HTMLElement).tagName;
        if (tag !== "INPUT" && tag !== "TEXTAREA") {
          e.preventDefault();
        }
      }}
    >
      {/* Header */}
      <header className="poe-header-glow flex items-center justify-between border-b border-[#2b272f] px-6 py-3">
        <div className="flex items-center gap-5">
          <div className="flex items-center gap-2.5">
            <span className="h-3 w-3 rotate-45 border border-[#e9c983] bg-[#b58d3e]" />
            <span className="text-[15px] font-bold tracking-wide text-[#e9c983]">
              {t.appTitle}
            </span>
            <span className="rounded bg-[#1b1920] px-1.5 py-0.5 font-mono text-[11px] text-[#8f887d]">
              v{appVersion}
            </span>
          </div>

          {visibleTabs.length > 1 && (
            <nav className="flex items-center gap-1">
              {visibleTabs.map((key) => {
                const label =
                  key === "setup"
                    ? t.tabSetup
                    : key === "craft"
                      ? t.tabCraft
                      : key === "build"
                        ? t.tabBuild
                        : t.tabTest;
                return (
                  <button
                    key={key}
                    onClick={() => {
                      setTab(key);
                      if (key === "craft") {
                        void api.getCraftLog().then(setCraftSessions).catch(() => {});
                      }
                    }}
                    className={`rounded-[4px] px-3 py-1.5 text-[13px] font-medium transition ${
                      tab === key
                        ? "bg-[#242129] text-[#f2ece1] shadow-inner"
                        : "text-[#9c958a] hover:bg-[#1b1920] hover:text-[#e6e1d6]"
                    }`}
                  >
                    {label}
                    {key === "craft" && craftSessions.length > 0 && (
                      <span className="ml-1.5 rounded-full bg-[#382d1b] px-1.5 py-[1px] font-mono text-[10.5px] font-semibold text-[#f0d084]">
                        {craftSessions.length}
                      </span>
                    )}
                    {key === "build" && activeBuild && (
                      <span className="ml-1.5 inline-block h-1.5 w-1.5 rounded-full bg-[#63d491] align-middle" />
                    )}
                  </button>
                );
              })}
            </nav>
          )}
        </div>

        <div className="flex items-center gap-2.5">
          <span
            className={`flex items-center gap-1 text-xs font-medium text-[#6ce09b] transition-opacity duration-200 ${
              savedToast ? "opacity-100" : "opacity-0 pointer-events-none"
            }`}
          >
            <Check className="h-3.5 w-3.5" />
            {t.saved}
          </span>

          <DarkSelect
            value={settings.ui_language}
            onChange={(val) => setSettings({ ...settings, ui_language: val })}
            options={[
              { value: "auto", label: t.autoDetect, shortLabel: t.autoDetect },
              { value: "en", label: "English", shortLabel: "EN" },
              { value: "ru", label: "Русский", shortLabel: "RU" },
            ]}
            icon={<Globe className="h-3.5 w-3.5 shrink-0 text-[#8f887d]" />}
            align="right"
            compact
            title={t.uiLanguage}
          />
        </div>
      </header>

      {/* Update Available Banner */}
      {updateInfo?.available && updateInfo.version && (
        <div className="flex items-center justify-between gap-3 border-b border-[#594a34] bg-[#211b10] px-6 py-2.5 text-[13px]">
          <div className="flex items-center gap-2.5 text-[#f0d084]">
            <Download className="h-4 w-4 shrink-0" />
            <span className="font-semibold">
              {t.updateAvailable}: v{updateInfo.version}
            </span>
            <button
              type="button"
              onClick={() =>
                void api.openUrl(
                  `https://github.com/StiJans/poe2-ai-assistant/releases/tag/v${updateInfo.version}`
                )
              }
              className="text-xs text-[#c7beae] underline decoration-[#5a4e38] underline-offset-2 transition hover:text-[#f0d084]"
            >
              {lang === "ru" ? "Что нового" : "Changelog"}
            </button>
          </div>
          <button
            onClick={() => void handleInstallUpdate()}
            disabled={installingUpdate}
            className={btnPrimaryCls}
          >
            {installingUpdate
              ? downloadPct !== null
                ? `${t.downloadingUpdate} ${downloadPct}%`
                : t.downloadingUpdate
              : t.installRestart}
          </button>
        </div>
      )}

      {/* Floating Toast (no layout shift) */}
      {(errorMsg || statusMsg) && (
        <div
          className={`fixed bottom-4 right-5 z-50 flex max-w-md items-start gap-2.5 rounded-[5px] border px-3.5 py-2.5 text-[13px] shadow-[0_12px_32px_rgba(0,0,0,0.8)] ${
            errorMsg
              ? "border-[#7a363c] bg-[#1e1012]/98 text-[#f29191]"
              : "border-[#2e5e43] bg-[#102016]/98 text-[#7ce0a5]"
          }`}
        >
          <span className="leading-snug">{errorMsg ?? statusMsg}</span>
          <button
            type="button"
            onClick={() => {
              setErrorMsg(null);
              setStatusMsg(null);
            }}
            className="shrink-0 rounded p-0.5 text-[#9c958a] transition hover:bg-white/10 hover:text-[#ece7dc]"
            aria-label="Close"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* Body */}
      <main className="flex-1 overflow-y-auto px-6 py-5 space-y-5">
        {tab === "setup" && (
          <>
            {/* Mode Switch */}
            <section className="rounded-[5px] border border-[#2a2730] bg-[#151419] p-4 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <span className="text-xs font-bold uppercase tracking-wider text-[#a7a095]">
                  {t.modeTitle}
                </span>
                <div className="flex rounded-[4px] border border-[#332f38] bg-[#0e0e12] p-0.5 text-[13px]">
                  <button
                    type="button"
                    onClick={() => setSettings({ ...settings, ai_enabled: false })}
                    className={`rounded-[3px] px-4 py-1.5 font-medium transition ${
                      !settings.ai_enabled
                        ? "bg-[#223d2d] text-[#7be3a6]"
                        : "text-[#9c958a] hover:text-[#ece7dc]"
                    }`}
                  >
                    {t.modeFreeTitle}
                  </button>
                  <button
                    type="button"
                    onClick={() => setSettings({ ...settings, ai_enabled: true })}
                    className={`rounded-[3px] px-4 py-1.5 font-medium transition ${
                      settings.ai_enabled
                        ? "bg-[#382d1b] text-[#f0d084]"
                        : "text-[#9c958a] hover:text-[#ece7dc]"
                    }`}
                  >
                    {t.modeAiTitle}
                  </button>
                </div>
              </div>
              <p className="text-[13px] leading-relaxed text-[#a7a095]">
                {settings.ai_enabled ? t.modeAiDesc : t.modeFreeDesc}
              </p>

              {settings.ai_enabled && (
                <div className="border-t border-[#26232c] pt-3.5 space-y-3.5">
                  <div className="grid grid-cols-2 gap-3.5">
                    <Field label={t.providerPreset}>
                      <DarkSelect
                        value={settings.ai_provider_preset}
                        onChange={(key) => {
                          const p = PROVIDER_PRESETS[key];
                          setSettings({
                            ...settings,
                            ai_provider_preset: key,
                            ai_base_url: p.baseUrl,
                            fast_model: p.fast,
                            smart_model: p.smart,
                          });
                        }}
                        options={Object.entries(PROVIDER_PRESETS).map(([k, v]) => ({
                          value: k,
                          label: v.label,
                        }))}
                      />
                    </Field>

                    <Field label={t.fastModel}>
                      <ModelPicker
                        value={settings.fast_model}
                        onChange={(val) => setSettings({ ...settings, fast_model: val })}
                        options={
                          liveModels.length > 0
                            ? liveModels
                            : (PROVIDER_PRESETS[settings.ai_provider_preset]?.models ?? []).map(
                                (id) => ({ id, hint: "" })
                              )
                        }
                        loading={loadingModels}
                        onRefresh={() => void handleRefreshModels()}
                        lang={lang}
                      />
                    </Field>
                  </div>

                  <Field label={t.apiKey} hint={hasApiKey ? t.apiKeyStored : undefined}>
                    <div className="flex items-center gap-2.5">
                      <input
                        type="password"
                        value={apiKeyInput}
                        onChange={(e) => setApiKeyInput(e.target.value)}
                        onBlur={() => void persistApiKeyIfTyped()}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") {
                            e.preventDefault();
                            void persistApiKeyIfTyped();
                          }
                        }}
                        placeholder={hasApiKey ? "••••••••••••••••" : t.apiKeyPlaceholder}
                        className={`${inputCls} min-w-0 flex-1 font-mono`}
                      />
                      <button onClick={handleTestAi} className={`${btnSecondaryCls} shrink-0`}>
                        {t.testConnection}
                      </button>
                    </div>
                  </Field>

                  <div className="space-y-2">
                    <label className="flex cursor-pointer items-center gap-2.5 text-[13px] text-[#cfc8bc]">
                      <input
                        type="checkbox"
                        checked={settings.ai_auto_evaluate}
                        onChange={(e) =>
                          setSettings({ ...settings, ai_auto_evaluate: e.target.checked })
                        }
                        className="h-4 w-4 accent-[#d4b06a]"
                      />
                      {t.aiAutoEvaluate}
                    </label>
                    {settings.ai_auto_evaluate && (
                      <label className="flex cursor-pointer items-center gap-2.5 text-[13px] text-[#cfc8bc]">
                        <input
                          type="checkbox"
                          checked={settings.ai_skip_priced_items}
                          onChange={(e) =>
                            setSettings({ ...settings, ai_skip_priced_items: e.target.checked })
                          }
                          className="h-4 w-4 accent-[#d4b06a]"
                        />
                        {t.aiSkipPriced}
                      </label>
                    )}
                  </div>

                  <details className="group border-t border-[#232028] pt-2.5">
                    <summary className="flex cursor-pointer items-center gap-1.5 text-xs font-medium text-[#948d82] hover:text-[#e6e1d6]">
                      <ChevronDown className="h-4 w-4 transition group-open:rotate-180" />
                      {t.advancedAiOptions}
                    </summary>
                    <div className="mt-3">
                      <Field label={t.baseUrl}>
                        <input
                          value={settings.ai_base_url}
                          onChange={(e) =>
                            setSettings({ ...settings, ai_base_url: e.target.value })
                          }
                          className={`${inputCls} font-mono text-xs`}
                        />
                      </Field>
                    </div>
                  </details>
                </div>
              )}
            </section>

            {/* Game, Hotkey & Economy */}
            <section className="rounded-[5px] border border-[#2a2730] bg-[#151419] p-4 space-y-4">
              <div className="text-xs font-bold uppercase tracking-wider text-[#a7a095]">
                {t.gameSection}
              </div>

              <div className={`grid gap-3.5 ${ENABLE_BUILD_FEATURES ? "grid-cols-4" : "grid-cols-3"}`}>
                <Field label={t.hotkey}>
                  <input
                    value={settings.hotkey}
                    onChange={(e) => setSettings({ ...settings, hotkey: e.target.value })}
                    className={`${inputCls} font-mono font-semibold text-[#f0d084]`}
                  />
                </Field>
                {ENABLE_BUILD_FEATURES && (
                  <Field label={t.passiveHotkey}>
                    <input
                      value={settings.passive_hotkey}
                      onChange={(e) => setSettings({ ...settings, passive_hotkey: e.target.value })}
                      className={`${inputCls} font-mono font-semibold text-[#89b9e6]`}
                    />
                  </Field>
                )}
                <Field label={t.minThreshold}>
                  <input
                    type="number"
                    min={0}
                    step={1}
                    value={settings.min_value_exalted}
                    onChange={(e) =>
                      setSettings({
                        ...settings,
                        min_value_exalted: Math.max(0, Number(e.target.value) || 0),
                      })
                    }
                    className={inputCls}
                  />
                </Field>
                <Field label={t.autoHide}>
                  <input
                    type="number"
                    min={0}
                    max={120}
                    value={settings.auto_hide_seconds}
                    onChange={(e) =>
                      setSettings({
                        ...settings,
                        auto_hide_seconds: Math.max(0, Number(e.target.value) || 0),
                      })
                    }
                    className={inputCls}
                  />
                </Field>
              </div>

              <div className="flex items-end gap-2.5">
                <div className="flex-1">
                  <Field label={t.league}>
                    {leagues.length > 0 ? (
                      <DarkSelect
                        value={settings.league}
                        onChange={(val) => setSettings({ ...settings, league: val })}
                        options={leagues.map((l) => ({ value: l, label: l }))}
                      />
                    ) : (
                      <input
                        value={settings.league}
                        onChange={(e) => setSettings({ ...settings, league: e.target.value })}
                        className={inputCls}
                      />
                    )}
                  </Field>
                </div>
                <button onClick={handleFetchLeagues} className={btnSecondaryCls}>
                  {t.refreshLeagues}
                </button>
                <button
                  onClick={handleSyncMarket}
                  disabled={syncing}
                  className={`${btnSecondaryCls} flex items-center gap-2 border-[#594a34] text-[#f0d084]`}
                >
                  <RefreshCw className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`} />
                  {syncing ? t.syncing : t.syncPrices}
                </button>
              </div>

              <div className="text-xs text-[#8f887d]">
                {t.marketCache}:{" "}
                {marketMeta ? (
                  <span className="font-medium text-[#e0dbd0]">
                    {marketMeta.item_count} · {marketMeta.source} · 1 Div ≈{" "}
                    {marketMeta.divine_to_exalted.toFixed(1)} Ex
                  </span>
                ) : (
                  <span>{t.noCache}</span>
                )}
              </div>

              <details className="group border-t border-[#232028] pt-3">
                <summary className="flex cursor-pointer items-center gap-1.5 text-xs font-medium text-[#948d82] hover:text-[#e6e1d6]">
                  <ChevronDown className="h-4 w-4 transition group-open:rotate-180" />
                  {t.advancedOptions}
                </summary>
                <div className="mt-3 space-y-2.5">
                  <ToggleRow
                    checked={settings.one_click_copy}
                    onChange={(v) => setSettings({ ...settings, one_click_copy: v })}
                    title={t.oneClickCopy}
                    desc={t.oneClickDesc}
                  />
                  <ToggleRow
                    checked={settings.advanced_mod_copy}
                    onChange={(v) => setSettings({ ...settings, advanced_mod_copy: v })}
                    title={t.advancedCopy}
                    desc={t.advancedCopyDesc}
                  />
                  <ToggleRow
                    checked={settings.only_when_poe2_focused}
                    onChange={(v) => setSettings({ ...settings, only_when_poe2_focused: v })}
                    title={t.onlyPoe2Focus}
                  />
                  <ToggleRow
                    checked={settings.send_anomaly_reports}
                    onChange={(v) => setSettings({ ...settings, send_anomaly_reports: v })}
                    title={t.sendAnomalyReports}
                    desc={t.sendAnomalyReportsDesc}
                  />
                  <div className="flex items-center justify-between gap-3 border-t border-[#232028] pt-3">
                    <div className="min-w-0">
                      <div className="text-[12.5px] font-medium text-[#b8b1a5]">
                        {t.clearCache}
                      </div>
                      <div className="text-[11.5px] leading-snug text-[#787268]">
                        {t.clearCacheDesc}
                      </div>
                    </div>
                    <button
                      type="button"
                      disabled={clearingCache}
                      onClick={() => void handleClearCache()}
                      className="inline-flex shrink-0 items-center gap-1.5 rounded-[4px] border border-[#34303b] bg-[#1a1920] px-2.5 py-1.5 text-xs font-medium text-[#b8b1a5] transition hover:border-[#633c3c] hover:bg-[#24191b] hover:text-[#f0a8a8] disabled:opacity-50"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                      {clearingCache ? t.clearingCache : t.clearCache}
                    </button>
                  </div>
                  {ENABLE_BUILD_FEATURES && (
                    <>
                      <ToggleRow
                        checked={settings.ocr_vision_fallback}
                        onChange={(v) => setSettings({ ...settings, ocr_vision_fallback: v })}
                        title={t.ocrVisionFallback}
                      />
                      <div className="grid grid-cols-2 gap-3 pt-1">
                        <Field label={t.treeJsonPath}>
                          <input
                            value={settings.tree_json_path}
                            onChange={(e) =>
                              setSettings({ ...settings, tree_json_path: e.target.value })
                            }
                            placeholder="C:\...\tree.json"
                            className={`${inputCls} font-mono text-xs`}
                          />
                        </Field>
                        <Field label={t.pob2Path}>
                          <input
                            value={settings.pob2_install_path}
                            onChange={(e) =>
                              setSettings({ ...settings, pob2_install_path: e.target.value })
                            }
                            placeholder="C:\...\PathOfBuilding-PoE2\src"
                            className={`${inputCls} font-mono text-xs`}
                          />
                        </Field>
                      </div>
                    </>
                  )}
                </div>
              </details>
            </section>
          </>
        )}

        {tab === "craft" && (
          <section className="rounded-[5px] border border-[#2a2730] bg-[#151419] p-4 space-y-3.5">
            <div className="flex items-center justify-between gap-3">
              <div>
                <div className="text-xs font-bold uppercase tracking-wider text-[#a7a095]">
                  {t.craftLogTitle}
                </div>
                <p className="mt-1 text-[12.5px] leading-relaxed text-[#8f887d]">
                  {t.craftLogHint}
                </p>
              </div>
              {craftSessions.length > 0 && (
                <button
                  type="button"
                  onClick={() => {
                    void api
                      .clearCraftLog()
                      .then(() => setCraftSessions([]))
                      .catch((e) => setErrorMsg(String(e)));
                  }}
                  className="inline-flex shrink-0 items-center gap-1.5 rounded-[4px] border border-[#34303b] bg-[#1a1920] px-2.5 py-1.5 text-xs font-medium text-[#b8b1a5] transition hover:border-[#633c3c] hover:bg-[#24191b] hover:text-[#f0a8a8]"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  {t.craftLogClear}
                </button>
              )}
            </div>

            {craftSessions.length === 0 ? (
              <div className="rounded-[4px] border border-dashed border-[#2b2833] bg-[#111016] px-4 py-8 text-center text-[13px] text-[#7c766d]">
                {t.craftLogEmpty}
              </div>
            ) : (
              <div className="space-y-3">
                {craftSessions.map((sess) => {
                  const ageMins = Math.max(
                    0,
                    Math.floor((Date.now() / 1000 - sess.updated_at) / 60)
                  );
                  const ageStr =
                    ageMins < 1
                      ? lang === "ru"
                        ? "только что"
                        : "just now"
                      : lang === "ru"
                        ? `${ageMins}м назад`
                        : `${ageMins}m ago`;
                  const gradeCls =
                    sess.current_grade === "S"
                      ? "border-[#b58d3e] bg-[#2a2112] text-[#f0d084]"
                      : sess.current_grade === "A"
                        ? "border-[#2f6647] bg-[#13261b] text-[#78e0a1]"
                        : sess.current_grade === "B"
                          ? "border-[#315070] bg-[#13202e] text-[#8bc2f5]"
                          : sess.current_grade === "C"
                            ? "border-[#3c3947] bg-[#1b1a22] text-[#c7c0b4]"
                            : "border-[#543236] bg-[#211315] text-[#f08b8b]";
                  return (
                    <div
                      key={sess.id}
                      className="rounded-[4px] border border-[#2a2733] bg-[#111016] p-3 space-y-2"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <div className="min-w-0">
                          <div className="truncate text-[13.5px] font-semibold text-[#f0d084]">
                            {sess.item_name}
                          </div>
                          <div className="text-[11.5px] text-[#8f887d]">
                            {sess.base_type}
                            {sess.item_level ? ` · ilvl ${sess.item_level}` : ""} · {ageStr}
                          </div>
                        </div>
                        <div className="flex shrink-0 items-center gap-2">
                          <span
                            className={`rounded border px-2 py-0.5 font-mono text-xs font-bold ${gradeCls}`}
                          >
                            {sess.current_grade} · {sess.current_score}/100
                          </span>
                        </div>
                      </div>

                      <div className="relative border-t border-[#211e28] pt-2.5">
                        {sess.steps.length > 0 && (
                          <div className="relative flex items-center gap-2.5 pb-2">
                            <div className="relative flex w-6 shrink-0 justify-center">
                              <span className="absolute top-3 bottom-[-14px] left-1/2 w-[1.5px] -translate-x-1/2 bg-[#2c2836]" />
                              <span className="relative z-10 flex h-2.5 w-2.5 items-center justify-center rounded-full border border-[#5b5469] bg-[#18161f]">
                                <span className="h-1 w-1 rounded-full bg-[#a8a0b5]" />
                              </span>
                            </div>
                            <div className="flex min-w-0 flex-1 items-center justify-between text-[11px] text-[#8f887d]">
                              <span>{lang === "ru" ? "Исходный предмет" : "Initial item"}</span>
                              <span className="font-mono text-[#aba498]">
                                {lang === "ru"
                                  ? `Старт ${sess.steps[0].prev_score}/100`
                                  : `Start ${sess.steps[0].prev_score}/100`}
                              </span>
                            </div>
                          </div>
                        )}
                        {sess.steps.map((st, stIdx) => {
                          const isLast = stIdx === sess.steps.length - 1;
                          const dStr =
                            st.score_delta > 0
                              ? `+${st.score_delta}`
                              : st.score_delta < 0
                                ? `${st.score_delta}`
                                : "0";
                          const badgeCls =
                            st.outcome === "win"
                              ? "border-[#2e6346] bg-[#12261b] text-[#83ebad]"
                              : st.outcome === "miss"
                                ? "border-[#6b3036] bg-[#241214] text-[#f29b9b]"
                                : "border-[#3c3947] bg-[#191820] text-[#cfc9be]";
                          const railCls =
                            st.outcome === "win"
                              ? "bg-[#2a543d]"
                              : st.outcome === "miss"
                                ? "bg-[#4f262b]"
                                : "bg-[#2e2a38]";
                          const slotsStr =
                            st.open_prefixes !== null && st.open_suffixes !== null
                              ? `${st.open_prefixes}P/${st.open_suffixes}S`
                              : null;
                          const orbLabel =
                            lang === "ru"
                              ? st.orb_name_ru || "Крафт"
                              : st.orb_name_en || "Craft";
                          const factors = st.added_factors ?? [];
                          const factorLabels = new Set(factors.map((f) => f.label));
                          const fallbackAdded = st.added_mods.filter((m) => !factorLabels.has(m));
                          const stepCaption = (lang === "ru" ? st.summary_ru : st.summary_en)
                            .replace(/^(?:Score|Оценка)\s+\d+\s*->\s*\d+\s*\([^)]*\)\s*·\s*/i, "")
                            .replace(/\s*·?\s*(?:Score|Оценка)\s+\d+\s*->\s*\d+(?:\s*\([^)]*\))?\s*$/i, "")
                            .trim();
                          const fmtBound = (n: number, isAvg?: boolean) =>
                            `${isAvg ? "~" : ""}${Number.isInteger(n) ? n : Math.round(n * 10) / 10}`;
                          return (
                            <div
                              key={`${st.step_num}-${stIdx}`}
                              className={`relative flex items-stretch gap-2.5 ${isLast ? "" : "pb-2"}`}
                            >
                              <div className="relative flex w-6 shrink-0 flex-col items-center">
                                {!isLast && (
                                  <span
                                    className={`absolute top-6 bottom-[-10px] left-1/2 w-[1.5px] -translate-x-1/2 ${railCls}`}
                                  />
                                )}
                                {st.orb_icon_url ? (
                                  <img
                                    src={st.orb_icon_url}
                                    alt={orbLabel}
                                    width={22}
                                    height={22}
                                    onError={(e) => {
                                      e.currentTarget.style.display = "none";
                                    }}
                                    className="relative z-10 h-[22px] w-[22px] shrink-0 rounded-[4px] border border-[#3a3327] bg-[#1a1814] p-0.5 object-contain"
                                  />
                                ) : (
                                  <span className="relative z-10 flex h-[22px] w-[22px] shrink-0 items-center justify-center rounded-[4px] border border-[#3a3327] bg-[#1f1c16] font-mono text-[10px] font-bold text-[#e9c983]">
                                    {(st.orb_id || "E").slice(0, 1).toUpperCase()}
                                  </span>
                                )}
                              </div>
                              <div className="min-w-0 flex-1 space-y-1 rounded-[3px] border border-[#24212c] bg-[#16151c] px-2.5 py-2 text-[12px]">
                                <div className="flex flex-wrap items-center gap-1.5">
                                  <span className="font-mono text-[10.5px] text-[#787268]">
                                    #{st.step_num}
                                  </span>
                                  <span className="font-semibold text-[#f0dfba]">{orbLabel}</span>
                                  <span
                                    className={`rounded border px-1.5 py-[1px] font-mono text-[10.5px] font-semibold ${badgeCls}`}
                                  >
                                    {dStr}
                                  </span>
                                  <span className="font-mono text-[10.5px] text-[#9c958a]">
                                    → {st.cur_score}
                                  </span>
                                  {slotsStr && (
                                    <span className="rounded bg-[#1e1c26] px-1.5 py-[0.5px] font-mono text-[10px] text-[#9c958a]">
                                      {slotsStr}
                                    </span>
                                  )}
                                  {stepCaption && (
                                    <span className="text-[#c9c3b8]">{stepCaption}</span>
                                  )}
                                </div>
                                {(factors.length > 0 || fallbackAdded.length > 0) && (
                                  <div className="space-y-0.5">
                                    {factors.map((f, fIdx) => (
                                      <div
                                        key={fIdx}
                                        title={f.label}
                                        className="flex items-center justify-between gap-2 text-[11.5px] text-[#d4cec3]"
                                      >
                                        <span className="truncate">
                                          {f.tier !== null && (
                                            <span className="mr-1.5 rounded border border-[#3c3645] bg-[#1e1b26] px-1 py-[0.5px] font-mono text-[10px] text-[#cfc5e8]">
                                              {f.affix_kind === "prefix"
                                                ? "P "
                                                : f.affix_kind === "suffix"
                                                  ? "S "
                                                  : ""}
                                              T{f.tier}
                                            </span>
                                          )}
                                          {f.label}
                                        </span>
                                        {f.roll_pct != null && (
                                          <span className="shrink-0 font-mono text-[10.5px] text-[#9c958a]">
                                            {f.min_value != null && f.max_value != null
                                              ? `${fmtBound(f.min_value, f.is_avg_bounds)}..${fmtBound(f.max_value, f.is_avg_bounds)} (${f.roll_pct}%)`
                                              : `${f.roll_pct}%`}
                                          </span>
                                        )}
                                      </div>
                                    ))}
                                    {fallbackAdded.length > 0 && (
                                      <div className="text-[11.5px] text-[#9be8ba]">
                                        {fallbackAdded
                                          .map((m) => (m.startsWith("+") ? m : `+ ${m}`))
                                          .join(" · ")}
                                      </div>
                                    )}
                                  </div>
                                )}
                                {st.removed_mods.length > 0 && (
                                  <div className="text-[11.5px] text-[#e38b8b] line-through opacity-85">
                                    {st.removed_mods.join(" · ")}
                                  </div>
                                )}
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        )}

        {ENABLE_BUILD_FEATURES && tab === "build" && (
          <>
            {/* Active Build Summary */}
            <section className="rounded-[5px] border border-[#2a2730] bg-[#151419] p-4 space-y-3">
              <div className="flex items-center justify-between">
                <span className="text-xs font-bold uppercase tracking-wider text-[#a7a095]">
                  {t.buildTitle}
                </span>
                {activeBuild && (
                  <button
                    onClick={() => void handleClearBuild()}
                    className="text-xs text-[#a7a095] hover:text-[#f08b8b]"
                  >
                    {t.clearBuild}
                  </button>
                )}
              </div>

              {activeBuild ? (
                <div className="space-y-3">
                  <div className="flex flex-wrap items-baseline justify-between gap-2">
                    <div>
                      <div className="text-base font-bold text-[#f0d084]">
                        {activeBuild.name}
                      </div>
                      <div className="text-xs text-[#9c958a]">
                        Lv {activeBuild.level} · {activeBuild.ascendancy || activeBuild.class_name}{" "}
                        · {activeBuild.source.toUpperCase()} · {t.passivesCount}:{" "}
                        {activeBuild.passive_node_ids.length}
                      </div>
                    </div>
                    {activeBuild.dps && (
                      <div className="text-right">
                        <div className="text-sm font-bold text-[#ece7dc]">
                          {Math.round(activeBuild.dps).toLocaleString()} DPS
                        </div>
                        {activeBuild.ehp && (
                          <div className="text-xs text-[#8f887d]">
                            {Math.round(activeBuild.ehp).toLocaleString()} EHP
                          </div>
                        )}
                      </div>
                    )}
                  </div>

                  {/* Resistances & Core Stats Grid */}
                  <div className="grid grid-cols-4 gap-2 text-xs">
                    <ResPill label="Fire" val={activeBuild.fire_res} cap={75} />
                    <ResPill label="Cold" val={activeBuild.cold_res} cap={75} />
                    <ResPill label="Light" val={activeBuild.lightning_res} cap={75} />
                    <ResPill label="Chaos" val={activeBuild.chaos_res} cap={50} />
                  </div>

                  <div className="flex flex-wrap gap-x-5 gap-y-1 text-xs text-[#b5afa5]">
                    {activeBuild.life !== null && <span>Life: {activeBuild.life}</span>}
                    {activeBuild.energy_shield !== null && activeBuild.energy_shield > 0 && (
                      <span>ES: {activeBuild.energy_shield}</span>
                    )}
                    {activeBuild.spirit !== null && activeBuild.spirit > 0 && (
                      <span>Spirit: {activeBuild.spirit}</span>
                    )}
                    {(activeBuild.strength > 0 ||
                      activeBuild.dexterity > 0 ||
                      activeBuild.intelligence > 0) && (
                      <span>
                        Str {activeBuild.strength} / Dex {activeBuild.dexterity} / Int{" "}
                        {activeBuild.intelligence}
                      </span>
                    )}
                  </div>
                </div>
              ) : (
                <p className="text-[13px] text-[#8f887d]">{t.buildNone}</p>
              )}
            </section>

            {/* PoB2 Importer */}
            <section className="rounded-[5px] border border-[#2a2730] bg-[#151419] p-4 space-y-3">
              <div className="text-xs font-bold uppercase tracking-wider text-[#a7a095]">
                {t.pobImportTitle}
              </div>
              <textarea
                rows={4}
                value={pobInput}
                onChange={(e) => setPobInput(e.target.value)}
                placeholder={t.pobPlaceholder}
                className={`${inputCls} font-mono text-xs`}
              />
              <button
                onClick={() => void handleImportPob()}
                disabled={importingBuild || pobInput.trim().length === 0}
                className={btnPrimaryCls}
              >
                {importingBuild ? t.importing : t.pobImportBtn}
              </button>
            </section>

            {/* Official GGG OAuth 2.1 PKCE — hidden while GGG new app registrations remain closed */}
            {ENABLE_GGG_OAUTH && settings && (
            <section className="rounded-[5px] border border-[#2a2730] bg-[#151419] p-4 space-y-3">
              <details className="group" open={hasGggToken}>
                <summary className="flex cursor-pointer items-center gap-1.5 text-xs font-bold uppercase tracking-wider text-[#a7a095] hover:text-[#ece7dc]">
                  <ChevronDown className="h-4 w-4 transition group-open:rotate-180" />
                  {t.gggSectionTitle}
                </summary>
                <div className="mt-3 space-y-3">
                  <div className="flex items-start justify-between gap-3 rounded-[4px] border border-[#2a2730] bg-[#101014] px-3 py-2 text-xs text-[#9c958a]">
                    <span>{t.gggHint}</span>
                    <button
                      onClick={() =>
                        void api.openUrl("https://www.pathofexile.com/developer/docs/authorization")
                      }
                      className="shrink-0 font-medium text-[#e9c983] hover:underline"
                    >
                      {t.gggDocsBtn}
                    </button>
                  </div>
                  <div className="flex items-end gap-2.5">
                    <div className="flex-1">
                      <Field label={t.gggClientId}>
                        <input
                          value={settings.ggg_client_id}
                          onChange={(e) =>
                            setSettings({ ...settings, ggg_client_id: e.target.value })
                          }
                          placeholder="your-registered-ggg-client-id"
                          className={`${inputCls} font-mono text-xs`}
                        />
                      </Field>
                    </div>
                    <button
                      onClick={() => void handleGggConnect()}
                      disabled={gggBusy}
                      className={btnSecondaryCls}
                    >
                      {t.gggConnect}
                    </button>
                  </div>

                  {hasGggToken && (
                    <div className="flex items-end gap-2.5">
                      <div className="flex-1">
                        {gggChars.length > 0 ? (
                          <select
                            value={settings.ggg_character_name}
                            onChange={(e) =>
                              setSettings({ ...settings, ggg_character_name: e.target.value })
                            }
                            className={inputCls}
                          >
                            {gggChars.map((c) => (
                              <option key={c.name} value={c.name}>
                                {c.name} (Lv {c.level} {c.class} · {c.league})
                              </option>
                            ))}
                          </select>
                        ) : (
                          <input
                            value={settings.ggg_character_name}
                            onChange={(e) =>
                              setSettings({ ...settings, ggg_character_name: e.target.value })
                            }
                            placeholder="Character name"
                            className={inputCls}
                          />
                        )}
                      </div>
                      <button
                        onClick={() => void handleGggList()}
                        disabled={gggBusy}
                        className={btnSecondaryCls}
                      >
                        {t.gggLoadChars}
                      </button>
                      <button
                        onClick={() => void handleGggRefresh()}
                        disabled={gggBusy}
                        className={btnPrimaryCls}
                      >
                        {t.gggRefreshChar}
                      </button>
                    </div>
                  )}
                </div>
              </details>
            </section>
            )}
          </>
        )}

        {tab === "test" && (
          <div className="space-y-4">
            <div className="space-y-2">
              <p className="text-[13px] text-[#a7a095]">{t.testTitle}</p>
              <div className="flex flex-wrap gap-2">
                <button onClick={() => setRawItem(SAMPLES.ruAmulet)} className={btnSecondaryCls}>
                  {t.sampleRuAmulet}
                </button>
                <button onClick={() => setRawItem(SAMPLES.enBow)} className={btnSecondaryCls}>
                  {t.sampleEnBow}
                </button>
                <button
                  onClick={() => setRawItem(SAMPLES.trashBoots)}
                  className={btnSecondaryCls}
                >
                  {t.sampleTrashBoots}
                </button>
                <button onClick={() => setRawItem(SAMPLES.waystone)} className={btnSecondaryCls}>
                  {t.sampleWaystone}
                </button>
                <button
                  onClick={() => setRawItem(SAMPLES.ruCurrency)}
                  className={btnSecondaryCls}
                >
                  {t.sampleRuCurrency}
                </button>
                <button
                  onClick={() => setRawItem(SAMPLES.ruOverroll)}
                  className={btnSecondaryCls}
                >
                  {t.sampleRuOverroll}
                </button>
              </div>
            </div>

            <textarea
              rows={9}
              value={rawItem}
              onChange={(e) => setRawItem(e.target.value)}
              placeholder={t.testPlaceholder}
              className={`${inputCls} font-mono text-xs leading-relaxed`}
            />

            <div className="flex gap-2.5">
              <button
                onClick={() => void handleEvaluate(true)}
                disabled={testingItem}
                className={btnPrimaryCls}
              >
                {t.showInOverlay}
              </button>
              <button
                onClick={() => void handleEvaluate(false)}
                disabled={testingItem}
                className={btnSecondaryCls}
              >
                {t.runCheck}
              </button>
            </div>

            {testResult && (
              <div className="rounded-[5px] border border-[#322e36] bg-[#151419] p-4 space-y-3">
                <div className="flex items-center justify-between gap-2 border-b border-[#25222a] pb-2.5">
                  <div className="flex items-center gap-2.5">
                    {testResult.verdict.score_grade && (
                      <span className="flex h-7 w-7 items-center justify-center rounded-[4px] bg-[#d4b06a] text-sm font-black text-[#14110b]">
                        {testResult.verdict.score_grade}
                      </span>
                    )}
                    <span className="text-sm font-bold text-[#f2ece1]">
                      {testResult.item.name}
                    </span>
                    {testResult.verdict.local_score !== null && (
                      <span className="text-xs font-semibold text-[#a7a095]">
                        {testResult.verdict.local_score}/100
                      </span>
                    )}
                  </div>
                  <span className="text-xs font-semibold text-[#a7a095]">
                    {testResult.verdict.action.toUpperCase()} ·{" "}
                    {testResult.verdict.from_ai ? testResult.verdict.model_used : t.badgeFree} ·{" "}
                    {testResult.latency_ms}ms
                  </span>
                </div>
                {testResult.build_fit && testResult.build_fit.notes.length > 0 && (
                  <div className="space-y-0.5 text-xs">
                    {testResult.build_fit.notes.map((n, i) => (
                      <div
                        key={i}
                        className={n.kind === "positive" ? "text-[#78e0a1]" : "text-[#f28d8d]"}
                      >
                        • {n.text}
                      </div>
                    ))}
                  </div>
                )}
                <p className="text-[13px] text-[#d4cec3]">{testResult.verdict.summary}</p>
                {testResult.verdict.score_breakdown.length > 0 && (
                  <div className="space-y-1.5 pt-1">
                    {testResult.verdict.score_breakdown.map((f, i) => (
                      <div
                        key={i}
                        className="flex items-center justify-between gap-3 text-[12.5px]"
                      >
                        <span
                          className={
                            f.quality === "weak"
                              ? "text-[#756f66]"
                              : f.quality === "penalty"
                                ? "text-[#f08b8b]"
                                : "text-[#e0dbd0]"
                          }
                        >
                          {f.tier !== null ? `T${f.tier} · ` : ""}
                          {f.label}
                        </span>
                        <span
                          className={`font-mono font-bold ${
                            f.points > 0
                              ? "text-[#6ce09b]"
                              : f.points < 0
                                ? "text-[#f06e6e]"
                                : "text-[#635d55]"
                          }`}
                        >
                          {f.points > 0 ? `+${f.points}` : f.points}
                        </span>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}

            {/* Passive Node Hover Advisor Quick Test */}
            {ENABLE_BUILD_FEATURES && (
              <div className="rounded-[5px] border border-[#2a2730] bg-[#151419] p-4 space-y-2.5">
                <div className="text-xs font-bold uppercase tracking-wider text-[#a7a095]">
                  {t.passiveTestTitle}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {["Wildstorm", "Heartstopping", "Prism Guard", "Heavy Buffer"].map((n) => (
                    <button
                      key={n}
                      onClick={() => setPassiveTestInput(n)}
                      className={btnSecondaryCls}
                    >
                      {n}
                    </button>
                  ))}
                </div>
                <div className="flex gap-2.5">
                  <input
                    value={passiveTestInput}
                    onChange={(e) => setPassiveTestInput(e.target.value)}
                    className={`${inputCls} flex-1`}
                  />
                  <button
                    onClick={() => void handleEvaluatePassive()}
                    disabled={testingPassive}
                    className={btnPrimaryCls}
                  >
                    {t.passiveTestBtn}
                  </button>
                </div>
              </div>
            )}
          </div>
        )}
      </main>

      <footer className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 border-t border-[#232028] bg-[#0b0b0e] px-6 py-2 text-[11px] text-[#756f66]">
        <div className="min-w-0 leading-tight">
          <span>{t.trayTip}</span>
          <div className="text-[10px] text-[#5e5952]">
            This product isn&apos;t affiliated with or endorsed by Grinding Gear Games in any way.
          </div>
        </div>
        <button
          onClick={() => void handleCheckUpdate()}
          disabled={checkingUpdate || installingUpdate}
          className="inline-flex items-center gap-1.5 rounded px-2 py-0.5 text-[#a7a095] transition hover:bg-[#1b1920] hover:text-[#f0d084] disabled:opacity-50"
        >
          <RefreshCw className={`h-3 w-3 ${checkingUpdate ? "animate-spin" : ""}`} />
          {checkingUpdate ? t.checkingUpdates : t.checkUpdates}
        </button>
      </footer>
    </div>
  );
}

function ResPill({ label, val, cap }: { label: string; val: number; cap: number }) {
  const capped = val >= cap;
  return (
    <div
      className={`flex items-center justify-between rounded-[4px] border px-2.5 py-1.5 ${
        capped
          ? "border-[#2a3b30] bg-[#131d17] text-[#78e0a1]"
          : "border-[#542e32] bg-[#1e1214] text-[#f28d8d]"
      }`}
    >
      <span className="text-[#a7a095]">{label}</span>
      <span className="font-mono font-bold">{val}%</span>
    </div>
  );
}

function DarkSelect({
  value,
  onChange,
  options,
  icon,
  align = "left",
  compact = false,
  title,
}: {
  value: string;
  onChange: (val: string) => void;
  options: Array<{ value: string; label: string; shortLabel?: string }>;
  icon?: React.ReactNode;
  align?: "left" | "right";
  compact?: boolean;
  title?: string;
}) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onOutside = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", onOutside);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onOutside);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const activeOpt = options.find((o) => o.value === value);
  const display = activeOpt?.shortLabel ?? activeOpt?.label ?? value;

  return (
    <div ref={rootRef} className={`relative ${compact ? "" : "w-full"}`}>
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        title={title ?? activeOpt?.label}
        className={
          compact
            ? "flex h-[32px] items-center gap-1.5 rounded-[4px] border border-[#322e36] bg-[#121116] px-2.5 text-xs font-medium text-[#d9d3c7] transition hover:border-[#4d4438] focus:border-[#c8a662] focus:outline-none"
            : `${inputCls} flex items-center justify-between gap-2 text-left`
        }
      >
        <span className="flex min-w-0 items-center gap-1.5">
          {icon}
          <span className="truncate">{display}</span>
        </span>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 text-[#8f887d] transition ${open ? "rotate-180" : ""}`}
        />
      </button>

      {open && (
        <div
          className={`absolute top-full z-40 mt-1 overflow-hidden rounded-[5px] border border-[#3d3745] bg-[#131218] py-1 shadow-[0_14px_34px_rgba(0,0,0,0.88)] ${
            align === "right" ? "right-0 min-w-[128px]" : "left-0 w-full min-w-[180px]"
          }`}
        >
          <div className="max-h-60 overflow-y-auto">
            {options.map((opt) => {
              const active = opt.value === value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  onClick={() => {
                    onChange(opt.value);
                    setOpen(false);
                  }}
                  className={`flex w-full items-center justify-between gap-2 px-3 py-1.5 text-left text-[13px] transition ${
                    active
                      ? "bg-[#282114] text-[#f0d084]"
                      : "text-[#d4cec3] hover:bg-[#1e1c24] hover:text-[#f5f0e6]"
                  }`}
                >
                  <span className="truncate">{opt.label}</span>
                  {active && <Check className="h-3.5 w-3.5 shrink-0 text-[#e9c983]" />}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}

function ModelPicker({
  value,
  onChange,
  options,
  loading,
  onRefresh,
  lang,
}: {
  value: string;
  onChange: (val: string) => void;
  options: AiModelOption[];
  loading: boolean;
  onRefresh: () => void;
  lang: "en" | "ru";
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const rootRef = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    setQuery("");
    window.setTimeout(() => searchRef.current?.focus(), 0);
    const onOutside = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", onOutside);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onOutside);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const trimmed = query.trim();
  const lower = trimmed.toLowerCase();
  const filtered = lower
    ? options.filter((o) => o.id.toLowerCase().includes(lower))
    : options;
  const exactMatch = trimmed.length > 0 && options.some((o) => o.id === trimmed);

  return (
    <div ref={rootRef} className="relative flex min-w-0 items-center gap-1.5">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        title={value}
        className="flex min-w-0 flex-1 items-center justify-between gap-2 rounded-[4px] border border-[#2f2c33] bg-[#101014] px-3 py-2 text-left font-mono text-xs text-[#ece7dc] transition focus:border-[#c8a662] focus:outline-none"
      >
        <span className="truncate">{value || "-"}</span>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 text-[#8f887d] transition ${open ? "rotate-180" : ""}`}
        />
      </button>

      <button
        type="button"
        onClick={onRefresh}
        disabled={loading}
        title={lang === "ru" ? "Обновить список моделей" : "Refresh live models"}
        className="flex h-[36px] w-[36px] shrink-0 items-center justify-center rounded-[4px] border border-[#2f2c33] bg-[#16151c] text-[#a7a095] transition hover:border-[#594d3b] hover:text-[#f0d084] disabled:opacity-50"
      >
        <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
      </button>

      {open && (
        <div className="absolute left-0 top-full z-30 mt-1 w-full min-w-[260px] overflow-hidden rounded-[5px] border border-[#3d3745] bg-[#131218] shadow-[0_14px_34px_rgba(0,0,0,0.88)]">
          <div className="border-b border-[#25222c] p-1.5">
            <input
              ref={searchRef}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && trimmed) {
                  e.preventDefault();
                  onChange(filtered.length === 1 ? filtered[0].id : trimmed);
                  setOpen(false);
                }
              }}
              placeholder={
                lang === "ru"
                  ? "Поиск или свой ID модели..."
                  : "Search or enter custom model ID..."
              }
              className="w-full rounded-[3px] border border-[#2c2932] bg-[#0c0c10] px-2.5 py-1.5 font-mono text-xs text-[#ece7dc] placeholder:text-[#6e685e] focus:border-[#c8a662] focus:outline-none"
            />
          </div>

          <div className="max-h-56 overflow-y-auto py-1">
            {filtered.map((opt) => {
              const active = opt.id === value;
              return (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => {
                    onChange(opt.id);
                    setOpen(false);
                  }}
                  className={`flex w-full items-center justify-between gap-2 px-2.5 py-1.5 text-left font-mono text-xs transition ${
                    active
                      ? "bg-[#282114] text-[#f0d084]"
                      : "text-[#d4cec3] hover:bg-[#1e1c24] hover:text-[#f5f0e6]"
                  }`}
                >
                  <span className="truncate">{opt.id}</span>
                  {opt.hint && (
                    <span className="shrink-0 text-[10px] text-[#8f887d]">{opt.hint}</span>
                  )}
                </button>
              );
            })}

            {trimmed && !exactMatch && (
              <button
                type="button"
                onClick={() => {
                  onChange(trimmed);
                  setOpen(false);
                }}
                className="flex w-full items-center justify-between gap-2 border-t border-[#25222c] px-2.5 py-1.5 text-left font-mono text-xs text-[#78e0a1] hover:bg-[#18241d]"
              >
                <span className="truncate">
                  {lang === "ru" ? `Использовать: ${trimmed}` : `Use custom: ${trimmed}`}
                </span>
              </button>
            )}

            {filtered.length === 0 && !trimmed && (
              <div className="px-2.5 py-2 text-xs text-[#7a746a]">
                {loading
                  ? lang === "ru"
                    ? "Загрузка списка..."
                    : "Loading models..."
                  : lang === "ru"
                    ? "Нет моделей"
                    : "No models"}
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="block space-y-1.5">
      <span className="block text-xs font-medium text-[#b5afa5]">{label}</span>
      {children}
      {hint && <span className="block text-[11px] text-[#80796f]">{hint}</span>}
    </div>
  );
}

function ToggleRow({
  checked,
  onChange,
  title,
  desc,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  title: string;
  desc?: string;
}) {
  return (
    <label className="flex cursor-pointer items-start gap-2.5">
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        className="mt-0.5 h-4 w-4 accent-[#d4b06a]"
      />
      <span>
        <span className="block text-[13px] font-medium text-[#e0dbd0]">{title}</span>
        {desc && <span className="block text-xs text-[#8f887d]">{desc}</span>}
      </span>
    </label>
  );
}
