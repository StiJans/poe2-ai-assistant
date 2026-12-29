use crate::parser::locale::item_class_to_poe2db_slug;
use crate::parser::{GameLocale, ItemRarity, ParsedItem};
use crate::storage::Storage;
use chrono::Utc;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TRADE_USER_AGENT: &str = concat!(
    "PoE2-AI-Assistant/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/StiJans/poe2-ai-assistant)"
);
const STATS_CACHE_TTL: i64 = 86_400; // 24 hours
const TRADE_QUERY_CACHE_TTL: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeListingSummary {
    pub price_amount: f64,
    pub price_currency: String,
    pub exalted_equivalent: f64,
    pub indexed: String,
    pub status: String, // "instant" | "online" | "afk"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ilvl: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub corrupted: bool,
    #[serde(default)]
    pub sockets: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_enchant: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeEstimate {
    pub query_id: String,
    pub trade_url: String,
    pub total_matches: usize,
    pub sample_count: usize,
    pub trimmed_outliers: usize,
    pub min_exalted: f64,
    pub median_exalted: f64,
    pub max_exalted: f64,
    pub matched_mods: Vec<String>,
    #[serde(default)]
    pub base_filters: Vec<String>,
    #[serde(default)]
    pub status_option: String,
    #[serde(default)]
    pub this_base_only: bool,
    pub listings: Vec<TradeListingSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StatCacheBlob {
    updated_at: i64,
    /// Normalized template -> list of matching PoE 2 trade stat IDs (handles duplicate & local/global IDs)
    entries: HashMap<String, Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct TradeStatsResponse {
    result: Vec<TradeStatGroup>,
}

#[derive(Debug, Deserialize)]
struct TradeStatGroup {
    #[serde(default)]
    id: String,
    #[serde(default)]
    entries: Vec<TradeStatEntry>,
}

#[derive(Debug, Deserialize)]
struct TradeStatEntry {
    id: String,
    text: String,
}

#[derive(Debug, Deserialize)]
struct TradeSearchResponse {
    id: String,
    #[serde(default)]
    result: Vec<String>,
    #[serde(default)]
    total: usize,
}

#[derive(Debug, Deserialize)]
struct TradeFetchItem {
    listing: Option<TradeFetchListing>,
    #[serde(default)]
    item: Option<TradeFetchItemDetails>,
}

#[derive(Debug, Deserialize, Default)]
struct TradeFetchItemDetails {
    #[serde(default)]
    ilvl: Option<u32>,
    #[serde(default)]
    corrupted: Option<bool>,
    #[serde(default)]
    sockets: Option<Vec<Value>>,
    #[serde(default, rename = "enchantMods")]
    enchant_mods: Option<Vec<Value>>,
}

#[derive(Debug, Deserialize)]
struct TradeFetchListing {
    #[serde(default)]
    indexed: Option<String>,
    price: Option<TradePrice>,
    account: Option<TradeAccount>,
    #[serde(default)]
    fee: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct TradePrice {
    amount: f64,
    currency: String,
}

#[derive(Debug, Deserialize)]
struct TradeAccount {
    #[serde(default)]
    online: Option<Value>,
}

struct RateLimiter {
    next_allowed: Instant,
    cooldown_until: Instant,
    search_rules: Vec<(usize, u64)>,
    search_hits: VecDeque<Instant>,
    cache: HashMap<String, (Instant, TradeEstimate)>,
}

pub struct TradeApiClient {
    http: Client,
    limiter: Mutex<RateLimiter>,
}

impl TradeApiClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .user_agent(TRADE_USER_AGENT)
            .timeout(Duration::from_secs(12))
            .gzip(true)
            .build()
            .expect("failed to build trade reqwest client");

        let now = Instant::now();
        Self {
            http,
            limiter: Mutex::new(RateLimiter {
                next_allowed: now,
                cooldown_until: now,
                search_rules: vec![(5, 10), (12, 60), (15, 300)],
                search_hits: VecDeque::new(),
                cache: HashMap::new(),
            }),
        }
    }

    fn cache_get(&self, key: &str) -> Option<TradeEstimate> {
        let guard = self.limiter.lock().unwrap_or_else(|e| e.into_inner());
        let (ts, est) = guard.cache.get(key)?;
        if ts.elapsed() < TRADE_QUERY_CACHE_TTL {
            Some(est.clone())
        } else {
            None
        }
    }

    /// Clears the in-memory Trade search result cache without resetting GGG rate-limit windows.
    pub fn clear_cache(&self) {
        let mut guard = self.limiter.lock().unwrap_or_else(|e| e.into_inner());
        guard.cache.clear();
    }

    fn cache_put(&self, key: String, est: TradeEstimate) {
        let mut guard = self.limiter.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        guard
            .cache
            .retain(|_, (ts, _)| now.saturating_duration_since(*ts) < TRADE_QUERY_CACHE_TTL);
        if guard.cache.len() >= 64 {
            if let Some(oldest_k) = guard
                .cache
                .iter()
                .min_by_key(|(_, (ts, _))| *ts)
                .map(|(k, _)| k.clone())
            {
                guard.cache.remove(&oldest_k);
            }
        }
        guard.cache.insert(key, (now, est));
    }

    /// Enforces sliding-window search buckets before sending POST /trade2/search so we pause
    /// briefly until a slot frees instead of tripping a 600s GGG penalty.
    async fn wait_search_slot(&self, locale: GameLocale) -> Result<(), String> {
        let wait_dur = {
            let mut guard = self.limiter.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            if guard.cooldown_until > now {
                let rem = (guard.cooldown_until - now).as_secs().max(1);
                return Err(match locale {
                    GameLocale::Ru => format!("Лимит Trade API: подождите {rem} сек."),
                    GameLocale::En => format!("Trade API cooldown: wait {rem}s."),
                });
            }

            let max_period = guard
                .search_rules
                .iter()
                .map(|(_, p)| *p)
                .max()
                .unwrap_or(300);
            while let Some(front) = guard.search_hits.front() {
                if now.saturating_duration_since(*front) >= Duration::from_secs(max_period + 5) {
                    guard.search_hits.pop_front();
                } else {
                    break;
                }
            }

            let mut block_until: Option<Instant> = None;
            for &(max_hits, period_secs) in &guard.search_rules {
                let window = Duration::from_secs(period_secs);
                let safe_cap = max_hits.saturating_sub(1).max(1);
                let mut count = 0usize;
                let mut oldest_in_window: Option<Instant> = None;
                for &t in &guard.search_hits {
                    if now.saturating_duration_since(t) < window {
                        count += 1;
                        if oldest_in_window.is_none() {
                            oldest_in_window = Some(t);
                        }
                    }
                }
                if count >= safe_cap {
                    if let Some(oldest) = oldest_in_window {
                        let unlock = oldest + Duration::from_secs(period_secs + 2);
                        block_until = Some(block_until.map_or(unlock, |b| b.max(unlock)));
                    }
                }
            }

            if let Some(until) = block_until {
                if until > now {
                    guard.cooldown_until = guard.cooldown_until.max(until);
                    let rem = (until - now).as_secs().max(1);
                    return Err(match locale {
                        GameLocale::Ru => format!("Пауза лимита Trade: {rem} сек."),
                        GameLocale::En => format!("Trade rate-limit pause: {rem}s."),
                    });
                }
            }

            let target = if guard.next_allowed > now {
                guard.next_allowed
            } else {
                now
            };
            guard.next_allowed = target + Duration::from_millis(900);
            guard.search_hits.push_back(target);
            target.saturating_duration_since(now)
        };
        if !wait_dur.is_zero() {
            tokio::time::sleep(wait_dur).await;
        }
        Ok(())
    }

    /// Returns remaining cooldown seconds when GGG rate limiting is active.
    pub fn active_cooldown_secs(&self) -> Option<u64> {
        let guard = self.limiter.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if guard.cooldown_until > now {
            let rem = (guard.cooldown_until - now).as_secs().max(1);
            Some(rem)
        } else {
            None
        }
    }

    /// Serializes requests to respect GGG rate limits and fails fast during 429 cooldowns.
    async fn wait_rate_limit(&self, locale: GameLocale) -> Result<(), String> {
        let wait_dur = {
            let mut guard = self.limiter.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            if guard.cooldown_until > now {
                let rem = (guard.cooldown_until - now).as_secs().max(1);
                return Err(match locale {
                    GameLocale::Ru => format!("Лимит Trade API: подождите {rem} сек."),
                    GameLocale::En => format!("Trade API rate limit cooldown: wait {rem}s."),
                });
            }
            let target = if guard.next_allowed > now {
                guard.next_allowed
            } else {
                now
            };
            // Reserve the next slot immediately under lock to prevent concurrent bursts
            guard.next_allowed = target + Duration::from_millis(900);
            target.saturating_duration_since(now)
        };
        if !wait_dur.is_zero() {
            tokio::time::sleep(wait_dur).await;
        }
        Ok(())
    }

    /// Updates pacing & 429 cooldown dynamically from GGG's `X-Rate-Limit-Ip` / `Retry-After` headers.
    fn record_rate_limit_headers(
        &self,
        headers: &reqwest::header::HeaderMap,
        is_429: bool,
        is_search: bool,
    ) {
        let mut pacing_delay = Duration::from_millis(850);
        let mut penalty_secs: u64 = 0;
        let mut parsed_rules: Vec<(usize, u64)> = Vec::new();

        if let Some(retry_after) = headers
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
        {
            penalty_secs = penalty_secs.max(retry_after.min(600) + 2);
        } else if is_429 {
            penalty_secs = 30;
        }

        // Follow GGG Developer Docs: read dynamic rule names from `X-Rate-Limit-Rules` (defaulting to "ip").
        let rule_names: Vec<String> = headers
            .get("x-rate-limit-rules")
            .and_then(|v| v.to_str().ok())
            .map(|raw| {
                raw.split(',')
                    .map(|s| s.trim().to_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .filter(|v: &Vec<String>| !v.is_empty())
            .unwrap_or_else(|| vec!["ip".to_string()]);

        for rule_name in rule_names {
            let lim_hdr = format!("x-rate-limit-{rule_name}");
            let state_hdr = format!("x-rate-limit-{rule_name}-state");
            if let (Some(rules_raw), Some(state_raw)) = (
                headers.get(&lim_hdr).and_then(|v| v.to_str().ok()),
                headers.get(&state_hdr).and_then(|v| v.to_str().ok()),
            ) {
                // Format: "5:10:60,15:60:120" -> hits:period:penalty
                for (rule, state) in rules_raw.split(',').zip(state_raw.split(',')) {
                    let r_parts: Vec<u64> = rule.split(':').filter_map(|p| p.parse().ok()).collect();
                    let s_parts: Vec<u64> = state.split(':').filter_map(|p| p.parse().ok()).collect();
                    if s_parts.len() >= 3 && s_parts[2] > 0 {
                        penalty_secs = penalty_secs.max(s_parts[2].min(600) + 2);
                    }
                    if r_parts.len() >= 2 && r_parts[0] > 0 && r_parts[1] > 0 && rule_name == "ip" {
                        parsed_rules.push((r_parts[0] as usize, r_parts[1]));
                    }
                    if r_parts.len() >= 2 && !s_parts.is_empty() {
                        let max_hits = r_parts[0];
                        let period_secs = r_parts[1];
                        let cur_hits = s_parts[0];
                        if cur_hits >= max_hits {
                            let pause = (period_secs / max_hits.max(1)).clamp(8, 30);
                            penalty_secs = penalty_secs.max(pause);
                        } else if cur_hits + 1 >= max_hits {
                            let gap = (period_secs / max_hits.max(1)).clamp(3, 10);
                            pacing_delay = pacing_delay.max(Duration::from_secs(gap));
                        }
                    }
                }
            }
        }

        let mut guard = self.limiter.lock().unwrap_or_else(|e| e.into_inner());
        if is_search && !parsed_rules.is_empty() {
            guard.search_rules = parsed_rules;
        }
        let now = Instant::now();
        if penalty_secs > 0 {
            let until = now + Duration::from_secs(penalty_secs);
            guard.cooldown_until = guard.cooldown_until.max(until);
            guard.next_allowed = guard.next_allowed.max(until);
        } else {
            guard.next_allowed = guard.next_allowed.max(now + pacing_delay);
        }
    }

    /// Loads & caches official PoE 2 trade stat templates (EN or RU) in SQLite for 24h.
    async fn load_stat_map(
        &self,
        storage: &Storage,
        locale: GameLocale,
    ) -> Result<HashMap<String, Vec<String>>, String> {
        let cache_key = match locale {
            GameLocale::En => "trade2_stats_v5_en",
            GameLocale::Ru => "trade2_stats_v5_ru",
        };

        if let Some(raw) = storage.get_kv(cache_key) {
            if let Ok(blob) = serde_json::from_str::<StatCacheBlob>(&raw) {
                if Utc::now().timestamp() - blob.updated_at < STATS_CACHE_TTL
                    && !blob.entries.is_empty()
                {
                    return Ok(blob.entries);
                }
            }
        }

        let host = match locale {
            GameLocale::En => "https://www.pathofexile.com",
            GameLocale::Ru => "https://ru.pathofexile.com",
        };
        let url = format!("{host}/api/trade2/data/stats");

        self.wait_rate_limit(locale).await?;
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Failed to fetch PoE 2 trade stats: {e}"))?;
        let is_429 = resp.status().as_u16() == 429;
        self.record_rate_limit_headers(resp.headers(), is_429, false);

        if !resp.status().is_success() {
            return Err(format!("Trade2 stats HTTP {}", resp.status()));
        }

        let parsed: TradeStatsResponse = resp
            .json()
            .await
            .map_err(|e| format!("Invalid trade2 stats JSON: {e}"))?;

        let mut entries: HashMap<String, Vec<String>> = HashMap::with_capacity(8000);
        let push_id = |map: &mut HashMap<String, Vec<String>>, key: String, id: &str| {
            if key.is_empty() {
                return;
            }
            let list = map.entry(key).or_default();
            if list.len() < 6 && !list.iter().any(|existing| existing == id) {
                list.push(id.to_string());
            }
        };

        // Pass 1: Explicit stats (collect all duplicate IDs and stripped `(local)` / `(локальное)` variants)
        for group in &parsed.result {
            if group.id != "explicit" {
                continue;
            }
            for entry in &group.entries {
                let norm = normalize_mod_template(&entry.text);
                let alt = strip_leading_plus(&norm);
                push_id(&mut entries, norm.clone(), &entry.id);
                if alt != norm {
                    push_id(&mut entries, alt, &entry.id);
                }
                if let Some(stripped) = strip_local_suffix(&norm) {
                    let stripped_alt = strip_leading_plus(stripped);
                    push_id(&mut entries, stripped.to_string(), &entry.id);
                    if stripped_alt != stripped {
                        push_id(&mut entries, stripped_alt, &entry.id);
                    }
                }
            }
        }

        // Pass 2: Implicit stats stored under `imp:` prefix, plus fallback into main map if absent
        for group in &parsed.result {
            if group.id != "implicit" {
                continue;
            }
            for entry in &group.entries {
                let norm = normalize_mod_template(&entry.text);
                let alt = strip_leading_plus(&norm);
                push_id(&mut entries, format!("imp:{norm}"), &entry.id);
                if alt != norm {
                    push_id(&mut entries, format!("imp:{alt}"), &entry.id);
                }
                entries
                    .entry(norm.clone())
                    .or_insert_with(|| vec![entry.id.clone()]);
                if alt != norm {
                    entries
                        .entry(alt)
                        .or_insert_with(|| vec![entry.id.clone()]);
                }
            }
        }

        // Pass 2b: Enchant stats stored under `enc:` prefix (e.g. `Allocates <Notable>` on
        // Distorted/Anointed Amulets where `explicit` already claims the same text for Megalomaniac)
        for group in &parsed.result {
            if group.id != "enchant" {
                continue;
            }
            for entry in &group.entries {
                let norm = normalize_mod_template(&entry.text);
                let alt = strip_leading_plus(&norm);
                push_id(&mut entries, format!("enc:{norm}"), &entry.id);
                if alt != norm {
                    push_id(&mut entries, format!("enc:{alt}"), &entry.id);
                }
                entries
                    .entry(norm.clone())
                    .or_insert_with(|| vec![entry.id.clone()]);
                if alt != norm {
                    entries
                        .entry(alt)
                        .or_insert_with(|| vec![entry.id.clone()]);
                }
            }
        }

        // Pass 3: Remaining groups (pseudo, fractured, rune, desecrated, etc.) only if unmapped
        for group in &parsed.result {
            if group.id == "explicit" || group.id == "implicit" || group.id == "enchant" {
                continue;
            }
            for entry in &group.entries {
                let norm = normalize_mod_template(&entry.text);
                let alt = strip_leading_plus(&norm);
                entries
                    .entry(norm.clone())
                    .or_insert_with(|| vec![entry.id.clone()]);
                if alt != norm {
                    entries
                        .entry(alt)
                        .or_insert_with(|| vec![entry.id.clone()]);
                }
            }
        }

        let blob = StatCacheBlob {
            updated_at: Utc::now().timestamp(),
            entries: entries.clone(),
        };
        if let Ok(json_str) = serde_json::to_string(&blob) {
            let _ = storage.set_kv(cache_key, &json_str);
        }

        Ok(entries)
    }

    /// Searches official PoE 2 Trade API for similar items using selected mod texts & tolerance.
    #[allow(clippy::too_many_arguments)]
    pub async fn search_similar(
        &self,
        storage: &Storage,
        league: &str,
        item: &ParsedItem,
        selected_mods: &[String],
        tolerance_pct: u8,
        divine_to_exalted: f64,
        status_option: &str,
        this_base_only: bool,
    ) -> Result<TradeEstimate, String> {
        let norm_status = normalize_trade_status(status_option);
        let stat_map = self
            .load_stat_map(storage, item.locale)
            .await
            .unwrap_or_default();

        let tol_mult = (100.0 - (tolerance_pct.min(50) as f64)) / 100.0;
        let is_rare_weapon = item.weapon_stats.is_some()
            && matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic);

        let mut and_filters: Vec<Value> = Vec::new();
        let mut or_groups: Vec<Value> = Vec::new();
        let mut matched_mods: Vec<String> = Vec::new();
        let mut seen_stat_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
        let is_non_unique_gear = matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic);

        // On Rare/Magic items, aggregate selected elemental resistances into official
        // `pseudo.pseudo_total_elemental_resistance` so Fire+Cold also matches Lightning+Fire,
        // and use `pseudo.pseudo_total_life` for flat Life so hybrid + Strength life matches too.
        let mut pseudo_ele_res_total: f64 = 0.0;
        let mut pseudo_ele_res_mods: Vec<String> = Vec::new();
        let mut pseudo_life_selected = false;
        let mut pseudo_life_mods: Vec<String> = Vec::new();

        for mod_text in selected_mods {
            // Local weapon damage rolls are already represented by `equipment_filters.dps`.
            if is_rare_weapon && is_local_weapon_damage_mod(mod_text) {
                continue;
            }
            if is_non_unique_gear {
                if let Some(res_eq) = elemental_resist_equivalent(mod_text) {
                    pseudo_ele_res_total += res_eq;
                    pseudo_ele_res_mods.push(mod_text.clone());
                    continue;
                }
                if is_flat_max_life_mod(mod_text) {
                    pseudo_life_selected = true;
                    pseudo_life_mods.push(mod_text.clone());
                    continue;
                }
            }

            let is_implicit_mod = item
                .mods
                .iter()
                .any(|m| m.kind == crate::parser::ModKind::Implicit && m.text == *mod_text);
            let is_enchant_mod = item
                .mods
                .iter()
                .any(|m| m.kind == crate::parser::ModKind::Enchant && m.text == *mod_text);
            if let Some(stat_ids) =
                lookup_stat_ids_with_kind(&stat_map, mod_text, is_implicit_mod, is_enchant_mod)
            {
                let dedup_key = stat_ids.join("|");
                if !seen_stat_keys.insert(dedup_key) {
                    // Already summed into the combined filter for this stat ID; mark as matched.
                    matched_mods.push(mod_text.clone());
                    continue;
                }
                // On Unique items, compute roll tolerance relative to the mod's actual roll span `(hi - lo)`
                // rather than absolute `-15%`, and keep exact values for top rolls (`>= 90%`) or overrolls.
                let matched_unique_mod = if item.rarity == ItemRarity::Unique {
                    item.mods.iter().find(|m| m.text == *mod_text)
                } else {
                    None
                };
                let is_exact_unique_top = matched_unique_mod
                    .is_some_and(|m| m.is_overroll || m.roll_pct.is_some_and(|p| p >= 90));
                let eff_mult = if is_exact_unique_top { 1.0 } else { tol_mult };

                // Sum duplicate explicit/hybrid mods that map to the same Trade stat ID (e.g. flat + hybrid Mana).
                let mut combined_single: f64 = 0.0;
                let mut single_hits: usize = 0;
                if is_non_unique_gear && !is_implicit_mod {
                    for m in &item.mods {
                        if matches!(
                            m.kind,
                            crate::parser::ModKind::Explicit
                                | crate::parser::ModKind::Fractured
                                | crate::parser::ModKind::Desecrated
                        )
                            && m.values.len() == 1
                            && lookup_stat_ids(&stat_map, &m.text, false) == Some(stat_ids)
                        {
                            combined_single += m.values[0];
                            single_hits += 1;
                        }
                    }
                }

                let nums = extract_mod_numbers(mod_text);
                let is_small_discrete = nums.len() == 1
                    && nums[0] > 0.0
                    && nums[0] <= 5.0
                    && (nums[0] - nums[0].round()).abs() < 0.001;
                let (min_val, max_val): (Option<f64>, Option<f64>) = if let Some(um) =
                    matched_unique_mod
                {
                    if nums.len() == 1 {
                        let val = nums[0];
                        if let Some((lo_n, hi_n, inverted)) =
                            um.roll_range.as_deref().and_then(parse_roll_range_bounds)
                        {
                            let span = (hi_n - lo_n).max(0.0);
                            if inverted {
                                // Inverted range (e.g. `19(20--10)% reduced`): lower is better -> filter by `max`.
                                let bound = if is_exact_unique_top {
                                    val
                                } else {
                                    (val + span * 0.10).ceil().min(hi_n)
                                };
                                (None, Some(bound))
                            } else {
                                let bound = if is_exact_unique_top {
                                    val
                                } else {
                                    (val - span * 0.10).floor().max(lo_n)
                                };
                                (Some(bound), None)
                            }
                        } else if is_exact_unique_top {
                            (Some(val), None)
                        } else if val > 0.0 {
                            (Some((val * eff_mult).floor().max(1.0)), None)
                        } else {
                            (None, None)
                        }
                    } else if nums.len() >= 2 {
                        (Some(((nums[0] + nums[1]) / 2.0 * eff_mult).floor()), None)
                    } else {
                        (None, None)
                    }
                } else if single_hits >= 2 && combined_single > 0.0 {
                    (Some((combined_single * eff_mult).floor().max(1.0)), None)
                } else if nums.len() >= 2 {
                    (Some(((nums[0] + nums[1]) / 2.0 * eff_mult).floor()), None)
                } else if is_small_discrete {
                    // Preserve exact small integer breakpoints (+2 Skills, 3 Charm Slots, +1 Arrow).
                    (Some(nums[0].round()), None)
                } else if nums.len() == 1 && nums[0] > 0.0 {
                    (Some((nums[0] * eff_mult).floor().max(1.0)), None)
                } else {
                    (None, None)
                };

                let build_stat_filter = |sid: &str| -> Value {
                    let mut f_obj = json!({ "id": sid });
                    if let Some(min) = min_val {
                        f_obj["value"] = json!({ "min": min });
                    } else if let Some(max) = max_val {
                        f_obj["value"] = json!({ "max": max });
                    }
                    f_obj
                };

                if stat_ids.len() == 1 {
                    and_filters.push(build_stat_filter(&stat_ids[0]));
                } else {
                    let group_filters: Vec<Value> = stat_ids
                        .iter()
                        .map(|sid| build_stat_filter(sid))
                        .collect();
                    or_groups.push(json!({
                        "type": "count",
                        "value": { "min": 1 },
                        "filters": group_filters
                    }));
                }
                matched_mods.push(mod_text.clone());
            }
        }

        if pseudo_ele_res_total > 0.0 {
            // Include the base Implicit elemental resistance (e.g. +23% Topaz Ring, +10% All Res Prismatic = +30%)
            // just like `pseudo_total_life` includes Bloodstone/Amber implicit life, unless already selected.
            let implicit_ele_res: f64 = item
                .mods
                .iter()
                .filter(|m| {
                    m.kind == crate::parser::ModKind::Implicit
                        && !pseudo_ele_res_mods.iter().any(|s| s == &m.text)
                })
                .filter_map(|m| elemental_resist_equivalent(&m.text))
                .sum();
            let min_res = ((pseudo_ele_res_total + implicit_ele_res) * tol_mult)
                .floor()
                .max(1.0);
            and_filters.push(json!({
                "id": "pseudo.pseudo_total_elemental_resistance",
                "value": { "min": min_res }
            }));
            matched_mods.extend(pseudo_ele_res_mods);
        }

        if pseudo_life_selected {
            let total_item_life: f64 = item
                .mods
                .iter()
                .filter(|m| m.kind != crate::parser::ModKind::Rune && is_flat_max_life_mod(&m.text))
                .filter_map(|m| m.values.first().copied())
                .sum();
            let fallback_life: f64 = pseudo_life_mods
                .iter()
                .filter_map(|t| extract_mod_numbers(t).into_iter().next())
                .sum();
            let eff_life = total_item_life.max(fallback_life);
            if eff_life > 0.0 {
                and_filters.push(json!({
                    "id": "pseudo.pseudo_total_life",
                    "value": { "min": (eff_life * tol_mult).floor().max(1.0) }
                }));
                matched_mods.extend(pseudo_life_mods);
            }
        }

        // Abort if no selected mods matched the Trade stat index to avoid an unfiltered category query.
        if !selected_mods.is_empty()
            && !is_rare_weapon
            && is_non_unique_gear
            && and_filters.is_empty()
            && or_groups.is_empty()
            && item.spirit.unwrap_or(0) < 30
        {
            return Err(match item.locale {
                GameLocale::Ru => "Не удалось сопоставить выбранные моды со словарём Trade API (попробуйте другие галочки).".to_string(),
                GameLocale::En => "Could not match selected mods in Trade API stat index (try toggling different mods).".to_string(),
            });
        }

        // Build official PoE 2 Trade query body using verified `type_filters` & `equipment_filters`
        let (query, base_filters) = build_trade2_query_with_options(
            item,
            and_filters,
            or_groups,
            tol_mult,
            norm_status,
            this_base_only,
        );

        // Key the cache by the serialized final query so any craft change (defences, DPS, quality,
        // sockets, ilvl, corruption, or stat filters) always gets a fresh cache entry.
        let cache_key = format!("{league}|{:?}|{query}", item.locale);
        if let Some(cached) = self.cache_get(&cache_key) {
            return Ok(cached);
        }

        let host = match item.locale {
            GameLocale::En => "https://www.pathofexile.com",
            GameLocale::Ru => "https://ru.pathofexile.com",
        };
        let encoded_league = url_encode(league);
        let search_url = format!("{host}/api/trade2/search/poe2/{encoded_league}");

        self.wait_search_slot(item.locale).await?;
        let search_resp = self
            .http
            .post(&search_url)
            .json(&json!({
                "query": query,
                "sort": { "price": "asc" }
            }))
            .send()
            .await
            .map_err(|e| format!("PoE 2 Trade search failed: {e}"))?;
        let search_429 = search_resp.status().as_u16() == 429;
        self.record_rate_limit_headers(search_resp.headers(), search_429, true);

        if !search_resp.status().is_success() {
            let status = search_resp.status();
            if search_429 {
                let rem = self.active_cooldown_secs().unwrap_or(30);
                return Err(match item.locale {
                    GameLocale::Ru => format!("Лимит Trade (429): пауза {rem} сек."),
                    GameLocale::En => format!("PoE Trade limit (429): wait {rem}s."),
                });
            }
            let txt = search_resp.text().await.unwrap_or_default();
            let snippet: String = txt.chars().take(180).collect();
            return Err(format!("PoE 2 Trade HTTP {status}: {snippet}"));
        }

        let search: TradeSearchResponse = search_resp
            .json()
            .await
            .map_err(|e| format!("Invalid trade search JSON: {e}"))?;

        let trade_url = format!("{host}/trade2/search/poe2/{encoded_league}/{}", search.id);

        if search.result.is_empty() {
            return Ok(TradeEstimate {
                query_id: search.id,
                trade_url,
                total_matches: 0,
                sample_count: 0,
                trimmed_outliers: 0,
                min_exalted: 0.0,
                median_exalted: 0.0,
                max_exalted: 0.0,
                matched_mods,
                base_filters,
                status_option: norm_status.to_string(),
                this_base_only,
                listings: vec![],
            });
        }

        // Fetch the first 10 listings; if all 10 were just sniped (`null`) and more exist, retry batch 10..20.
        let rates = CurrencyRates::from_storage(storage, league, divine_to_exalted);
        let mut listings: Vec<TradeListingSummary> = Vec::new();
        let batch_starts: &[usize] = if search.result.len() > 10 { &[0, 10] } else { &[0] };

        for &start in batch_starts {
            let ids: Vec<&str> = search
                .result
                .iter()
                .skip(start)
                .take(10)
                .map(String::as_str)
                .collect();
            if ids.is_empty() {
                break;
            }
            let fetch_url = format!(
                "{host}/api/trade2/fetch/{}?query={}&realm=poe2",
                ids.join(","),
                search.id
            );

            let mut fetch_body_opt: Option<String> = None;
            let mut last_body_err = String::new();
            for attempt in 0..2 {
                self.wait_rate_limit(item.locale).await?;
                let fetch_resp = self
                    .http
                    .get(&fetch_url)
                    .send()
                    .await
                    .map_err(|e| format!("PoE 2 Trade fetch failed: {e}"))?;
                let fetch_429 = fetch_resp.status().as_u16() == 429;
                self.record_rate_limit_headers(fetch_resp.headers(), fetch_429, false);

                if !fetch_resp.status().is_success() {
                    if fetch_429 {
                        let rem = self.active_cooldown_secs().unwrap_or(20);
                        return Err(match item.locale {
                            GameLocale::Ru => format!("Лимит запросов PoE Trade (429): подождите {rem} сек."),
                            GameLocale::En => format!("PoE Trade rate limit (429): wait {rem}s."),
                        });
                    }
                    return Err(format!("PoE 2 Trade fetch HTTP {}", fetch_resp.status()));
                }

                match fetch_resp.text().await {
                    Ok(text) => {
                        fetch_body_opt = Some(text);
                        break;
                    }
                    Err(e) => {
                        last_body_err = format!("PoE 2 Trade fetch body read error: {e}");
                        if attempt == 0 {
                            tokio::time::sleep(Duration::from_millis(350)).await;
                        }
                    }
                }
            }
            let fetch_body = fetch_body_opt.ok_or(last_body_err)?;

            // Parse leniently: GGG occasionally returns `null` entries for just-sold listings
            // or unusual account/online shapes; skip malformed entries instead of aborting.
            let raw_fetch: Value = serde_json::from_str(&fetch_body)
                .map_err(|e| format!("Invalid trade fetch JSON: {e}"))?;
            let fetched_items: Vec<TradeFetchItem> = raw_fetch
                .get("result")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter(|v| !v.is_null())
                        .filter_map(|v| serde_json::from_value::<TradeFetchItem>(v.clone()).ok())
                        .collect()
                })
                .unwrap_or_default();

            for entry in fetched_items {
                let Some(l) = entry.listing else { continue };
                let Some(p) = l.price else { continue };
                let ex_eq = convert_to_exalted(p.amount, &p.currency, &rates);
                if ex_eq <= 0.0 {
                    continue;
                }
                let status = if l.fee.is_some() {
                    "instant".to_string()
                } else if l
                    .account
                    .and_then(|a| a.online)
                    .and_then(|o| o.get("status").and_then(Value::as_str).map(String::from))
                    .as_deref()
                    == Some("afk")
                {
                    "afk".to_string()
                } else {
                    "online".to_string()
                };

                let (ilvl, corrupted, sockets, has_enchant) = match entry.item {
                    Some(it) => (
                        it.ilvl.filter(|&v| v > 0),
                        it.corrupted.unwrap_or(false),
                        it.sockets.map(|v| v.len() as u32).unwrap_or(0),
                        it.enchant_mods.map(|v| !v.is_empty()).unwrap_or(false),
                    ),
                    None => (None, false, 0, false),
                };

                listings.push(TradeListingSummary {
                    price_amount: p.amount,
                    price_currency: p.currency,
                    exalted_equivalent: round2(ex_eq),
                    indexed: l.indexed.unwrap_or_default(),
                    status,
                    ilvl,
                    corrupted,
                    sockets,
                    has_enchant,
                });
            }

            if listings.len() >= 3 {
                break;
            }
        }

        listings.sort_by(|a, b| {
            a.exalted_equivalent
                .partial_cmp(&b.exalted_equivalent)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // Price-fixer filter: only trim cheapest non-instant outliers in All/in-person mode.
        // Instant Buyout (`securable`) listings can be bought immediately, so low prices are real floor.
        let trimmed_outliers = compute_trimmed_outliers(&listings, norm_status);
        let clean_slice = &listings[trimmed_outliers..];
        let (min_ex, med_ex, max_ex) = if clean_slice.is_empty() {
            (0.0, 0.0, 0.0)
        } else {
            let min = clean_slice.first().unwrap().exalted_equivalent;
            let max = clean_slice.last().unwrap().exalted_equivalent;
            let mid = clean_slice[clean_slice.len() / 2].exalted_equivalent;
            (min, mid, max)
        };

        let estimate = TradeEstimate {
            query_id: search.id,
            trade_url,
            total_matches: search.total,
            sample_count: listings.len(),
            trimmed_outliers,
            min_exalted: min_ex,
            median_exalted: med_ex,
            max_exalted: max_ex,
            matched_mods,
            base_filters,
            status_option: norm_status.to_string(),
            this_base_only,
            listings,
        };
        self.cache_put(cache_key, estimate.clone());
        Ok(estimate)
    }
}

impl Default for TradeApiClient {
    fn default() -> Self {
        Self::new()
    }
}

/// Counts leading low-price listings to trim as potential price-fixers.
/// Instant Buyout (`securable`) listings are purchasable immediately and are never trimmed.
fn compute_trimmed_outliers(listings: &[TradeListingSummary], status_option: &str) -> usize {
    if status_option == "securable" || listings.len() < 6 {
        return 0;
    }
    listings
        .iter()
        .take(2)
        .take_while(|l| l.status != "instant")
        .count()
}

/// Builds a verified PoE 2 Trade2 query with `type_filters` (category, rarity, ilvl)
/// and `equipment_filters` (weapon DPS, crit, base Spirit) for both EN and RU clients.
pub fn build_trade2_query(item: &ParsedItem, stat_filters: Vec<Value>, tol_mult: f64) -> Value {
    build_trade2_query_with_groups(item, stat_filters, Vec::new(), tol_mult)
}

pub fn build_trade2_query_with_groups(
    item: &ParsedItem,
    stat_filters: Vec<Value>,
    or_groups: Vec<Value>,
    tol_mult: f64,
) -> Value {
    build_trade2_query_with_meta(item, stat_filters, or_groups, tol_mult).0
}

pub fn normalize_trade_status(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "available" | "online" | "all" => "available",
        _ => "securable",
    }
}

pub fn build_trade2_query_with_meta(
    item: &ParsedItem,
    stat_filters: Vec<Value>,
    or_groups: Vec<Value>,
    tol_mult: f64,
) -> (Value, Vec<String>) {
    build_trade2_query_with_options(item, stat_filters, or_groups, tol_mult, "securable", false)
}

pub fn build_trade2_query_with_options(
    item: &ParsedItem,
    stat_filters: Vec<Value>,
    or_groups: Vec<Value>,
    tol_mult: f64,
    status_option: &str,
    this_base_only: bool,
) -> (Value, Vec<String>) {
    let mut stats = vec![json!({
        "type": "and",
        "filters": stat_filters
    })];
    stats.extend(or_groups);

    let norm_status = normalize_trade_status(status_option);
    let mut query = json!({
        "status": { "option": norm_status },
        "stats": stats
    });

    let mut type_filters = serde_json::Map::new();
    let mut equip_filters = serde_json::Map::new();
    let mut misc_filters = serde_json::Map::new();
    let mut base_filters: Vec<String> = Vec::new();

    // Category filter (shared across EN and RU hosts). Skip for Currency since `query.type`
    // already uniquely identifies currencies/omens/essences/uncut gems.
    if item.rarity != ItemRarity::Currency {
        if let Some(cat_id) = item_class_to_trade2_category(&item.item_class) {
            type_filters.insert("category".to_string(), json!({ "option": cat_id }));
        }
    }

    // 2. Rarity filter + exact Name/Type where appropriate
    match item.rarity {
        ItemRarity::Unique => {
            type_filters.insert("rarity".to_string(), json!({ "option": "unique" }));
            let unique_query_name = match item.locale {
                GameLocale::Ru => item.name.as_str(),
                GameLocale::En => item.canonical_lookup_name.as_str(),
            };
            query["name"] = json!(unique_query_name);
            if !item.base_type.is_empty() && item.base_type != item.name {
                query["type"] = json!(item.base_type);
            }
        }
        ItemRarity::Rare | ItemRarity::Magic => {
            type_filters.insert("rarity".to_string(), json!({ "option": "nonunique" }));
            // Only apply exact base `type` filter on Rare items: Magic `base_type` contains prefix/suffix words
            // (e.g. "Sprinter's Secutor Greaves"), which GGG Trade API rejects with HTTP 400.
            if this_base_only && item.rarity == ItemRarity::Rare && !item.base_type.is_empty() {
                let clean_base = strip_base_quality_prefix(&item.base_type);
                query["type"] = json!(clean_base);
                base_filters.push(clean_base.to_string());
            }
            // Only constrain ilvl for true T1 crafting bases (ilvl 82+ with open affix slots).
            let has_open_slot =
                item.open_prefixes.unwrap_or(0) > 0 || item.open_suffixes.unwrap_or(0) > 0;
            if let Some(ilvl) = item.item_level {
                if ilvl >= 82 && has_open_slot {
                    type_filters.insert("ilvl".to_string(), json!({ "min": 82 }));
                    base_filters.push("ilvl ≥ 82".to_string());
                }
            }
            if let Some(q) = item.quality.filter(|&q| q > 20) {
                type_filters.insert("quality".to_string(), json!({ "min": q }));
                base_filters.push(format!("Quality ≥ +{q}%"));
            }
        }
        ItemRarity::Normal => {
            let has_enchant = item.mods.iter().any(|m| m.kind == crate::parser::ModKind::Enchant);
            type_filters.insert(
                "rarity".to_string(),
                json!({ "option": if has_enchant { "nonunique" } else { "normal" } }),
            );
            if !item.base_type.is_empty() {
                let clean_base = strip_base_quality_prefix(&item.base_type);
                query["type"] = json!(clean_base);
            }
            if let Some(ilvl) = item.item_level {
                if ilvl >= 80 && !has_enchant {
                    type_filters.insert("ilvl".to_string(), json!({ "min": ilvl }));
                    base_filters.push(format!("ilvl ≥ {ilvl}"));
                }
            }
            if let Some(q) = item.quality.filter(|&q| q > 20) {
                type_filters.insert("quality".to_string(), json!({ "min": q }));
                base_filters.push(format!("Quality ≥ +{q}%"));
            }
        }
        ItemRarity::Currency | ItemRarity::Gem if !item.name.is_empty() => {
            // Currency/Omens/Essences/Gems (including Lineage Support Gems like "Мятеж Зарока")
            // are priced by exact `type`; remove `category` so sub-category mismatches never zero results.
            type_filters.remove("category");
            query["type"] = json!(item.name);
        }
        _ => {}
    }

    // 3. Equipment filters: Weapon pDPS/eDPS/tDPS (capped at <=10% tolerance), rolled Crit, high Spirit, and top-end Defences
    if matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic) {
        if let Some(ws) = &item.weapon_stats {
            let dps_mult = tol_mult.max(0.90);
            if ws.physical_dps >= ws.total_dps * 0.75 && ws.physical_dps >= 120.0 {
                let min_pdps = (ws.physical_dps * dps_mult).floor().max(1.0);
                equip_filters.insert("pdps".to_string(), json!({ "min": min_pdps }));
                base_filters.push(format!("pDPS ≥ {:.0}", min_pdps));
            } else if ws.elemental_dps >= ws.total_dps * 0.75 && ws.elemental_dps >= 120.0 {
                let min_edps = (ws.elemental_dps * dps_mult).floor().max(1.0);
                equip_filters.insert("edps".to_string(), json!({ "min": min_edps }));
                base_filters.push(format!("eDPS ≥ {:.0}", min_edps));
            } else if ws.total_dps >= 40.0 {
                let min_dps = (ws.total_dps * dps_mult).floor().max(1.0);
                equip_filters.insert("dps".to_string(), json!({ "min": min_dps }));
                base_filters.push(format!("DPS ≥ {:.0}", min_dps));
            }
            // Only filter weapon crit if a crit-chance mod actually rolled on this weapon
            // (avoids choking Daggers/Quarterstaves that natively have 10-17% base crit).
            let has_rolled_crit_mod = item.mods.iter().any(|m| {
                let low = m.text.to_lowercase();
                low.contains("critical hit chance") || low.contains("шанса критического")
            });
            if has_rolled_crit_mod {
                if let Some(crit) = ws.crit_chance {
                    if crit >= 8.5 {
                        let min_crit = ((crit * tol_mult) * 10.0).floor() / 10.0;
                        equip_filters.insert("crit".to_string(), json!({ "min": min_crit }));
                        base_filters.push(format!("Crit ≥ {min_crit:.1}%"));
                    }
                }
            }
        }
        if let Some(sp) = item.spirit {
            let cls_low = item.item_class.to_lowercase();
            let is_sceptre = cls_low.contains("sceptre") || cls_low.contains("скипетр");
            let sp_threshold = if is_sceptre { 130 } else { 30 };
            if sp >= sp_threshold {
                let min_sp = ((sp as f64) * tol_mult).floor().max(1.0);
                equip_filters.insert("spirit".to_string(), json!({ "min": min_sp }));
                base_filters.push(format!("Spirit ≥ {:.0}", min_sp));
            }
        }
        // Only apply automatic AR/EV/ES equipment filters on genuinely high-defence pieces
        // so mid-defence Life+Res gear is never choked out of search results.
        let cls_low = item.item_class.to_lowercase();
        let is_body = cls_low.contains("body") || cls_low.contains("доспех");
        let (ar_ev_min, es_min) = if is_body { (1100, 450) } else { (550, 220) };
        if let Some(ev) = item.defences.evasion {
            if ev >= ar_ev_min {
                let min_ev = ((ev as f64) * tol_mult).floor();
                equip_filters.insert("ev".to_string(), json!({ "min": min_ev }));
                base_filters.push(format!("EV ≥ {:.0}", min_ev));
            }
        }
        if let Some(ar) = item.defences.armour {
            if ar >= ar_ev_min {
                let min_ar = ((ar as f64) * tol_mult).floor();
                equip_filters.insert("ar".to_string(), json!({ "min": min_ar }));
                base_filters.push(format!("AR ≥ {:.0}", min_ar));
            }
        }
        if let Some(es) = item.defences.energy_shield {
            if es >= es_min {
                let min_es = ((es as f64) * tol_mult).floor();
                equip_filters.insert("es".to_string(), json!({ "min": min_es }));
                base_filters.push(format!("ES ≥ {:.0}", min_es));
            }
        }
    }

    // 4. Misc filters: match GGG's built-in Trade checker by excluding corrupted/bricked copies
    // when evaluating uncorrupted gear, uniques, or crafting bases.
    if !item.corrupted
        && matches!(
            item.rarity,
            ItemRarity::Rare | ItemRarity::Magic | ItemRarity::Unique | ItemRarity::Normal
        )
    {
        misc_filters.insert("corrupted".to_string(), json!({ "option": "false" }));
    }

    let mut top_filters = serde_json::Map::new();
    if !type_filters.is_empty() {
        top_filters.insert(
            "type_filters".to_string(),
            json!({ "filters": Value::Object(type_filters) }),
        );
    }
    if !equip_filters.is_empty() {
        top_filters.insert(
            "equipment_filters".to_string(),
            json!({ "filters": Value::Object(equip_filters) }),
        );
    }
    if !misc_filters.is_empty() {
        top_filters.insert(
            "misc_filters".to_string(),
            json!({ "filters": Value::Object(misc_filters) }),
        );
    }
    if !top_filters.is_empty() {
        query["filters"] = Value::Object(top_filters);
    }

    (query, base_filters)
}

/// Strips EN/RU Exceptional/Superior base prefixes (e.g. `Образцовые Сандалии с обмотками` -> `Сандалии с обмотками`)
/// so PoE 2 Trade API accepts `query.type` without HTTP 400 `Unknown item base type`.
fn strip_base_quality_prefix(base: &str) -> &str {
    let trimmed = base.trim();
    for prefix in [
        "Exceptional ",
        "Superior ",
        "Образцовый ",
        "Образцовая ",
        "Образцовое ",
        "Образцовые ",
        "Улучшенный ",
        "Улучшенная ",
        "Улучшенное ",
        "Улучшенные ",
    ] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            let rest = rest.trim();
            if !rest.is_empty() {
                return rest;
            }
        }
    }
    trimmed
}

