pub mod ai;
pub mod build;
pub mod market;
pub mod parser;
pub mod passive;
pub mod platform;
pub mod storage;

use ai::{AiClient, AiModelsResult, AskAiResult, ItemVerdict, ModelTier};
use build::evaluator::evaluate_build_fit;
use build::ggg_oauth::{
    authorize_with_pkce, fetch_character_build, list_characters, GggCharacterSummary,
};
use build::pob2::import_pob2;
use build::{
    clear_active_build as clear_build_in_db, load_active_build, open_external_url,
    save_active_build, BuildContext, BuildFitReport,
};
use market::trade_api::{
    build_poe2db_url, item_class_to_trade2_category, TradeApiClient, TradeEstimate,
};
use market::MarketService;
use parser::ParsedItem;
use passive::{analyze_hovered_passive, analyze_passive_from_text, PassiveCheckResult};
use platform::{capture_item_text, create_platform_adapter, PlatformAdapter};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use storage::{
    load_api_key, load_ggg_tokens, save_api_key, AppSettings, CachedPrice, MarketSyncInfo, Storage,
};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_updater::UpdaterExt;

/// Feature flag: keep Build / Passive Node Advisor code intact while hidden from v1 UI.
pub const ENABLE_PASSIVE_ADVISOR: bool = false;

/// Optional feedback/update server origin (e.g. "https://poe2-api.your-subdomain.workers.dev").
/// Leave empty until deployed; flags are still saved locally in eval_log.jsonl.
pub const FEEDBACK_ENDPOINT: &str = "https://poe2-ai-assistant-api.stijans.workers.dev";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub available: bool,
    pub version: Option<String>,
    pub body: Option<String>,
    pub configured: bool,
}

pub struct AppState {
    pub storage: Arc<Storage>,
    pub market: Arc<MarketService>,
    pub trade: Arc<TradeApiClient>,
    pub ai: Arc<AiClient>,
    pub platform: Arc<Box<dyn PlatformAdapter>>,
    pub sent_anomalies: Arc<std::sync::Mutex<std::collections::HashSet<String>>>,
    pub recent_crafts: Arc<std::sync::Mutex<std::collections::VecDeque<parser::scorer::CraftSnapshot>>>,
    pub craft_sessions: Arc<std::sync::Mutex<std::collections::VecDeque<parser::scorer::CraftSessionLog>>>,
    pub last_overlay_event: Arc<std::sync::Mutex<Option<OverlayEvent>>>,
    pub overlay_pinned: Arc<std::sync::atomic::AtomicBool>,
    pub overlay_dismiss_gen: Arc<std::sync::atomic::AtomicU64>,
}

