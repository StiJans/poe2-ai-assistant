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
    pub listings: Vec<TradeListingSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StatCacheBlob {
    updated_at: i64,
    /// Normalized template -> (trade stat id, original text)
    entries: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct TradeStatsResponse {
    result: Vec<TradeStatGroup>,
}

#[derive(Debug, Deserialize)]
struct TradeStatGroup {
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
struct TradeFetchResponse {
    #[serde(default)]
    result: Vec<TradeFetchItem>,
}

#[derive(Debug, Deserialize)]
struct TradeFetchItem {
    listing: Option<TradeFetchListing>,
}

#[derive(Debug, Deserialize)]
struct TradeFetchListing {
    #[serde(default)]
    indexed: String,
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
    online: Option<TradeOnline>,
}

#[derive(Debug, Deserialize)]
struct TradeOnline {
    #[serde(default)]
    status: Option<String>,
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

        if let (Some(rules_raw), Some(state_raw)) = (
            headers.get("x-rate-limit-ip").and_then(|v| v.to_str().ok()),
            headers
                .get("x-rate-limit-ip-state")
                .and_then(|v| v.to_str().ok()),
        ) {
            // Format: "5:10:60,15:60:120" -> hits:period:penalty
            for (rule, state) in rules_raw.split(',').zip(state_raw.split(',')) {
                let r_parts: Vec<u64> = rule.split(':').filter_map(|p| p.parse().ok()).collect();
                let s_parts: Vec<u64> = state.split(':').filter_map(|p| p.parse().ok()).collect();
                if s_parts.len() >= 3 && s_parts[2] > 0 {
                    penalty_secs = penalty_secs.max(s_parts[2].min(600) + 2);
                }
                if r_parts.len() >= 2 && r_parts[0] > 0 && r_parts[1] > 0 {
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
    ) -> Result<HashMap<String, String>, String> {
        let cache_key = match locale {
            GameLocale::En => "trade2_stats_en",
            GameLocale::Ru => "trade2_stats_ru",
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

        let mut entries = HashMap::with_capacity(6000);
        for group in parsed.result {
            for entry in group.entries {
                let norm = normalize_mod_template(&entry.text);
                let alt = strip_leading_plus(&norm);
                entries.entry(norm).or_insert_with(|| entry.id.clone());
                if !alt.is_empty() {
                    entries.entry(alt).or_insert(entry.id);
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
    pub async fn search_similar(
        &self,
        storage: &Storage,
        league: &str,
        item: &ParsedItem,
        selected_mods: &[String],
        tolerance_pct: u8,
        divine_to_exalted: f64,
    ) -> Result<TradeEstimate, String> {
        let mut sorted_mods: Vec<&str> = selected_mods.iter().map(String::as_str).collect();
        sorted_mods.sort_unstable();
        let cache_key = format!(
            "{league}|{}|{}|{:?}|{}|{}",
            item.name,
            item.base_type,
            item.item_level,
            tolerance_pct,
            sorted_mods.join("||")
        );
        if let Some(cached) = self.cache_get(&cache_key) {
            return Ok(cached);
        }

        let stat_map = self
            .load_stat_map(storage, item.locale)
            .await
            .unwrap_or_default();

        let tol_mult = (100.0 - (tolerance_pct.min(50) as f64)) / 100.0;
        let is_rare_weapon = item.weapon_stats.is_some()
            && matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic);

        let mut filters: Vec<Value> = Vec::new();
        let mut matched_mods: Vec<String> = Vec::new();
        let mut seen_stat_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

        for mod_text in selected_mods {
            // Local weapon damage rolls are already represented by `equipment_filters.dps`.
            if is_rare_weapon && is_local_weapon_damage_mod(mod_text) {
                continue;
            }
            if let Some(stat_id) = lookup_stat_id(&stat_map, mod_text) {
                if !seen_stat_ids.insert(stat_id.clone()) {
                    continue;
                }
                // On an overrolled Unique mod (e.g. 32% on 20-30%), keep the exact rolled value
                // instead of applying -15% tolerance so we price the overroll tier, not 1 ex floor copies.
                let is_exact_overroll = item.rarity == ItemRarity::Unique
                    && item
                        .mods
                        .iter()
                        .any(|m| m.is_overroll && m.text == *mod_text);
                let eff_mult = if is_exact_overroll { 1.0 } else { tol_mult };

                // Sum duplicate explicit/hybrid mods that map to the same Trade stat ID (e.g. flat + hybrid Life).
                let mut combined_single: f64 = 0.0;
                let mut single_hits: usize = 0;
                if matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic) {
                    for m in &item.mods {
                        if matches!(
                            m.kind,
                            crate::parser::ModKind::Explicit
                                | crate::parser::ModKind::Fractured
                                | crate::parser::ModKind::Desecrated
                        )
                            && m.values.len() == 1
                            && lookup_stat_id(&stat_map, &m.text) == Some(stat_id)
                        {
                            combined_single += m.values[0];
                            single_hits += 1;
                        }
                    }
                }

                let nums = extract_mod_numbers(mod_text);
                let min_val = if single_hits >= 2 && combined_single > 0.0 {
                    Some((combined_single * eff_mult).floor().max(1.0))
                } else if nums.len() >= 2 {
                    Some(((nums[0] + nums[1]) / 2.0 * eff_mult).floor())
                } else if nums.len() == 1 && nums[0] > 0.0 {
                    Some((nums[0] * eff_mult).floor().max(1.0))
                } else {
                    None
                };

                let mut f_obj = json!({ "id": stat_id });
                if let Some(min) = min_val {
                    f_obj["value"] = json!({ "min": min });
                }
                filters.push(f_obj);
                matched_mods.push(mod_text.clone());
            }
        }

        // Abort if no selected mods matched the Trade stat index to avoid an unfiltered category query.
        if !selected_mods.is_empty()
            && !is_rare_weapon
            && matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic)
            && filters.is_empty()
            && item.spirit.unwrap_or(0) < 30
        {
            return Err(match item.locale {
                GameLocale::Ru => "Не удалось сопоставить выбранные моды со словарём Trade API (попробуйте другие галочки).".to_string(),
                GameLocale::En => "Could not match selected mods in Trade API stat index (try toggling different mods).".to_string(),
            });
        }

        // Build official PoE 2 Trade query body using verified `type_filters` & `equipment_filters`
        let query = build_trade2_query(item, filters, tol_mult);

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
                listings: vec![],
            });
        }

        // Fetch the first 10 listings in a single request.
        let ids: Vec<&str> = search.result.iter().take(10).map(String::as_str).collect();
        let fetch_url = format!(
            "{host}/api/trade2/fetch/{}?query={}&realm=poe2",
            ids.join(","),
            search.id
        );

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

        let fetched: TradeFetchResponse = fetch_resp
            .json()
            .await
            .map_err(|e| format!("Invalid trade fetch JSON: {e}"))?;

        let div_rate = if divine_to_exalted > 1.0 {
            divine_to_exalted
        } else {
            150.0
        };

        let mut listings: Vec<TradeListingSummary> = Vec::new();
        for entry in fetched.result {
            let Some(l) = entry.listing else { continue };
            let Some(p) = l.price else { continue };
            let ex_eq = convert_to_exalted(p.amount, &p.currency, div_rate);
            if ex_eq <= 0.0 {
                continue;
            }
            let status = if l.fee.is_some() {
                "instant".to_string()
            } else if l
                .account
                .and_then(|a| a.online)
                .and_then(|o| o.status)
                .as_deref()
                == Some("afk")
            {
                "afk".to_string()
            } else {
                "online".to_string()
            };

            listings.push(TradeListingSummary {
                price_amount: p.amount,
                price_currency: p.currency,
                exalted_equivalent: round2(ex_eq),
                indexed: l.indexed,
                status,
            });
        }

        listings.sort_by(|a, b| {
            a.exalted_equivalent
                .partial_cmp(&b.exalted_equivalent)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // Price-fixer filter: trim the lowest 2 outliers when we have >= 6 listings
        let trimmed_outliers = if listings.len() >= 6 { 2 } else { 0 };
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

/// Builds a verified PoE 2 Trade2 query with `type_filters` (category, rarity, ilvl)
/// and `equipment_filters` (weapon DPS, crit, base Spirit) for both EN and RU clients.
pub fn build_trade2_query(item: &ParsedItem, stat_filters: Vec<Value>, tol_mult: f64) -> Value {
    let mut query = json!({
        "status": { "option": "available" },
        "stats": [{
            "type": "and",
            "filters": stat_filters
        }]
    });

    let mut type_filters = serde_json::Map::new();
    let mut equip_filters = serde_json::Map::new();

    // Category filter (shared across EN and RU hosts).
    if let Some(cat_id) = item_class_to_trade2_category(&item.item_class) {
        type_filters.insert("category".to_string(), json!({ "option": cat_id }));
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
            if let Some(ilvl) = item.item_level {
                if ilvl >= 78 {
                    type_filters.insert("ilvl".to_string(), json!({ "min": ilvl.saturating_sub(2) }));
                }
            }
        }
        ItemRarity::Normal => {
            type_filters.insert("rarity".to_string(), json!({ "option": "normal" }));
            if !item.base_type.is_empty() {
                query["type"] = json!(item.base_type);
            }
            if let Some(ilvl) = item.item_level {
                if ilvl >= 80 {
                    type_filters.insert("ilvl".to_string(), json!({ "min": ilvl }));
                }
            }
        }
        ItemRarity::Currency if !item.name.is_empty() => {
            query["type"] = json!(item.name);
        }
        _ => {}
    }

    // 3. Equipment filters: Weapon tDPS & base Spirit (for Rare/Magic gear)
    if matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic) {
        if let Some(ws) = &item.weapon_stats {
            if ws.total_dps >= 40.0 {
                let min_dps = (ws.total_dps * tol_mult).floor().max(1.0);
                equip_filters.insert("dps".to_string(), json!({ "min": min_dps }));
            }
            // Include local weapon crit chance in equipment_filters when above baseline (>= 8.5%)
            if let Some(crit) = ws.crit_chance {
                if crit >= 8.5 {
                    let min_crit = ((crit * tol_mult) * 10.0).floor() / 10.0;
                    equip_filters.insert("crit".to_string(), json!({ "min": min_crit }));
                }
            }
        }
        if let Some(sp) = item.spirit {
            if sp >= 30 {
                let min_sp = ((sp as f64) * tol_mult).floor().max(1.0);
                equip_filters.insert("spirit".to_string(), json!({ "min": min_sp }));
            }
        }
        // Include high base Armour / Evasion / Energy Shield so 600+ EV helms or 500+ ES chests
        // aren't compared against 10,000 low-defence 1-exalt items.
        let cls_low = item.item_class.to_lowercase();
        let is_body = cls_low.contains("body") || cls_low.contains("доспех");
        let (ar_ev_min, es_min) = if is_body { (800, 300) } else { (350, 150) };
        if let Some(ev) = item.defences.evasion {
            if ev >= ar_ev_min {
                equip_filters.insert("ev".to_string(), json!({ "min": ((ev as f64) * tol_mult).floor() }));
            }
        }
        if let Some(ar) = item.defences.armour {
            if ar >= ar_ev_min {
                equip_filters.insert("ar".to_string(), json!({ "min": ((ar as f64) * tol_mult).floor() }));
            }
        }
        if let Some(es) = item.defences.energy_shield {
            if es >= es_min {
                equip_filters.insert("es".to_string(), json!({ "min": ((es as f64) * tol_mult).floor() }));
            }
        }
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
    if !top_filters.is_empty() {
        query["filters"] = Value::Object(top_filters);
    }

    query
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
    } else if low.contains("crossbow") || low.contains("арбалет") {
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
    } else if low.contains("tablet") || low.contains("скрижал") {
        Some("map.tablet")
    } else if low.contains("relic") || low.contains("реликв") {
        Some("sanctum.relic")
    } else if low.contains("omen") || low.contains("предзнамен") {
        Some("currency.omen")
    } else if low.contains("rune")
        || low.contains("рун")
        || low.contains("socketable")
        || low.contains("усилител")
    {
        Some("currency.rune")
    } else if low.contains("soul core") || low.contains("ядр") && low.contains("душ") {
        Some("currency.soulcore")
    } else if low.contains("essence") || low.contains("сущност") {
        Some("currency.essence")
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

pub fn lookup_stat_id<'a>(stat_map: &'a HashMap<String, String>, mod_text: &str) -> Option<&'a String> {
    let norm = normalize_mod_template(mod_text);
    if let Some(id) = stat_map.get(&norm) {
        return Some(id);
    }
    let no_plus = strip_leading_plus(&norm);
    if let Some(id) = stat_map.get(&no_plus) {
        return Some(id);
    }
    // Russian PoE 2 stat templates occasionally swap "повышение" <-> "увеличение"
    if norm.contains("повышение") {
        let swapped = norm.replace("повышение", "увеличение");
        if let Some(id) = stat_map.get(&swapped).or_else(|| stat_map.get(&strip_leading_plus(&swapped))) {
            return Some(id);
        }
    } else if norm.contains("увеличение") {
        let swapped = norm.replace("увеличение", "повышение");
        if let Some(id) = stat_map.get(&swapped).or_else(|| stat_map.get(&strip_leading_plus(&swapped))) {
            return Some(id);
        }
    }
    None
}

fn strip_leading_plus(s: &str) -> String {
    s.trim_start_matches('+').to_string()
}

/// Normalizes a mod string into the PoE Trade template form:
/// `+82 to maximum Life` -> `+# to maximum life`
/// `Adds 24 to 45 Physical Damage` -> `adds # to # physical damage`
pub fn normalize_mod_template(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.trim().chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            out.push('#');
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
        } else {
            out.extend(chars[i].to_lowercase());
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

fn convert_to_exalted(amount: f64, currency: &str, div_to_ex: f64) -> f64 {
    match currency.trim().to_lowercase().as_str() {
        "exalted" | "ex" => amount,
        "divine" | "div" => amount * div_to_ex,
        "chaos" => amount * (div_to_ex / 30.0),
        "annul" => amount * (div_to_ex / 8.0),
        "chance" => amount * 1.5,
        "vaal" => amount * 0.5,
        "regal" => amount * 0.35,
        "alchemy" | "alch" => amount * 0.25,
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
        assert!((min_dps - 167.0).abs() <= 2.0, "unexpected min_dps: {min_dps}");
    }

    #[test]
    fn matches_ru_stat_with_synonym_and_plus_fallback() {
        let mut map = HashMap::new();
        map.insert(
            "#% увеличение скорости атаки".to_string(),
            "explicit.stat_210067635".to_string(),
        );
        map.insert(
            "#% к сопротивлению молнии".to_string(),
            "explicit.stat_1671376347".to_string(),
        );
        assert_eq!(
            lookup_stat_id(&map, "14% повышение скорости атаки").map(String::as_str),
            Some("explicit.stat_210067635")
        );
        assert_eq!(
            lookup_stat_id(&map, "+34% к сопротивлению молнии").map(String::as_str),
            Some("explicit.stat_1671376347")
        );
    }
}