/// Parses a single numeric roll range string like `"20-30"` or `"20--10"` into `(lo_n, hi_n, inverted)`.
fn parse_roll_range_bounds(roll_range: &str) -> Option<(f64, f64, bool)> {
    let first = roll_range.split(" / ").next()?.trim();
    let sep_idx = first
        .char_indices()
        .skip(1)
        .find(|&(_, c)| c == '-' || c == '–')
        .map(|(idx, _)| idx)?;
    let lo_s = first[..sep_idx].trim();
    let sep_len = first[sep_idx..].chars().next().map_or(1, char::len_utf8);
    let hi_s = first[sep_idx + sep_len..].trim();
    let lo = lo_s.parse::<f64>().ok()?;
    let hi = hi_s.parse::<f64>().ok()?;
    let inverted = hi < lo;
    let (lo_n, hi_n) = if hi >= lo { (lo, hi) } else { (hi, lo) };
    if hi_n > lo_n {
        Some((lo_n, hi_n, inverted))
    } else {
        None
    }
}

fn elemental_resist_equivalent(text: &str) -> Option<f64> {
    let low = text.to_lowercase();
    if low.contains("chaos")
        || low.contains("хаос")
        || low.contains("maximum")
        || low.contains("максим")
        || low.contains("allies")
        || low.contains("союзник")
        || low.contains("minion")
        || low.contains("приспешник")
        || low.contains("penetr")
        || low.contains("пробива")
    {
        return None;
    }
    let val = extract_mod_numbers(text).into_iter().next()?;
    if val <= 0.0 {
        return None;
    }
    if low.contains("all elemental resistances") || low.contains("сопротивлению всем стихиям") {
        return Some(val * 3.0);
    }
    let is_single_ele = (low.contains("fire resistance")
        || low.contains("cold resistance")
        || low.contains("lightning resistance")
        || low.contains("сопротивлению огню")
        || low.contains("сопротивлению холоду")
        || low.contains("сопротивлению молнии"))
        && !low.contains("and ");
    if is_single_ele {
        Some(val)
    } else {
        None
    }
}