fn send_anomaly_async(
    state: &AppState,
    app_version: String,
    kind: &'static str,
    dedup_key: String,
    payload: serde_json::Value,
) {
    if FEEDBACK_ENDPOINT.is_empty() {
        return;
    }
    {
        let mut seen = state.sent_anomalies.lock().unwrap_or_else(|e| e.into_inner());
        if seen.len() >= 100 || !seen.insert(dedup_key) {
            return;
        }
    }
    let url = format!("{}/v1/anomaly", FEEDBACK_ENDPOINT.trim_end_matches('/'));
    let body = serde_json::json!({
        "anomaly_kind": kind,
        "app_version": app_version,
        "ts": chrono::Utc::now().to_rfc3339(),
        "data": payload,
    });
    tauri::async_runtime::spawn(async move {
        let Ok(client) = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
        else {
            return;
        };
        let _ = client.post(url).json(&body).send().await;
    });
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PossibleUniqueCandidate {
    pub name: String,
    pub exalted_value: f64,
    pub divine_value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckResult {
    pub item: ParsedItem,
    pub market_price: Option<CachedPrice>,
    pub divine_to_exalted: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chaos_to_exalted: Option<f64>,
    pub verdict: ItemVerdict,
    pub build_fit: Option<BuildFitReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub craft_plan: Option<parser::scorer::CraftPlan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub craft_diff: Option<parser::scorer::CraftDiff>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub craft_steps: Vec<parser::scorer::CraftLogStep>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub possible_uniques: Vec<PossibleUniqueCandidate>,
    #[serde(default)]
    pub trade_status: String,
    pub poe2db_url: String,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum OverlayEvent {
    Loading {
        item_name: Option<String>,
    },
    Result {
        result: Box<CheckResult>,
        auto_hide_seconds: u32,
        min_value_exalted: f64,
    },
    Passive {
        result: Box<PassiveCheckResult>,
        auto_hide_seconds: u32,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct SettingsPayload {
    pub settings: AppSettings,
    pub has_api_key: bool,
    pub has_ggg_token: bool,
    pub os_name: String,
    pub market_meta: Option<MarketSyncInfo>,
    pub active_build: Option<BuildContext>,
}

fn resolve_response_lang(settings: &AppSettings, item_locale: Option<parser::GameLocale>) -> &'static str {
    let pref = if settings.ai_language == "follow_ui" {
        settings.ui_language.as_str()
    } else {
        settings.ai_language.as_str()
    };
    match pref {
        "ru" => "ru",
        "en" => "en",
        _ => match item_locale {
            Some(parser::GameLocale::Ru) => "ru",
            _ => "en",
        },
    }
}

async fn run_item_evaluation(
    state: &AppState,
    raw_text: &str,
) -> Result<CheckResult, String> {
    let started = std::time::Instant::now();
    let settings = state.storage.load_settings();
    let item = parser::parse_item(raw_text).map_err(|e| e.to_string())?;

    // Stale-while-revalidate: if SQLite already has cached prices for this league, serve them
    // in 0ms and refresh expired (>30 min) poe.ninja tables in the background so Alt+E never stalls.
    let cached_meta = state.storage.market_meta(&settings.league);
    let meta = match cached_meta {
        Some(m) if m.item_count > 0 => {
            let age = chrono::Utc::now().timestamp() - m.updated_at;
            if age >= 1800 {
                let market = state.market.clone();
                let storage = state.storage.clone();
                let league = settings.league.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = market.ensure_synced(&storage, &league, false).await;
                });
            }
            Some(m)
        }
        _ => match state
            .market
            .ensure_synced(&state.storage, &settings.league, false)
            .await
        {
            Ok(m) => Some(m),
            Err(_) => state.storage.market_meta(&settings.league),
        },
    };

    let market_price = state
        .market
        .lookup_item(&state.storage, &settings.league, &item)
        .filter(|p| {
            p.source == "poe.ninja"
                || p.source.starts_with("poe2scout")
                || (chrono::Utc::now().timestamp() - p.updated_at) < 1800
        });
    let div_rate = meta.as_ref().map(|m| m.divine_to_exalted);
    let chaos_rate = state
        .storage
        .lookup_price(&settings.league, "Chaos Orb")
        .map(|p| p.exalted_value)
        .filter(|&v| v.is_finite() && v > 0.0);

    let api_key = load_api_key();
    let lang = resolve_response_lang(&settings, Some(item.locale));

    let active_build = load_active_build(&state.storage);
    let build_fit = active_build
        .as_ref()
        .map(|b| evaluate_build_fit(&item, b, lang))
        .filter(|fit| !fit.notes.is_empty());

    let verdict = state
        .ai
        .evaluate_item(
            &settings,
            api_key.as_deref(),
            &item,
            market_price.as_ref(),
            div_rate,
            active_build.as_ref(),
            build_fit.as_ref(),
            lang,
            ModelTier::Fast,
        )
        .await?;

    let poe2db_url = build_poe2db_url(&item, lang);
    let latency_ms = started.elapsed().as_millis() as u64;

    // Build deterministic, ROI-aware CraftPlan with live poe.ninja prices & currency icons.
    let icons = state.storage.load_currency_icons();
    let league_ref = settings.league.as_str();
    let price_lookup = |currency_name: &str| -> Option<f64> {
        state
            .storage
            .lookup_price(league_ref, currency_name)
            .map(|p| p.exalted_value)
    };
    let craft_plan = parser::scorer::build_craft_plan(
        &item,
        verdict.local_score,
        &verdict.score_breakdown,
        &price_lookup,
        &icons,
        lang,
    );

    // Automatic Craft Diff ("Before -> After") when re-checking the same item after Exalt/Chaos/Regal/Vaal.
    let now_ts = chrono::Utc::now().timestamp();
    let craft_diff = {
        let mut hist = state.recent_crafts.lock().unwrap_or_else(|e| e.into_inner());
        parser::scorer::compute_craft_diff(
            &mut hist,
            &item,
            verdict.local_score,
            verdict.score_grade.as_deref(),
            &verdict.score_breakdown,
            now_ts,
        )
    };
    let craft_steps = {
        let mut sessions = state.craft_sessions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref diff) = craft_diff {
            parser::scorer::record_craft_session_step(
                &mut sessions,
                &item,
                diff,
                &verdict.score_breakdown,
                &icons,
                now_ts,
            )
        } else {
            parser::scorer::lookup_craft_session_steps(&mut sessions, &item, now_ts)
        }
    };

    // Unidentified Unique base lookup: list possible uniques on this base with cached poe2scout prices (0 network requests).
    let possible_uniques: Vec<PossibleUniqueCandidate> =
        if item.unidentified && item.rarity == parser::ItemRarity::Unique {
            let bases = state.storage.load_unique_bases();
            let keys = [
                item.base_type.trim().to_lowercase(),
                item.canonical_lookup_name.trim().to_lowercase(),
                item.name.trim().to_lowercase(),
            ];
            let names = keys
                .iter()
                .find_map(|k| if k.is_empty() { None } else { bases.get(k) });
            if let Some(cand_names) = names {
                let mut list: Vec<PossibleUniqueCandidate> = cand_names
                    .iter()
                    .filter_map(|n| {
                        state
                            .storage
                            .lookup_price(&settings.league, n)
                            .map(|p| PossibleUniqueCandidate {
                                name: n.clone(),
                                exalted_value: p.exalted_value,
                                divine_value: p.divine_value,
                            })
                    })
                    .collect();
                list.sort_by(|a, b| {
                    b.exalted_value
                        .partial_cmp(&a.exalted_value)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                list.truncate(8);
                list
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };

    if settings.enable_eval_log {
        let log_entry = serde_json::json!({
            "kind": "eval",
            "app_version": env!("CARGO_PKG_VERSION"),
            "ts": chrono::Utc::now().to_rfc3339(),
            "league": settings.league,
            "latency_ms": latency_ms,
            "raw_clipboard": raw_text,
            "item": &item,
            "market_price": &market_price,
            "verdict": &verdict,
            "craft_plan": &craft_plan,
            "craft_diff": &craft_diff,
        });
        state.storage.append_eval_log(&log_entry);
    }

    if settings.send_anomaly_reports {
        let app_ver = env!("CARGO_PKG_VERSION").to_string();
        // Rare with <2 parsed mods
        if item.rarity == parser::ItemRarity::Rare && !item.unidentified && item.mods.len() < 2 {
            send_anomaly_async(
                state,
                app_ver.clone(),
                "low_mods",
                format!("low_mods:{}:{}", item.item_class, item.name),
                serde_json::json!({
                    "item_name": item.name,
                    "item_class": item.item_class,
                    "rarity": item.rarity,
                    "mods_count": item.mods.len(),
                    "raw_clipboard": raw_text,
                }),
            );
        }
        // Unmapped item_class (skip Currency/Quest/Gem — currencies are priced by exact name, not category)
        if !item.item_class.is_empty()
            && !matches!(
                item.rarity,
                parser::ItemRarity::Quest | parser::ItemRarity::Gem | parser::ItemRarity::Currency
            )
            && item_class_to_trade2_category(&item.item_class).is_none()
        {
            send_anomaly_async(
                state,
                app_ver.clone(),
                "unknown_class",
                format!("unknown_class:{}", item.item_class),
                serde_json::json!({
                    "item_class": item.item_class,
                    "item_name": item.name,
                    "rarity": item.rarity,
                    "raw_clipboard": raw_text,
                }),
            );
        }
        // Large gap between AI verdict and local score
        if verdict.from_ai {
            if let Some(score) = verdict.local_score {
                let local_trash_ai_good = score < 38
                    && matches!(verdict.action, ai::VerdictAction::Sell | ai::VerdictAction::Craft);
                let local_high_ai_trash =
                    score >= 68 && matches!(verdict.action, ai::VerdictAction::Trash);
                if local_trash_ai_good || local_high_ai_trash {
                    send_anomaly_async(
                        state,
                        app_ver,
                        "ai_vs_local",
                        format!("ai_vs_local:{}:{:?}:{}", item.name, verdict.action, score),
                        serde_json::json!({
                            "item_name": item.name,
                            "item_class": item.item_class,
                            "rarity": item.rarity,
                            "local_score": score,
                            "ai_action": verdict.action,
                            "ai_summary": verdict.summary,
                            "model_used": verdict.model_used,
                            "raw_clipboard": raw_text,
                        }),
                    );
                }
            }
        }
    }

    let is_currency = item.rarity == parser::ItemRarity::Currency;
    Ok(CheckResult {
        item,
        market_price,
        divine_to_exalted: div_rate,
        chaos_to_exalted: chaos_rate,
        verdict,
        build_fit,
        craft_plan,
        craft_diff,
        craft_steps,
        possible_uniques,
        // Currency/Omens trade mostly via Currency Exchange / in-person listings (`available`), not Instant Buyout stash tabs.
        trade_status: if is_currency {
            "available".to_string()
        } else {
            market::trade_api::normalize_trade_status(&settings.trade_status).to_string()
        },
        poe2db_url,
        latency_ms,
    })
}

fn emit_overlay_event(app: &AppHandle, payload: OverlayEvent) {
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut guard) = state.last_overlay_event.lock() {
            *guard = Some(payload.clone());
        }
    }
    let _ = app.emit_to("overlay", "overlay:event", payload);
}

fn position_and_show_overlay(app: &AppHandle, platform: &dyn PlatformAdapter) {
    // Cancel any in-flight dismiss timer BEFORE showing so an old dismiss never leaves the window at opacity-0.
    if let Some(state) = app.try_state::<AppState>() {
        state
            .overlay_dismiss_gen
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    if let Some(win) = app.get_webview_window("overlay") {
        let _ = win.set_always_on_top(true);
        platform.apply_overlay_no_activate(&win);

        if let Some(pos) = platform.cursor_position() {
            let mut target_x = pos.x + 22;
            let mut target_y = pos.y + 18;
            if let Ok(Some(monitor)) = win.current_monitor() {
                let m_pos = monitor.position();
                let m_size = monitor.size();
                let w = 486i32;
                let h = 690i32;
                let max_x = m_pos.x + (m_size.width as i32) - w - 12;
                let max_y = m_pos.y + (m_size.height as i32) - h - 12;
                if target_x > max_x {
                    target_x = (pos.x - w - 18).max(m_pos.x + 8);
                }
                if target_y > max_y {
                    target_y = max_y.max(m_pos.y + 8);
                }
            }
            let _ = win.set_position(PhysicalPosition::new(target_x, target_y));
        }
        let _ = win.show();
        platform.apply_overlay_no_activate(&win);
        start_outside_click_watcher(app.clone());
    }
}

/// Dismisses the unpinned overlay on outside click or Esc while visible.
fn start_outside_click_watcher(app: AppHandle) {
    use std::sync::atomic::Ordering;
    let state = app.state::<AppState>();
    let my_gen = state.overlay_dismiss_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let dismiss_gen = state.overlay_dismiss_gen.clone();
    let pinned = state.overlay_pinned.clone();
    let platform = state.platform.clone();

    tauri::async_runtime::spawn(async move {
        let anchor = platform.cursor_position();
        let mut mouse_moved = anchor.is_none();

        // Brief grace period so the triggering action or Preview button click settles.
        tokio::time::sleep(std::time::Duration::from_millis(260)).await;
        if mouse_moved && dismiss_gen.load(Ordering::SeqCst) == my_gen {
            let _ = app.emit_to("overlay", "overlay:mouse-moved", ());
        }
        let (mut prev_lmb, mut prev_rmb, mut prev_esc) = platform.poll_dismiss_inputs();

        loop {
            tokio::time::sleep(std::time::Duration::from_millis(35)).await;
            if dismiss_gen.load(Ordering::SeqCst) != my_gen {
                break;
            }
            let Some(win) = app.get_webview_window("overlay") else {
                break;
            };
            if !win.is_visible().unwrap_or(false) {
                break;
            }

            let cur_pos = platform.cursor_position();
            if !mouse_moved {
                if let (Some(a), Some(cur)) = (anchor, cur_pos) {
                    if (cur.x - a.x).abs() > 16 || (cur.y - a.y).abs() > 16 {
                        mouse_moved = true;
                        let _ = app.emit_to("overlay", "overlay:mouse-moved", ());
                    }
                }
            }

            let (lmb, rmb, esc) = platform.poll_dismiss_inputs();
            let clicked = (lmb && !prev_lmb) || (rmb && !prev_rmb);
            let esc_pressed = esc && !prev_esc;
            prev_lmb = lmb;
            prev_rmb = rmb;
            prev_esc = esc;

            if pinned.load(Ordering::SeqCst) {
                continue;
            }

            let should_dismiss = if esc_pressed {
                true
            } else if clicked {
                match (cur_pos, win.outer_position(), win.outer_size()) {
                    (Some(cur), Ok(pos), Ok(size)) => {
                        let pad = 6i32;
                        let inside = cur.x >= pos.x - pad
                            && cur.x <= pos.x + size.width as i32 + pad
                            && cur.y >= pos.y - pad
                            && cur.y <= pos.y + size.height as i32 + pad;
                        !inside
                    }
                    _ => false,
                }
            } else {
                false
            };

            if should_dismiss {
                let _ = app.emit_to("overlay", "overlay:dismiss", ());
                tokio::time::sleep(std::time::Duration::from_millis(180)).await;
                if dismiss_gen.load(Ordering::SeqCst) == my_gen
                    && win.is_visible().unwrap_or(false)
                {
                    let _ = win.hide();
                }
                break;
            }
        }
    });
}

static ITEM_CHECK_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static CLIPBOARD_CAPTURE_LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> =
    std::sync::OnceLock::new();

fn trigger_hotkey_check(app: AppHandle) {
    use std::sync::atomic::Ordering;
    let my_gen = ITEM_CHECK_GEN.fetch_add(1, Ordering::SeqCst) + 1;

    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let settings = state.storage.load_settings();

        // Hide existing overlay first so PoE 2 regains focus and cursor hover
        let was_visible = if let Some(win) = app.get_webview_window("overlay") {
            if win.is_visible().unwrap_or(false) {
                state.overlay_dismiss_gen.fetch_add(1, Ordering::SeqCst);
                let _ = win.hide();
                true
            } else {
                false
            }
        } else {
            false
        };
        if was_visible {
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        }

        if ITEM_CHECK_GEN.load(Ordering::SeqCst) != my_gen {
            return;
        }

        // Serialize clipboard capture only; evaluation runs independently
        let raw_text = {
            let lock = CLIPBOARD_CAPTURE_LOCK.get_or_init(|| tokio::sync::Mutex::new(()));
            let _guard = lock.lock().await;
            if ITEM_CHECK_GEN.load(Ordering::SeqCst) != my_gen {
                return;
            }
            match capture_item_text(
                state.platform.as_ref().as_ref(),
                settings.one_click_copy,
                settings.advanced_mod_copy,
                settings.only_when_poe2_focused,
            )
            .await
            {
                Ok(txt) => txt,
                Err(err) => {
                    if err.contains("not focused")
                        || ITEM_CHECK_GEN.load(Ordering::SeqCst) != my_gen
                    {
                        return;
                    }
                    emit_overlay_event(&app, OverlayEvent::Error { message: err });
                    position_and_show_overlay(&app, state.platform.as_ref().as_ref());
                    return;
                }
            }
        };

        if ITEM_CHECK_GEN.load(Ordering::SeqCst) != my_gen {
            return;
        }

        let preview_name = parser::parse_item(&raw_text).ok().map(|i| i.name);
        emit_overlay_event(
            &app,
            OverlayEvent::Loading {
                item_name: preview_name,
            },
        );
        position_and_show_overlay(&app, state.platform.as_ref().as_ref());

        match run_item_evaluation(&state, &raw_text).await {
            Ok(result) => {
                if ITEM_CHECK_GEN.load(Ordering::SeqCst) != my_gen {
                    return;
                }
                if !result.craft_steps.is_empty() {
                    let _ = app.emit_to("settings", "craft-log:updated", ());
                }
                emit_overlay_event(
                    &app,
                    OverlayEvent::Result {
                        result: Box::new(result),
                        auto_hide_seconds: settings.auto_hide_seconds,
                        min_value_exalted: settings.min_value_exalted,
                    },
                );
                start_outside_click_watcher(app.clone());
            }
            Err(err) => {
                if ITEM_CHECK_GEN.load(Ordering::SeqCst) != my_gen {
                    return;
                }
                emit_overlay_event(&app, OverlayEvent::Error { message: err });
            }
        }
    });
}

fn trigger_passive_hotkey_check(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let settings = state.storage.load_settings();

        if settings.only_when_poe2_focused && !state.platform.is_poe2_focused() {
            return;
        }

        let Some(pos) = state.platform.cursor_position() else {
            return;
        };

        position_and_show_overlay(&app, state.platform.as_ref().as_ref());
        let _ = app.emit_to(
            "overlay",
            "overlay:event",
            OverlayEvent::Loading {
                item_name: Some("Passive Node".to_string()),
            },
        );

        let api_key = load_api_key();
        let build = load_active_build(&state.storage);
        let lang = resolve_response_lang(&settings, None);

        match analyze_hovered_passive(
            pos.x,
            pos.y,
            &settings,
            api_key.as_deref(),
            build.as_ref(),
            &state.ai,
            lang,
        )
        .await
        {
            Ok(result) => {
                let _ = app.emit_to(
                    "overlay",
                    "overlay:event",
                    OverlayEvent::Passive {
                        result: Box::new(result),
                        auto_hide_seconds: settings.auto_hide_seconds,
                    },
                );
            }
            Err(err) => {
                let _ = app.emit_to(
                    "overlay",
                    "overlay:event",
                    OverlayEvent::Error { message: err },
                );
            }
        }
    });
}

