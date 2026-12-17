import { useEffect, useState } from "react";
import { ChevronDown, Download, RefreshCw } from "lucide-react";
import { api } from "../lib/tauri";
import { resolveUiLang, translations } from "../i18n";
import type {
  AppSettings,
  BuildContext,
  CheckResult,
  GggCharacterSummary,
  MarketSyncInfo,
  UpdateCheckResult,
} from "../types";

const ENABLE_BUILD_FEATURES = false;

const PROVIDER_PRESETS: Record<
  string,
  { label: string; baseUrl: string; fast: string; smart: string }
> = {
  gemini: {
    label: "Google Gemini (Free / $0.10 per 1k)",
    baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai",
    fast: "gemini-2.5-flash-lite",
    smart: "gemini-2.5-flash",
  },
  openai: {
    label: "OpenAI (gpt-4o-mini)",
    baseUrl: "https://api.openai.com/v1",
    fast: "gpt-4o-mini",
    smart: "gpt-4o",
  },
  openrouter: {
    label: "OpenRouter",
    baseUrl: "https://openrouter.ai/api/v1",
    fast: "google/gemini-2.5-flash-lite",
    smart: "anthropic/claude-sonnet-4",
  },
  deepseek: {
    label: "DeepSeek",
    baseUrl: "https://api.deepseek.com/v1",
    fast: "deepseek-chat",
    smart: "deepseek-reasoner",
  },
  ollama: {
    label: "Ollama (Local)",
    baseUrl: "http://localhost:11434/v1",
    fast: "qwen2.5:7b",
    smart: "qwen2.5:14b",
  },
  lmstudio: {
    label: "LM Studio (Local)",
    baseUrl: "http://localhost:1234/v1",
    fast: "local-model",
    smart: "local-model",
  },
  custom: {
    label: "Custom OpenAI-compatible",
    baseUrl: "https://api.openai.com/v1",
    fast: "gpt-4o-mini",
    smart: "gpt-4o",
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
  const [tab, setTab] = useState<"setup" | "build" | "test">("setup");
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [hasApiKey, setHasApiKey] = useState(false);
  const [hasGggToken, setHasGggToken] = useState(false);
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [marketMeta, setMarketMeta] = useState<MarketSyncInfo | null>(null);
  const [activeBuild, setActiveBuild] = useState<BuildContext | null>(null);
  const [leagues, setLeagues] = useState<string[]>([]);
  const [saving, setSaving] = useState(false);
  const [savedToast, setSavedToast] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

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
  const [appVersion, setAppVersion] = useState("0.1.0");
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [downloadPct, setDownloadPct] = useState<number | null>(null);

  useEffect(() => {
    void api.getSettings().then((payload) => {
      setSettings(payload.settings);
      setHasApiKey(payload.has_api_key);
      setHasGggToken(payload.has_ggg_token);
      setMarketMeta(payload.market_meta);
      setActiveBuild(payload.active_build);
    });
    void api.getAppVersion().then(setAppVersion).catch(() => {});
    // Silent non-blocking update check on startup
    void api
      .checkForUpdate()
      .then((res) => {
        if (res.available) setUpdateInfo(res);
      })
      .catch(() => {});

    let unlisten: (() => void) | null = null;
    void api
      .onUpdaterProgress((p) => {
        if (p.total && p.total > 0) {
          setDownloadPct(Math.min(100, Math.round((p.downloaded / p.total) * 100)));
        }
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  if (!settings) {
    return (
      <div className="flex h-full items-center justify-center bg-[#0d0d10] text-sm text-[#9c958a]">
        Loading...
      </div>
    );
  }

  const lang = resolveUiLang(settings.ui_language);
  const t = translations[lang];

  const handleSave = async () => {
    setSaving(true);
    setErrorMsg(null);
    try {
      const payload = await api.saveSettings(
        settings,
        apiKeyInput.trim().length > 0 ? apiKeyInput : undefined
      );
      setSettings(payload.settings);
      setHasApiKey(payload.has_api_key);
      setHasGggToken(payload.has_ggg_token);
      setMarketMeta(payload.market_meta);
      setActiveBuild(payload.active_build);
      setApiKeyInput("");
      setSavedToast(true);
      setTimeout(() => setSavedToast(false), 1800);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setSaving(false);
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

  const handleTestAi = async () => {
    setErrorMsg(null);
    setStatusMsg(t.testing);
    try {
      const msg = await api.testAiConnection(
        settings.ai_base_url,
        settings.fast_model,
        apiKeyInput
      );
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

  const visibleTabs = ENABLE_BUILD_FEATURES
    ? (["setup", "build", "test"] as const)
    : (["setup", "test"] as const);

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
      <header className="poe-header-glow flex items-center justify-between border-b border-[#2b272f] px-6 py-3.5">
        <div className="flex items-center gap-6">
          <div className="flex items-center gap-2.5">
            <span className="h-3 w-3 rotate-45 border border-[#e9c983] bg-[#b58d3e]" />
            <span className="text-[15px] font-bold tracking-wide text-[#e9c983]">
              {t.appTitle}
            </span>
            <span className="rounded bg-[#1b1920] px-1.5 py-0.5 font-mono text-[11px] text-[#8f887d]">
              v{appVersion}
            </span>
          </div>

          <nav className="flex items-center gap-1">
            {visibleTabs.map((key) => {
              const label =
                key === "setup" ? t.tabSetup : key === "build" ? t.tabBuild : t.tabTest;
              return (
                <button
                  key={key}
                  onClick={() => setTab(key)}
                  className={`rounded-[4px] px-3.5 py-1.5 text-[13px] font-medium transition ${
                    tab === key
                      ? "bg-[#242129] text-[#f2ece1] shadow-inner"
                      : "text-[#9c958a] hover:bg-[#1b1920] hover:text-[#e6e1d6]"
                  }`}
                >
                  {label}
                  {key === "build" && activeBuild && (
                    <span className="ml-1.5 inline-block h-1.5 w-1.5 rounded-full bg-[#63d491] align-middle" />
                  )}
                </button>
              );
            })}
          </nav>
        </div>

        <div className="flex items-center gap-2.5">
          <select
            value={settings.ui_language}
            onChange={(e) => setSettings({ ...settings, ui_language: e.target.value })}
            aria-label={t.uiLanguage}
            className="rounded-[4px] border border-[#322e36] bg-[#121116] px-2.5 py-1.5 text-[13px] text-[#d9d3c7] focus:border-[#c8a662] focus:outline-none"
          >
            <option value="auto">{t.autoDetect}</option>
            <option value="en">EN</option>
            <option value="ru">RU</option>
          </select>

          <button onClick={handleSave} disabled={saving} className={btnPrimaryCls}>
            {savedToast ? t.saved : t.saveSettings}
          </button>
        </div>
      </header>

      {/* Update Available Banner */}
      {updateInfo?.available && updateInfo.version && (
        <div className="flex items-center justify-between gap-3 border-b border-[#594a34] bg-[#211b10] px-6 py-2.5 text-[13px]">
          <div className="flex items-center gap-2 text-[#f0d084]">
            <Download className="h-4 w-4 shrink-0" />
            <span className="font-semibold">
              {t.updateAvailable}: v{updateInfo.version}
            </span>
            {updateInfo.body && (
              <span className="hidden truncate text-xs text-[#c7beae] sm:inline">
                — {updateInfo.body.split("\n")[0]}
              </span>
            )}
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

      {/* Notification Banner */}
      {(errorMsg || statusMsg) && (
        <div
          className={`border-b px-6 py-2 text-[13px] ${
            errorMsg
              ? "border-[#6b3034] bg-[#211113] text-[#f28d8d]"
              : "border-[#2e5940] bg-[#102117] text-[#7ce0a5]"
          }`}
        >
          {errorMsg ?? statusMsg}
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
                  <div className="grid grid-cols-2 gap-4">
                    <Field label={t.providerPreset}>
                      <select
                        value={settings.ai_provider_preset}
                        onChange={(e) => {
                          const key = e.target.value;
                          const p = PROVIDER_PRESETS[key];
                          setSettings({
                            ...settings,
                            ai_provider_preset: key,
                            ai_base_url: p.baseUrl,
                            fast_model: p.fast,
                            smart_model: p.smart,
                          });
                        }}
                        className={inputCls}
                      >
                        {Object.entries(PROVIDER_PRESETS).map(([k, v]) => (
                          <option key={k} value={k}>
                            {v.label}
                          </option>
                        ))}
                      </select>
                    </Field>

                    <Field label={t.apiKey} hint={hasApiKey ? t.apiKeyStored : undefined}>
                      <input
                        type="password"
                        value={apiKeyInput}
                        onChange={(e) => setApiKeyInput(e.target.value)}
                        placeholder={hasApiKey ? "••••••••••••••••" : t.apiKeyPlaceholder}
                        className={`${inputCls} font-mono`}
                      />
                    </Field>
                  </div>

                  <div className="flex items-center justify-between gap-3">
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
                    <button onClick={handleTestAi} className={btnSecondaryCls}>
                      {t.testConnection}
                    </button>
                  </div>

                  <details className="group border-t border-[#232028] pt-2.5">
                    <summary className="flex cursor-pointer items-center gap-1.5 text-xs font-medium text-[#948d82] hover:text-[#e6e1d6]">
                      <ChevronDown className="h-4 w-4 transition group-open:rotate-180" />
                      {t.advancedAiOptions}
                    </summary>
                    <div className="mt-3 grid grid-cols-3 gap-3.5">
                      <Field label={t.baseUrl}>
                        <input
                          value={settings.ai_base_url}
                          onChange={(e) =>
                            setSettings({ ...settings, ai_base_url: e.target.value })
                          }
                          className={`${inputCls} font-mono text-xs`}
                        />
                      </Field>
                      <Field label={t.fastModel}>
                        <input
                          value={settings.fast_model}
                          onChange={(e) =>
                            setSettings({ ...settings, fast_model: e.target.value })
                          }
                          className={`${inputCls} font-mono text-xs`}
                        />
                      </Field>
                      <Field label={t.smartModel}>
                        <input
                          value={settings.smart_model}
                          onChange={(e) =>
                            setSettings({ ...settings, smart_model: e.target.value })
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
                      <select
                        value={settings.league}
                        onChange={(e) => setSettings({ ...settings, league: e.target.value })}
                        className={inputCls}
                      >
                        {leagues.map((l) => (
                          <option key={l} value={l}>
                            {l}
                          </option>
                        ))}
                      </select>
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

            {/* Official GGG OAuth 2.1 PKCE */}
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

      <footer className="flex items-center justify-between gap-3 border-t border-[#232028] bg-[#0b0b0e] px-6 py-2 text-xs text-[#756f66]">
        <span>{t.trayTip}</span>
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
    <label className="block space-y-1.5">
      <span className="block text-xs font-medium text-[#b5afa5]">{label}</span>
      {children}
      {hint && <span className="block text-[11px] text-[#80796f]">{hint}</span>}
    </label>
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