fn is_flat_max_life_mod(text: &str) -> bool {
    let low = text.to_lowercase();
    (low.contains("to maximum life") || low.contains("к максимуму здоровья"))
        && !low.contains('%')
        && !low.contains("per ")
        && !low.contains("за ")
        && !low.contains("minion")
        && !low.contains("приспешник")
        && !low.contains("totem")
        && !low.contains("тотем")
}

fn is_local_weapon_damage_mod(text: &str) -> bool {
    let low = text.to_lowercase();
    low.contains("adds ")
        || low.contains("добавляет ")
        || low.contains("increased physical damage")
        || low.contains("увеличение физического урона")
        || low.contains("critical hit chance")
        || low.contains("шанса критического")
        || low.contains("attack speed")
        || low.contains("скорости атаки")
}

/// Maps EN & RU PoE 2 item classes to official `type_filters.filters.category` option IDs.
pub fn item_class_to_trade2_category(item_class: &str) -> Option<&'static str> {
    let low = item_class.trim().to_lowercase();
    if low.contains("talisman") || low.contains("талисман") {
        Some("weapon.talisman")
    } else if low.contains("trap") || low.contains("ловуш") {
        Some("weapon.trap")
    } else if low.contains("crossbow") || low.contains("арбалет") || low.contains("самострел") {
        Some("weapon.crossbow")
    } else if low.contains("bow") || low.contains("лук") {
        Some("weapon.bow")
    } else if low.contains("quartersta") || low.contains("боевые посох") || low.contains("боевой посох") {
        Some("weapon.warstaff")
    } else if low.contains("stave") || low.contains("staff") || low.contains("посох") {
        Some("weapon.staff")
    } else if low.contains("wand") || low.contains("жезл") {
        Some("weapon.wand")
    } else if low.contains("sceptre") || low.contains("скипетр") {
        Some("weapon.sceptre")
    } else if low.contains("two hand sword") || low.contains("двуручн") && low.contains("меч") {
        Some("weapon.twosword")
    } else if low.contains("sword") || low.contains("меч") {
        Some("weapon.onesword")
    } else if low.contains("two hand axe") || low.contains("двуручн") && low.contains("топор") {
        Some("weapon.twoaxe")
    } else if low.contains("axe") || low.contains("топор") {
        Some("weapon.oneaxe")
    } else if low.contains("two hand mace") || low.contains("двуручн") && low.contains("булав") {
        Some("weapon.twomace")
    } else if low.contains("mace") || low.contains("булав") {
        Some("weapon.onemace")
    } else if low.contains("spear") || low.contains("копь") {
        Some("weapon.spear")
    } else if low.contains("flail") || low.contains("цеп") {
        Some("weapon.flail")
    } else if low.contains("claw") || low.contains("когт") {
        Some("weapon.claw")
    } else if low.contains("dagger") || low.contains("кинжал") {
        Some("weapon.dagger")
    } else if low.contains("trap") || low.contains("ловушк") {
        Some("weapon.trap")
    } else if low.contains("quiver") || low.contains("колчан") {
        Some("armour.quiver")
    } else if low.contains("helmet") || low.contains("шлем") {
        Some("armour.helmet")
    } else if low.contains("body") || low.contains("доспех") {
        Some("armour.chest")
    } else if low.contains("glove") || low.contains("перчат") {
        Some("armour.gloves")
    } else if low.contains("boot") || low.contains("сапог") || low.contains("ботин") {
        Some("armour.boots")
    } else if low.contains("focus") || low.contains("foci") || low.contains("фокус") {
        Some("armour.focus")
    } else if low.contains("buckler") || low.contains("баклер") {
        Some("armour.buckler")
    } else if low.contains("targe") || low.contains("тарджет") {
        Some("armour.targe")
    } else if low.contains("shield") || low.contains("щит") {
        Some("armour.shield")
    } else if low.contains("amulet") || low.contains("амулет") {
        Some("accessory.amulet")
    } else if low.contains("ring") || low.contains("кольц") {
        Some("accessory.ring")
    } else if low.contains("belt") || low.contains("пояс") {
        Some("accessory.belt")
    } else if low.contains("jewel") || low.contains("самоцвет") {
        Some("jewel")
    } else if low.contains("charm") || low.contains("оберег") {
        Some("flask.charm")
    } else if low.contains("life flask") || low.contains("флакон") && low.contains("жизн") {
        Some("flask.life")
    } else if low.contains("mana flask") || low.contains("флакон") && low.contains("ман") {
        Some("flask.mana")
    } else if low.contains("flask") || low.contains("флакон") {
        Some("flask")
    } else if low.contains("waystone") || low.contains("путев") {
        Some("map.waystone")
    } else if low.contains("ultimatum") || low.contains("ультиматум") {
        Some("map.ultimatum")
    } else if low.contains("barya") || low.contains("бари") || low.contains("барь") {
        Some("map.barya")
    } else if low.contains("tablet") || low.contains("скрижал") || low.contains("плитк") {
        Some("map.tablet")
    } else if low.contains("relic") || low.contains("реликв") {
        Some("sanctum.relic")
    } else if low.contains("omen") || low.contains("предзнамен") {
        Some("currency.omen")
    } else if low.contains("soul core") || low.contains("ядр") && low.contains("душ") {
        Some("currency.soulcore")
    } else if low.contains("rune") || low.contains("рун") {
        Some("currency.rune")
    } else if low.contains("augment") || low.contains("socketable") || low.contains("усилител") {
        Some("currency.socketable")
    } else if low.contains("uncut")
        || low.contains("неогранённ")
        || low.contains("неограненн")
        || low.contains("gem")
        || low.contains("камн")
        || low.contains("камен")
    {
        Some("gem")
    } else if low.contains("currency") || low.contains("валют") || low.contains("essence") || low.contains("сущност") {
        Some("currency")
    } else {
        None
    }
}