fn register_hotkeys(
    app: &AppHandle,
    item_hotkey: &str,
    passive_hotkey: &str,
) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    if !item_hotkey.trim().is_empty() {
        let handle = app.clone();
        gs.on_shortcut(item_hotkey.trim(), move |_app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                trigger_hotkey_check(handle.clone());
            }
        })
        .map_err(|e| format!("Failed to register item hotkey '{item_hotkey}': {e}"))?;
    }

    if ENABLE_PASSIVE_ADVISOR
        && !passive_hotkey.trim().is_empty()
        && passive_hotkey.trim() != item_hotkey.trim()
    {
        let handle = app.clone();
        gs.on_shortcut(passive_hotkey.trim(), move |_app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                trigger_passive_hotkey_check(handle.clone());
            }
        })
        .map_err(|e| format!("Failed to register passive hotkey '{passive_hotkey}': {e}"))?;
    }

    Ok(())
}

pub fn open_settings_window(app: &AppHandle) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window("settings") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    WebviewWindowBuilder::new(
        app,
        "settings",
        WebviewUrl::App("index.html?window=settings".into()),
    )
    .title("PoE2 AI Assistant")
    .inner_size(820.0, 660.0)
    .min_inner_size(680.0, 560.0)
    .resizable(true)
    .center()
    .build()
    .map_err(|e| format!("Failed to create settings window: {e}"))?;

    Ok(())
}

fn build_settings_payload(state: &AppState) -> SettingsPayload {
    let settings = state.storage.load_settings();
    let market_meta = state.storage.market_meta(&settings.league);
    let active_build = load_active_build(&state.storage);
    SettingsPayload {
        settings,
        has_api_key: load_api_key().is_some(),
        has_ggg_token: load_ggg_tokens().is_some(),
        os_name: state.platform.os_name().to_string(),
        market_meta,
        active_build,
    }
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> SettingsPayload {
    build_settings_payload(&state)
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
    api_key: Option<String>,
) -> Result<SettingsPayload, String> {
    let prev = state.storage.load_settings();
    state.storage.save_settings(&settings)?;

    if let Some(key) = api_key {
        save_api_key(&key)?;
    }

    if prev.hotkey != settings.hotkey || prev.passive_hotkey != settings.passive_hotkey {
        register_hotkeys(&app, &settings.hotkey, &settings.passive_hotkey)?;
    }

    Ok(build_settings_payload(&state))
}

#[tauri::command]
async fn sync_market(
    state: State<'_, AppState>,
    force: bool,
) -> Result<MarketSyncInfo, String> {
    let settings = state.storage.load_settings();
    state
        .market
        .ensure_synced(&state.storage, &settings.league, force)
        .await
}

#[tauri::command]
async fn fetch_leagues(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    state.market.fetch_leagues().await
}

#[tauri::command]
async fn test_ai_connection(
    state: State<'_, AppState>,
    base_url: String,
    model: String,
    api_key: Option<String>,
) -> Result<String, String> {
    let stored = load_api_key();
    let effective = api_key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .or(stored.as_deref());
    state
        .ai
        .test_connection(&base_url, &model, effective)
        .await
}

#[tauri::command]
async fn fetch_ai_models(
    state: State<'_, AppState>,
    base_url: String,
    api_key: Option<String>,
    current_model: Option<String>,
) -> Result<AiModelsResult, String> {
    let stored = load_api_key();
    let effective = api_key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .or(stored.as_deref());
    state
        .ai
        .fetch_models(&base_url, effective, current_model.as_deref())
        .await
}

#[tauri::command]
async fn evaluate_raw_item(
    app: AppHandle,
    state: State<'_, AppState>,
    raw_text: String,
    show_overlay: bool,
) -> Result<CheckResult, String> {
    let settings = state.storage.load_settings();
    let result = run_item_evaluation(&state, &raw_text).await?;
    if !result.craft_steps.is_empty() {
        let _ = app.emit_to("settings", "craft-log:updated", ());
    }

    if show_overlay {
        position_and_show_overlay(&app, state.platform.as_ref().as_ref());
        let _ = app.emit_to(
            "overlay",
            "overlay:event",
            OverlayEvent::Result {
                result: Box::new(result.clone()),
                auto_hide_seconds: settings.auto_hide_seconds,
                min_value_exalted: settings.min_value_exalted,
            },
        );
    }

    Ok(result)
}

#[tauri::command]
async fn import_pob2_build(
    state: State<'_, AppState>,
    input: String,
) -> Result<BuildContext, String> {
    let build = import_pob2(&input).await?;
    save_active_build(&state.storage, &build)?;
    Ok(build)
}

#[tauri::command]
fn clear_active_build(state: State<'_, AppState>) -> Result<(), String> {
    clear_build_in_db(&state.storage)
}

#[tauri::command]
async fn ggg_oauth_connect(
    state: State<'_, AppState>,
    client_id: String,
) -> Result<Vec<GggCharacterSummary>, String> {
    let mut cfg = state.storage.load_settings();
    cfg.ggg_client_id = client_id.trim().to_string();
    state.storage.save_settings(&cfg)?;
    authorize_with_pkce(&cfg.ggg_client_id).await
}

#[tauri::command]
async fn ggg_list_characters(
    state: State<'_, AppState>,
) -> Result<Vec<GggCharacterSummary>, String> {
    let cfg = state.storage.load_settings();
    list_characters(&cfg.ggg_client_id).await
}

#[tauri::command]
async fn ggg_refresh_character(
    state: State<'_, AppState>,
    character_name: String,
) -> Result<BuildContext, String> {
    let mut cfg = state.storage.load_settings();
    cfg.ggg_character_name = character_name.trim().to_string();
    state.storage.save_settings(&cfg)?;

    let build = fetch_character_build(&cfg.ggg_client_id, &cfg.ggg_character_name).await?;
    save_active_build(&state.storage, &build)?;
    Ok(build)
}

#[tauri::command]
async fn search_trade_similar(
    state: State<'_, AppState>,
    item: ParsedItem,
    selected_mods: Vec<String>,
    status_option: Option<String>,
    this_base_only: Option<bool>,
) -> Result<TradeEstimate, String> {
    let mut settings = state.storage.load_settings();
    let effective_status = if let Some(ref st) = status_option {
        let norm = market::trade_api::normalize_trade_status(st).to_string();
        // Do not overwrite user's global Instant Buyout default when searching Currency in `available` mode.
        if item.rarity != parser::ItemRarity::Currency && settings.trade_status != norm {
            settings.trade_status = norm.clone();
            let _ = state.storage.save_settings(&settings);
        }
        norm
    } else if item.rarity == parser::ItemRarity::Currency {
        "available".to_string()
    } else {
        market::trade_api::normalize_trade_status(&settings.trade_status).to_string()
    };
    let base_only = this_base_only.unwrap_or(false);
    let div_rate = state
        .storage
        .market_meta(&settings.league)
        .map(|m| m.divine_to_exalted)
        .unwrap_or(150.0);

    let res = state
        .trade
        .search_similar(
            &state.storage,
            &settings.league,
            &item,
            &selected_mods,
            settings.trade_tolerance_pct,
            div_rate,
            &effective_status,
            base_only,
        )
        .await;

    if settings.enable_eval_log {
        let log_entry = match &res {
            Ok(est) => serde_json::json!({
                "kind": "trade",
                "app_version": env!("CARGO_PKG_VERSION"),
                "ts": chrono::Utc::now().to_rfc3339(),
                "item_name": item.name,
                "item_class": item.item_class,
                "rarity": item.rarity,
                "selected_mods": selected_mods,
                "base_filters": est.base_filters,
                "status_option": est.status_option,
                "this_base_only": est.this_base_only,
                "total_matches": est.total_matches,
                "sample_count": est.sample_count,
                "min_exalted": est.min_exalted,
                "median_exalted": est.median_exalted,
                "max_exalted": est.max_exalted,
                "matched_mods": est.matched_mods,
                "trade_url": est.trade_url,
            }),
            Err(err) => serde_json::json!({
                "kind": "trade_error",
                "app_version": env!("CARGO_PKG_VERSION"),
                "ts": chrono::Utc::now().to_rfc3339(),
                "item_name": item.name,
                "item_class": item.item_class,
                "rarity": item.rarity,
                "selected_mods": selected_mods,
                "error": err,
            }),
        };
        state.storage.append_eval_log(&log_entry);
    }

    if settings.send_anomaly_reports {
        if let Ok(est) = &res {
            let app_ver = env!("CARGO_PKG_VERSION").to_string();
            // Selected mods missing from the Trade API stat index (skip local weapon mods & unique prose lines)
            let unmatched: Vec<&String> = selected_mods
                .iter()
                .filter(|m| {
                    let low = m.to_lowercase();
                    !est.matched_mods.contains(*m)
                        && !(item.rarity == parser::ItemRarity::Unique && m.len() > 80)
                        && !(item.weapon_stats.is_some()
                            && (low.contains("добавляет ")
                                || low.contains("adds ")
                                || low.contains("физического урона")
                                || low.contains("physical damage")
                                || low.contains("шанса критического")
                                || low.contains("critical hit chance")
                                || low.contains("скорости атаки")
                                || low.contains("attack speed")))
                })
                .collect();
            if !unmatched.is_empty() {
                send_anomaly_async(
                    &state,
                    app_ver.clone(),
                    "unmatched_trade_mod",
                    format!("unmatched:{:?}", unmatched),
                    serde_json::json!({
                        "item_name": item.name,
                        "item_class": item.item_class,
                        "locale": item.locale,
                        "unmatched_mods": unmatched,
                    }),
                );
            }

            // Large gap between local score and live Trade median on endgame rares
            if item.rarity == parser::ItemRarity::Rare && item.item_level.unwrap_or(75) >= 65 {
                let rep = parser::scorer::score_rare_item(&item);
                let underpriced = rep.score < 40 && est.total_matches >= 5 && est.median_exalted >= 12.0;
                let overpriced = rep.score >= 82 && est.total_matches >= 50 && est.median_exalted <= 1.5;
                if underpriced || overpriced {
                    send_anomaly_async(
                        &state,
                        app_ver,
                        "score_vs_trade",
                        format!("mismatch:{}:{}", item.name, rep.score),
                        serde_json::json!({
                            "direction": if underpriced { "underpriced" } else { "overpriced" },
                            "item_name": item.name,
                            "item_class": item.item_class,
                            "ilvl": item.item_level,
                            "score": rep.score,
                            "grade": rep.grade,
                            "trade_median_ex": est.median_exalted,
                            "trade_lots": est.total_matches,
                            "selected_mods": selected_mods,
                            "raw_clipboard": item.raw_text,
                        }),
                    );
                }
            }
        }
    }

    res
}

#[derive(Debug, Clone, Deserialize)]
struct FlagPayload {
    item_name: String,
    base_type: String,
    item_class: String,
    rarity: String,
    locale: String,
    verdict_action: String,
    score: Option<u8>,
    summary: String,
    #[serde(default)]
    engine: Option<String>,
    #[serde(default)]
    price_info: Option<String>,
    #[serde(default)]
    trade_url: Option<String>,
    #[serde(default)]
    breakdown: Option<String>,
    raw_clipboard: String,
}

#[tauri::command]
fn flag_eval_item(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: FlagPayload,
) -> Result<(), String> {
    let app_version = app.package_info().version.to_string();
    let league = state.storage.load_settings().league;
    let entry = serde_json::json!({
        "kind": "flag",
        "ts": chrono::Utc::now().to_rfc3339(),
        "app_version": app_version,
        "league": league,
        "item_name": payload.item_name,
        "base_type": payload.base_type,
        "item_class": payload.item_class,
        "rarity": payload.rarity,
        "locale": payload.locale,
        "verdict_action": payload.verdict_action,
        "score": payload.score,
        "summary": payload.summary,
        "engine": payload.engine,
        "price_info": payload.price_info,
        "trade_url": payload.trade_url,
        "breakdown": payload.breakdown,
        "raw_clipboard": payload.raw_clipboard,
    });
    state.storage.append_eval_log(&entry);

    if !FEEDBACK_ENDPOINT.is_empty() {
        let url = format!("{}/v1/flag", FEEDBACK_ENDPOINT.trim_end_matches('/'));
        let body = entry;
        tauri::async_runtime::spawn(async move {
            let Ok(client) = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(5))
                .build()
            else {
                return;
            };
            let _ = client.post(url).json(&body).send().await;
        });
    }
    Ok(())
}