/// Builds a direct 200-OK poe2db.tw URL (poe2db's `/search?q=` requires a CSRF token,
/// whereas `/us/<English_Slug>` and `/ru/<English_Slug>` open the exact item page directly).
pub fn build_poe2db_url(item: &ParsedItem, ui_lang: &str) -> String {
    let lang_path = if ui_lang == "ru" { "ru" } else { "us" };

    // Prefer canonical English name (handles uniques, currencies, and mapped RU bases)
    let candidate = if item.rarity == ItemRarity::Unique
        || item.rarity == ItemRarity::Currency
        || (item.canonical_lookup_name.is_ascii() && !item.canonical_lookup_name.is_empty())
    {
        item.canonical_lookup_name.trim()
    } else {
        item.base_type.trim()
    };

    // Strip PoE 2 quality/tier prefixes that poe2db slugs omit
    let cleaned = candidate
        .strip_prefix("Superior ")
        .or_else(|| candidate.strip_prefix("Advanced "))
        .or_else(|| candidate.strip_prefix("Expert "))
        .or_else(|| candidate.strip_prefix("Exceptional "))
        .unwrap_or(candidate)
        .trim();

    // If we have an ASCII English item/base name, open its exact poe2db page directly
    if !cleaned.is_empty() && cleaned.is_ascii() && !item.unidentified {
        let slug = cleaned.replace(' ', "_");
        return format!("https://poe2db.tw/{lang_path}/{}", url_encode(&slug));
    }

    // For unidentified items with an ASCII base type, open the base type page directly
    if item.unidentified && !cleaned.is_empty() && cleaned.is_ascii() {
        let slug = cleaned.replace(' ', "_");
        return format!("https://poe2db.tw/{lang_path}/{}", url_encode(&slug));
    }

    // Fallback for unmapped Cyrillic rare bases: open the exact item-class modifier table
    if let Some(cls_slug) = item_class_to_poe2db_slug(&item.item_class) {
        return format!("https://poe2db.tw/{lang_path}/{cls_slug}#ModifiersCalc");
    }

    format!("https://poe2db.tw/{lang_path}/Items")
}