#[tauri::command]
async fn ask_ai_for_item(
    state: State<'_, AppState>,
    item: ParsedItem,
    market_price: Option<CachedPrice>,
    divine_to_exalted: Option<f64>,
    trade_estimate: Option<TradeEstimate>,
) -> Result<AskAiResult, String> {
    let settings = state.storage.load_settings();
    let api_key = load_api_key();
    let lang = resolve_response_lang(&settings, Some(item.locale));
    let active_build = load_active_build(&state.storage);
    let build_fit = active_build
        .as_ref()
        .map(|b| evaluate_build_fit(&item, b, lang))
        .filter(|fit| !fit.notes.is_empty());

    let res = state
        .ai
        .ask_on_demand(
            &settings,
            api_key.as_deref(),
            FEEDBACK_ENDPOINT,
            &item,
            market_price.as_ref(),
            divine_to_exalted,
            trade_estimate.as_ref(),
            active_build.as_ref(),
            build_fit.as_ref(),
            lang,
        )
        .await?;

    if settings.enable_eval_log {
        let log_entry = serde_json::json!({
            "kind": "ai",
            "app_version": env!("CARGO_PKG_VERSION"),
            "ts": chrono::Utc::now().to_rfc3339(),
            "item_name": item.name,
            "item_class": item.item_class,
            "rarity": item.rarity,
            "latency_ms": res.latency_ms,
            "model_used": res.verdict.model_used,
            "action": res.verdict.action,
            "local_score": res.verdict.local_score,
            "summary": res.verdict.summary,
            "had_trade": trade_estimate.is_some(),
        });
        state.storage.append_eval_log(&log_entry);
    }

    if settings.send_anomaly_reports {
        if let Some(score) = res.verdict.local_score {
            let local_trash_ai_good = score < 38
                && matches!(
                    res.verdict.action,
                    ai::VerdictAction::Sell | ai::VerdictAction::Craft
                );
            let local_high_ai_trash =
                score >= 68 && matches!(res.verdict.action, ai::VerdictAction::Trash);
            if local_trash_ai_good || local_high_ai_trash {
                let app_ver = env!("CARGO_PKG_VERSION").to_string();
                send_anomaly_async(
                    &state,
                    app_ver,
                    "ai_vs_local",
                    format!("ai_vs_local:{}:{:?}:{}", item.name, res.verdict.action, score),
                    serde_json::json!({
                        "item_name": item.name,
                        "item_class": item.item_class,
                        "rarity": item.rarity,
                        "local_score": score,
                        "ai_action": res.verdict.action,
                        "ai_summary": res.verdict.summary,
                        "model_used": res.verdict.model_used,
                        "raw_clipboard": item.raw_text,
                    }),
                );
            }
        }
    }

    Ok(res)
}