fn strip_local_suffix(s: &str) -> Option<&str> {
    const SUFFIXES: &[&str] = &[
        " (local)",
        " (global)",
        " (armour)",
        " (weapons)",
        " (jewellery)",
        " (jewel)",
        " (charm)",
        " (flask)",
        " (на предмете)",
        " (локальное)",
        " (общее)",
        " (доспехи)",
        " (оружие)",
        " (бижутерия)",
        " (самоцвет)",
        " (оберег)",
        " (флакон)",
    ];
    for suf in SUFFIXES {
        if let Some(stripped) = s.strip_suffix(suf) {
            return Some(stripped);
        }
    }
    None
}

pub fn lookup_stat_ids<'a>(
    stat_map: &'a HashMap<String, Vec<String>>,
    mod_text: &str,
    prefer_implicit: bool,
) -> Option<&'a Vec<String>> {
    lookup_stat_ids_with_kind(stat_map, mod_text, prefer_implicit, false)
}

pub fn lookup_stat_ids_with_kind<'a>(
    stat_map: &'a HashMap<String, Vec<String>>,
    mod_text: &str,
    prefer_implicit: bool,
    prefer_enchant: bool,
) -> Option<&'a Vec<String>> {
    let norm = normalize_mod_template(mod_text);
    let mut candidates: Vec<String> = Vec::with_capacity(6);
    candidates.push(norm.clone());
    let no_plus = strip_leading_plus(&norm);
    if no_plus != norm {
        candidates.push(no_plus);
    }
    // Russian PoE 2 stat templates occasionally swap "повышение" <-> "увеличение"
    if norm.contains("повышение") {
        let swapped = norm.replace("повышение", "увеличение");
        let swapped_no_plus = strip_leading_plus(&swapped);
        candidates.push(swapped);
        candidates.push(swapped_no_plus);
    } else if norm.contains("увеличение") {
        let swapped = norm.replace("увеличение", "повышение");
        let swapped_no_plus = strip_leading_plus(&swapped);
        candidates.push(swapped);
        candidates.push(swapped_no_plus);
    }
    // Russian plural declension on Belt charm slots ("Имеет 2 ячейки для оберегов" -> "имеет # ячейку для оберегов")
    if norm.contains("ячейки для оберегов") || norm.contains("ячеек для оберегов") {
        candidates.push(
            norm.replace("ячейки для оберегов", "ячейку для оберегов")
                .replace("ячеек для оберегов", "ячейку для оберегов"),
        );
    }

    if prefer_enchant {
        for cand in &candidates {
            if let Some(ids) = stat_map.get(&format!("enc:{cand}")) {
                if !ids.is_empty() {
                    return Some(ids);
                }
            }
        }
    }
    if prefer_implicit {
        for cand in &candidates {
            if let Some(ids) = stat_map.get(&format!("imp:{cand}")) {
                if !ids.is_empty() {
                    return Some(ids);
                }
            }
        }
    }
    for cand in &candidates {
        if let Some(ids) = stat_map.get(cand) {
            if !ids.is_empty() {
                return Some(ids);
            }
        }
    }
    None
}