#[tauri::command]
fn get_trade_cooldown_secs(state: State<'_, AppState>) -> u64 {
    state.trade.active_cooldown_secs().unwrap_or(0)
}

#[tauri::command]
fn get_eval_log_path(state: State<'_, AppState>) -> String {
    state.storage.eval_log_path().to_string_lossy().to_string()
}

#[tauri::command]
async fn evaluate_passive_text(
    app: AppHandle,
    state: State<'_, AppState>,
    input: String,
    show_overlay: bool,
) -> Result<PassiveCheckResult, String> {
    let settings = state.storage.load_settings();
    let api_key = load_api_key();
    let build = load_active_build(&state.storage);
    let lang = resolve_response_lang(&settings, None);

    let result = analyze_passive_from_text(
        &input,
        &settings,
        api_key.as_deref(),
        build.as_ref(),
        &state.ai,
        lang,
    )
    .await?;

    if show_overlay {
        position_and_show_overlay(&app, state.platform.as_ref().as_ref());
        let _ = app.emit_to(
            "overlay",
            "overlay:event",
            OverlayEvent::Passive {
                result: Box::new(result.clone()),
                auto_hide_seconds: settings.auto_hide_seconds,
            },
        );
    }

    Ok(result)
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    open_external_url(&url)
}

#[tauri::command]
fn hide_overlay(app: AppHandle, state: State<'_, AppState>) {
    state
        .overlay_dismiss_gen
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if let Ok(mut guard) = state.last_overlay_event.lock() {
        *guard = None;
    }
    if let Some(win) = app.get_webview_window("overlay") {
        let _ = win.hide();
    }
}

#[tauri::command]
fn get_last_overlay_event(state: State<'_, AppState>) -> Option<OverlayEvent> {
    state
        .last_overlay_event
        .lock()
        .ok()
        .and_then(|g| g.clone())
}

#[tauri::command]
fn set_overlay_pinned(state: State<'_, AppState>, pinned: bool) {
    state
        .overlay_pinned
        .store(pinned, std::sync::atomic::Ordering::SeqCst);
}

#[tauri::command]
fn open_settings(app: AppHandle) -> Result<(), String> {
    open_settings_window(&app)
}

#[tauri::command]
fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
fn clear_cache(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.storage.clear_caches()?;
    state.trade.clear_cache();
    state
        .recent_crafts
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
    state
        .craft_sessions
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
    state
        .sent_anomalies
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
    *state
        .last_overlay_event
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
    let _ = app.emit_to("overlay", "cache:cleared", ());
    let _ = app.emit_to("settings", "craft-log:updated", ());
    Ok(())
}

#[tauri::command]
fn get_craft_log(state: State<'_, AppState>) -> Vec<parser::scorer::CraftSessionLog> {
    let now_ts = chrono::Utc::now().timestamp();
    let mut sessions = state.craft_sessions.lock().unwrap_or_else(|e| e.into_inner());
    sessions.retain(|s| now_ts.saturating_sub(s.updated_at) < 3600);
    sessions.iter().cloned().collect()
}