pub fn lookup_stat_id<'a>(
    stat_map: &'a HashMap<String, Vec<String>>,
    mod_text: &str,
) -> Option<&'a String> {
    lookup_stat_ids(stat_map, mod_text, false).and_then(|v| v.first())
}

fn strip_leading_plus(s: &str) -> String {
    s.trim_start_matches('+').to_string()
}

/// Normalizes a mod string into the PoE Trade template form:
/// `+82 to maximum Life` -> `+# to maximum life`
/// `Adds 24 to 45 Physical Damage` -> `adds # to # physical damage`
/// Collapses newlines/whitespace to single spaces and folds Russian `ё` -> `е`
/// so multiline stats (e.g. EN From Nothing) and inconsistent `ё`/`е` match reliably.
pub fn normalize_mod_template(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.trim().chars().collect();
    let mut i = 0;
    let mut prev_space = false;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            out.push('#');
            prev_space = false;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
        } else if chars[i].is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
            i += 1;
        } else {
            for lc in chars[i].to_lowercase() {
                out.push(if lc == 'ё' { 'е' } else { lc });
            }
            prev_space = false;
            i += 1;
        }
    }
    out
}

fn extract_mod_numbers(s: &str) -> Vec<f64> {
    let mut nums = Vec::new();
    let mut buf = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || (c == '.' && !buf.is_empty()) {
            buf.push(c);
        } else if !buf.is_empty() {
            if let Ok(v) = buf.parse::<f64>() {
                nums.push(v);
            }
            buf.clear();
        }
    }
    if !buf.is_empty() {
        if let Ok(v) = buf.parse::<f64>() {
            nums.push(v);
        }
    }
    nums
}

struct CurrencyRates {
    divine: f64,
    chaos: f64,
    annul: f64,
    chance: f64,
    vaal: f64,
    regal: f64,
    alchemy: f64,
    mirror: f64,
}

impl CurrencyRates {
    fn from_storage(storage: &Storage, league: &str, divine_to_exalted: f64) -> Self {
        let div = if divine_to_exalted > 1.0 {
            divine_to_exalted
        } else {
            150.0
        };
        let lookup = |name: &str, fallback: f64| -> f64 {
            storage
                .lookup_price(league, name)
                .map(|p| p.exalted_value)
                .filter(|&v| v.is_finite() && v > 0.0)
                .unwrap_or(fallback)
        };
        Self {
            divine: div,
            chaos: lookup("Chaos Orb", div / 30.0),
            annul: lookup("Orb of Annulment", div / 8.0),
            chance: lookup("Orb of Chance", 1.5),
            vaal: lookup("Vaal Orb", 0.5),
            regal: lookup("Regal Orb", 0.35),
            alchemy: lookup("Orb of Alchemy", 0.25),
            mirror: lookup("Mirror of Kalandra", div * 500.0),
        }
    }
}

fn convert_to_exalted(amount: f64, currency: &str, rates: &CurrencyRates) -> f64 {
    match currency.trim().to_lowercase().as_str() {
        "exalted" | "ex" => amount,
        "divine" | "div" => amount * rates.divine,
        "chaos" => amount * rates.chaos,
        "annul" => amount * rates.annul,
        "chance" => amount * rates.chance,
        "vaal" => amount * rates.vaal,
        "regal" => amount * rates.regal,
        "alchemy" | "alch" => amount * rates.alchemy,
        "mirror" => amount * rates.mirror,
        "transmute" | "aug" | "augment" | "alt" | "wisdom" => amount * 0.04,
        _ => amount,
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_mod_templates_en_and_ru() {
        assert_eq!(
            normalize_mod_template("+82 to maximum Life"),
            "+# to maximum life"
        );
        assert_eq!(
            normalize_mod_template("Adds 24 to 45 Physical Damage"),
            "adds # to # physical damage"
        );
        assert_eq!(
            normalize_mod_template("+34% к сопротивлению молнии"),
            "+#% к сопротивлению молнии"
        );
    }

    #[test]
    fn builds_direct_poe2db_slug_urls() {
        let bow = crate::parser::parse_item(
            "Item Class: Bows\nRarity: Rare\nBramble Volley\nExpert Dualstring Bow\n--------\nItem Level: 82",
        )
        .unwrap();
        assert_eq!(
            build_poe2db_url(&bow, "en"),
            "https://poe2db.tw/us/Dualstring_Bow"
        );

        let ru_amu = crate::parser::parse_item(
            "Класс предмета: Амулеты\nРедкость: Редкий\nСимвол бури\nЗвёздный амулет\n--------\nУровень предмета: 80",
        )
        .unwrap();
        assert_eq!(
            build_poe2db_url(&ru_amu, "ru"),
            "https://poe2db.tw/ru/Stellar_Amulet"
        );

        let unmapped_ru = crate::parser::parse_item(
            "Класс предмета: Сапоги\nРедкость: Редкий\nМох\nРедкие лапти\n--------\nУровень предмета: 70\n--------\nНеопознано",
        )
        .unwrap();
        assert!(unmapped_ru.unidentified);
        assert_eq!(
            build_poe2db_url(&unmapped_ru, "ru"),
            "https://poe2db.tw/ru/Boots#ModifiersCalc"
        );
    }

    #[test]
    fn builds_trade2_query_with_category_rarity_and_weapon_dps() {
        let item = crate::parser::parse_item(
            "Класс предмета: Талисманы\nРедкость: Редкий\nПотусторонний рык\nЗлобный талисман\n--------\nФизический урон: 63-106 (augmented)\nУрон от молнии: 4-143 (lightning)\nАтак в секунду: 1.25\n--------\nУровень предмета: 65",
        )
        .unwrap();
        let q = build_trade2_query(&item, vec![], 0.85);
        assert_eq!(
            q["filters"]["type_filters"]["filters"]["category"]["option"],
            "weapon.talisman"
        );
        assert_eq!(
            q["filters"]["type_filters"]["filters"]["rarity"]["option"],
            "nonunique"
        );
        let min_dps = q["filters"]["equipment_filters"]["filters"]["dps"]["min"]
            .as_f64()
            .unwrap();
        assert!((min_dps - 177.0).abs() <= 2.0, "unexpected min_dps: {min_dps}");
    }

    #[test]
    fn matches_ru_stat_with_synonym_and_plus_fallback() {
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        map.insert(
            "#% увеличение скорости атаки".to_string(),
            vec!["explicit.stat_210067635".to_string()],
        );
        map.insert(
            "#% к сопротивлению молнии".to_string(),
            vec!["explicit.stat_1671376347".to_string()],
        );
        map.insert(
            "imp:имеет # ячейку для оберегов".to_string(),
            vec!["implicit.stat_1416292992".to_string()],
        );
        assert_eq!(
            lookup_stat_id(&map, "14% повышение скорости атаки").map(String::as_str),
            Some("explicit.stat_210067635")
        );
        assert_eq!(
            lookup_stat_id(&map, "+34% к сопротивлению молнии").map(String::as_str),
            Some("explicit.stat_1671376347")
        );
        assert_eq!(
            lookup_stat_ids(&map, "Имеет 2 ячейки для оберегов", true)
                .and_then(|v| v.first())
                .map(String::as_str),
            Some("implicit.stat_1416292992")
        );
    }

    #[test]
    fn parses_fetch_json_leniently_with_null_entries_and_online_variants() {
        let body = r#"{
            "result": [
                null,
                {
                    "id": "abc",
                    "listing": {
                        "indexed": null,
                        "price": { "amount": 2, "currency": "exalted" },
                        "account": { "online": null },
                        "fee": 4200
                    }
                },
                {
                    "id": "def",
                    "listing": {
                        "indexed": "2026-12-21T10:00:00Z",
                        "price": { "amount": 1, "currency": "regal" },
                        "account": { "online": { "league": "Standard", "status": "afk" } }
                    }
                }
            ]
        }"#;
        let raw: Value = serde_json::from_str(body).expect("valid json");
        let parsed: Vec<TradeFetchItem> = raw
            .get("result")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter(|v| !v.is_null())
            .filter_map(|v| serde_json::from_value::<TradeFetchItem>(v.clone()).ok())
            .collect();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].listing.as_ref().unwrap().indexed, None);
        assert!(parsed[0].listing.as_ref().unwrap().fee.is_some());
        assert_eq!(
            parsed[1]
                .listing
                .as_ref()
                .unwrap()
                .account
                .as_ref()
                .unwrap()
                .online
                .as_ref()
                .unwrap()
                .get("status")
                .and_then(Value::as_str),
            Some("afk")
        );
    }

    #[test]
    fn builds_count_or_group_for_duplicate_or_local_stat_ids() {
        let item = crate::parser::parse_item(
            "Item Class: Boots\nRarity: Unique\nTorchoak Step\nReefsteel Greaves\n--------\nItem Level: 73",
        )
        .unwrap();
        let q = build_trade2_query_with_groups(
            &item,
            vec![json!({ "id": "explicit.stat_2250533757", "value": { "min": 13.0 } })],
            vec![json!({
                "type": "count",
                "value": { "min": 1 },
                "filters": [
                    { "id": "explicit.stat_2866361420", "value": { "min": 67.0 } },
                    { "id": "explicit.stat_1062208444", "value": { "min": 67.0 } }
                ]
            })],
            0.85,
        );
        let stats = q["stats"].as_array().unwrap();
        assert_eq!(stats.len(), 2);
        assert_eq!(stats[1]["type"], "count");
        assert_eq!(stats[1]["value"]["min"], 1);
    }

    #[test]
    fn recognizes_pseudo_resists_life_and_omits_hidden_ilvl_and_base_crit_walls() {
        assert_eq!(elemental_resist_equivalent("+34% to Fire Resistance"), Some(34.0));
        assert_eq!(elemental_resist_equivalent("+12% to all Elemental Resistances"), Some(36.0));
        assert_eq!(elemental_resist_equivalent("+33% к сопротивлению холоду"), Some(33.0));
        assert_eq!(elemental_resist_equivalent("+20% to Chaos Resistance"), None);
        assert_eq!(
            elemental_resist_equivalent("Allies in your Presence have +13% to all Elemental Resistances"),
            None
        );
        assert!(is_flat_max_life_mod("+130 to maximum Life"));
        assert!(is_flat_max_life_mod("+130 к максимуму здоровья"));
        assert!(!is_flat_max_life_mod("Lose 2% of maximum Life on Kill"));

        // Rare dagger with 15% base crit (no rolled crit mod) and ilvl 79 must NOT emit hidden crit or ilvl filters
        let dagger = crate::parser::parse_item(
            "Item Class: Daggers\nRarity: Rare\nSorrow Hunger\nHoned Dagger\n--------\nPhysical Damage: 53-122\nCritical Hit Chance: 15.00%\nAttacks per Second: 1.90\n--------\nItem Level: 79\n--------\nAdds 14 to 27 Fire Damage",
        )
        .unwrap();
        let (q, base_filters) = build_trade2_query_with_meta(&dagger, vec![], vec![], 0.85);
        assert!(q["filters"]["type_filters"]["filters"].get("ilvl").is_none());
        assert!(q["filters"]["equipment_filters"]["filters"].get("crit").is_none());
        assert!(base_filters.iter().any(|f| f.starts_with("pDPS ≥ 149")));
        assert_eq!(
            q["filters"]["misc_filters"]["filters"]["corrupted"]["option"],
            "false"
        );
        // Phys-dominant bow uses pDPS at <=10% tolerance (451.5 * 0.90 = 406) instead of loose 426 tDPS
        let bow = crate::parser::parse_item(
            "Item Class: Bows\nRarity: Rare\nHorror Thunder\nIronwood Shortbow\n--------\nPhysical Damage: 214-392\nLightning Damage: 4-63\nAttacks per Second: 1.49\n--------\nItem Level: 74\n--------\n19% increased Attack Speed",
        )
        .unwrap();
        let (bq, b_filters) = build_trade2_query_with_meta(&bow, vec![], vec![], 0.85);
        assert_eq!(bq["filters"]["equipment_filters"]["filters"]["pdps"]["min"], 406.0);
        assert!(bq["filters"]["equipment_filters"]["filters"].get("dps").is_none());
        assert!(b_filters.iter().any(|f| f == "pDPS ≥ 406"));
        assert_eq!(
            bq["filters"]["misc_filters"]["filters"]["corrupted"]["option"],
            "false"
        );
    }

    #[test]
    fn instant_buyout_never_trims_outliers_and_parses_fetch_item_details() {
        let mk = |ex: f64, status: &str| TradeListingSummary {
            price_amount: ex,
            price_currency: "exalted".into(),
            exalted_equivalent: ex,
            indexed: String::new(),
            status: status.into(),
            ilvl: Some(80),
            corrupted: false,
            sockets: 0,
            has_enchant: false,
        };
        let instant_list: Vec<_> = (1..=8).map(|i| mk(i as f64, "instant")).collect();
        assert_eq!(compute_trimmed_outliers(&instant_list, "securable"), 0);
        assert_eq!(compute_trimmed_outliers(&instant_list, "available"), 0);

        let mixed_all = vec![
            mk(1.0, "online"),
            mk(2.0, "afk"),
            mk(5.0, "instant"),
            mk(6.0, "instant"),
            mk(7.0, "online"),
            mk(8.0, "online"),
        ];
        assert_eq!(compute_trimmed_outliers(&mixed_all, "available"), 2);

        let fetch_json = r#"{
            "listing": {
                "indexed": "2026-12-22T10:00:00Z",
                "price": { "amount": 4, "currency": "chaos" },
                "fee": 1200
            },
            "item": {
                "ilvl": 79,
                "corrupted": true,
                "sockets": [{ "group": 0, "type": "rune" }, { "group": 1, "type": "rune" }],
                "enchantMods": ["+20% to Fire Resistance"]
            }
        }"#;
        let parsed: TradeFetchItem = serde_json::from_str(fetch_json).expect("valid fetch item");
        let details = parsed.item.expect("item details present");
        assert_eq!(details.ilvl, Some(79));
        assert_eq!(details.corrupted, Some(true));
        assert_eq!(details.sockets.unwrap().len(), 2);
        assert_eq!(details.enchant_mods.unwrap().len(), 1);
    }

    #[test]
    fn v019_parses_poe2_object_enchant_mods_and_prefers_enc_stat_lookup() {
        let fetch_json = r#"{
            "listing": {
                "indexed": "2026-12-27T11:30:00Z",
                "price": { "amount": 1, "currency": "exalted" },
                "fee": 1
            },
            "item": {
                "ilvl": 79,
                "corrupted": false,
                "enchantMods": [
                    {
                        "description": "Активирует Гренадёр",
                        "domain": "enchant",
                        "hash": "stat.enchant.stat_2954116742|12345",
                        "mods": ["Grenadier"]
                    },
                    {
                        "description": "Активирует Мужество",
                        "domain": "enchant",
                        "hash": "stat.enchant.stat_2954116742|67890",
                        "mods": ["Mettle"]
                    }
                ]
            }
        }"#;
        let parsed: TradeFetchItem =
            serde_json::from_str(fetch_json).expect("PoE 2 object enchantMods must deserialize");
        let details = parsed.item.expect("item details present");
        assert_eq!(details.ilvl, Some(79));
        assert_eq!(details.enchant_mods.unwrap().len(), 2);

        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        let grenadier_norm = normalize_mod_template("Активирует Гренадёр");
        assert_eq!(grenadier_norm, "активирует гренадер");
        map.insert(
            grenadier_norm.clone(),
            vec!["explicit.stat_2954116742|12345".to_string()],
        );
        map.insert(
            format!("enc:{grenadier_norm}"),
            vec!["enchant.stat_2954116742|12345".to_string()],
        );
        // Multiline EN From Nothing & RU ё/е folding
        let from_nothing_key = normalize_mod_template(
            "Passives in Radius of Vaal Pact can be Allocated\nwithout being connected to your tree",
        );
        map.insert(
            from_nothing_key,
            vec!["explicit.stat_2422708892|11230".to_string()],
        );
        assert_eq!(
            lookup_stat_ids_with_kind(
                &map,
                "Passives in Radius of Vaal Pact can be Allocated without being connected to your tree",
                false,
                false
            )
            .and_then(|v| v.first())
            .map(String::as_str),
            Some("explicit.stat_2422708892|11230")
        );
        assert_eq!(
            normalize_mod_template("Осквернённые волшебные самоцветы"),
            normalize_mod_template("Оскверненные волшебные самоцветы")
        );
        assert_eq!(
            lookup_stat_ids_with_kind(&map, "Активирует Гренадёр", false, true)
                .and_then(|v| v.first())
                .map(String::as_str),
            Some("enchant.stat_2954116742|12345")
        );
        assert_eq!(
            lookup_stat_ids_with_kind(&map, "Активирует Гренадёр", false, false)
                .and_then(|v| v.first())
                .map(String::as_str),
            Some("explicit.stat_2954116742|12345")
        );

        // Gem (Lineage Support Gem like "Мятеж Зарока") must set query.type and omit category
        let gem = crate::parser::parse_item(
            "Класс предмета: Камни поддержки\nРедкость: Камень\nМятеж Зарока\n--------\nУровень: 1",
        )
        .unwrap();
        let (gq, _) = build_trade2_query_with_options(&gem, vec![], vec![], 0.85, "securable", false);
        assert_eq!(gq["type"], "Мятеж Зарока");
        assert!(gq["filters"]["type_filters"]["filters"].get("category").is_none());

        // Normal Distorted Amulet with Enchants uses `nonunique` so crafted copies match too
        let dist = crate::parser::parse_item(
            "Класс предмета: Амулеты\nРедкость: Обычный\nИскажённый амулет\n--------\nУровень предмета: 79\n--------\n{ Улучшение }\nАктивирует Гренадёр",
        )
        .unwrap();
        let (dq, _) = build_trade2_query_with_options(&dist, vec![], vec![], 0.85, "securable", false);
        assert_eq!(dq["type"], "Искажённый амулет");
        assert_eq!(
            dq["filters"]["type_filters"]["filters"]["rarity"]["option"],
            "nonunique"
        );

        // RU/EN PoE 2 scope suffixes (`(На предмете)`, `(Доспехи)`, `(Бижутерия)`, `(Local)`, `(Jewellery)`)
        assert_eq!(
            strip_local_suffix("#% повышение брони (на предмете)"),
            Some("#% повышение брони")
        );
        assert_eq!(
            strip_local_suffix("#% повышение брони (доспехи)"),
            Some("#% повышение брони")
        );
        assert_eq!(
            strip_local_suffix("+# к максимуму здоровья (бижутерия)"),
            Some("+# к максимуму здоровья")
        );
        assert_eq!(
            strip_local_suffix("#% increased armour (local)"),
            Some("#% increased armour")
        );
        assert_eq!(
            strip_local_suffix("#% increased attack speed (weapons)"),
            Some("#% increased attack speed")
        );
    }

    #[test]
    fn v021_exceptional_base_prefix_quality_and_unique_roll_bounds() {
        assert_eq!(
            strip_base_quality_prefix("Образцовые Сандалии с обмотками"),
            "Сандалии с обмотками"
        );
        assert_eq!(
            strip_base_quality_prefix("Exceptional Wrapped Sandals"),
            "Wrapped Sandals"
        );
        assert_eq!(
            strip_base_quality_prefix("Superior Heavy Belt"),
            "Heavy Belt"
        );

        let exc = crate::parser::parse_item("\
Класс предмета: Сапоги
Редкость: Обычный
Образцовые Сандалии с обмотками
--------
Качество: +28% (augmented)
Энергетический щит: 87 (augmented)
--------
Требуется: Уровень 65, 86 Инт
--------
Уровень предмета: 80")
        .unwrap();
        let (q, bf) = build_trade2_query_with_options(&exc, vec![], vec![], 0.85, "securable", false);
        assert_eq!(q["type"], "Сандалии с обмотками");
        assert_eq!(q["filters"]["type_filters"]["filters"]["quality"]["min"], 28);
        assert_eq!(q["filters"]["type_filters"]["filters"]["ilvl"]["min"], 80);
        assert!(bf.iter().any(|s| s.contains("28%")));

        assert_eq!(parse_roll_range_bounds("20-30"), Some((20.0, 30.0, false)));
        assert_eq!(parse_roll_range_bounds("20--10"), Some((-10.0, 20.0, true)));
    }
}