#[tauri::command]
fn clear_craft_log(app: AppHandle, state: State<'_, AppState>) {
    state
        .craft_sessions
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
    state
        .recent_crafts
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
    let _ = app.emit_to("settings", "craft-log:updated", ());
    let _ = app.emit_to("overlay", "craft-log:updated", ());
}

#[tauri::command]
async fn check_for_update(app: AppHandle) -> Result<UpdateCheckResult, String> {
    let current_version = app.package_info().version.to_string();
    let updater = app
        .updater()
        .map_err(|e| format!("Updater init error: {e}"))?;

    match updater.check().await {
        Ok(Some(update)) => Ok(UpdateCheckResult {
            current_version,
            available: true,
            version: Some(update.version),
            body: update.body,
            configured: true,
        }),
        Ok(None) => Ok(UpdateCheckResult {
            current_version,
            available: false,
            version: None,
            body: None,
            configured: true,
        }),
        Err(err) => {
            let msg = err.to_string();
            // Graceful handling before the first GitHub Release / custom update server is live
            if msg.contains("404") || msg.contains("OWNER") {
                Ok(UpdateCheckResult {
                    current_version,
                    available: false,
                    version: None,
                    body: None,
                    configured: false,
                })
            } else {
                Err(format!("Update check failed: {msg}"))
            }
        }
    }
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    let updater = app
        .updater()
        .map_err(|e| format!("Updater init error: {e}"))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|e| format!("Update check failed: {e}"))?
    else {
        return Err("Already up to date".to_string());
    };

    let progress_app = app.clone();
    let mut downloaded: usize = 0;
    update
        .download_and_install(
            move |chunk_len, content_len| {
                downloaded += chunk_len;
                let _ = progress_app.emit_to(
                    "settings",
                    "updater:progress",
                    serde_json::json!({
                        "downloaded": downloaded,
                        "total": content_len,
                    }),
                );
            },
            || {},
        )
        .await
        .map_err(|e| format!("Update install failed: {e}"))?;

    app.restart();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Dispatch off the synchronous Windows WM_COPYDATA callback to avoid COM/WebView2 deadlock.
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                let _ = open_settings_window(&handle);
            });
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data dir");
            let crash_log_path = data_dir.join("crash.log");
            let prev_hook = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&crash_log_path)
                {
                    let _ = writeln!(f, "[{}] PANIC: {}", chrono::Utc::now().to_rfc3339(), info);
                }
                prev_hook(info);
            }));
            let db_path = data_dir.join("poe2_assistant.db");
            let storage = Arc::new(Storage::open(db_path).expect("failed to open SQLite"));
            let market = Arc::new(MarketService::new());
            let trade = Arc::new(TradeApiClient::new());
            let ai = Arc::new(AiClient::new());
            let platform = Arc::new(create_platform_adapter());

            let initial_settings = storage.load_settings();

            if let Some(overlay) = app.get_webview_window("overlay") {
                platform.apply_overlay_no_activate(&overlay);
            }

            if let Err(err) = register_hotkeys(
                app.handle(),
                &initial_settings.hotkey,
                &initial_settings.passive_hotkey,
            ) {
                eprintln!("[hotkey warning] {err}");
            }

            let settings_item = MenuItem::with_id(app, "settings", "Settings / Настройки", true, None::<&str>)?;
            let sync_item = MenuItem::with_id(app, "sync", "Sync Prices / Обновить цены", true, None::<&str>)?;
            let hide_item = MenuItem::with_id(app, "hide", "Hide Overlay / Скрыть оверлей", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit / Выход", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&settings_item, &sync_item, &hide_item, &quit_item])?;

            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("PoE2 AI Assistant")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "settings" => {
                        let _ = open_settings_window(app);
                    }
                    "sync" => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let st = handle.state::<AppState>();
                            let cfg = st.storage.load_settings();
                            let _ = st.market.ensure_synced(&st.storage, &cfg.league, true).await;
                        });
                    }
                    "hide" => {
                        if let Some(win) = app.get_webview_window("overlay") {
                            let _ = win.hide();
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let _ = open_settings_window(tray.app_handle());
                    }
                })
                .build(app)?;

            app.manage(AppState {
                storage: storage.clone(),
                market: market.clone(),
                trade,
                ai,
                platform,
                sent_anomalies: Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
                recent_crafts: Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new())),
                craft_sessions: Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new())),
                last_overlay_event: Arc::new(std::sync::Mutex::new(None)),
                overlay_pinned: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                overlay_dismiss_gen: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            });

            let league_bg = initial_settings.league.clone();
            tauri::async_runtime::spawn(async move {
                let _ = market.ensure_synced(&storage, &league_bg, false).await;
            });

            let _ = open_settings_window(app.handle());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            sync_market,
            fetch_leagues,
            test_ai_connection,
            fetch_ai_models,
            evaluate_raw_item,
            import_pob2_build,
            clear_active_build,
            ggg_oauth_connect,
            ggg_list_characters,
            ggg_refresh_character,
            search_trade_similar,
            ask_ai_for_item,
            get_trade_cooldown_secs,
            flag_eval_item,
            get_eval_log_path,
            evaluate_passive_text,
            open_url,
            hide_overlay,
            get_last_overlay_event,
            set_overlay_pinned,
            open_settings,
            get_app_version,
            clear_cache,
            get_craft_log,
            clear_craft_log,
            check_for_update,
            install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PoE2 AI Assistant");
}
