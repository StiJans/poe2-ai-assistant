pub mod trade_api;

use crate::parser::ParsedItem;
use crate::storage::{CachedPrice, MarketSyncInfo, Storage};
use chrono::Utc;
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const USER_AGENT: &str = concat!(
    "PoE2-AI-Assistant/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/StiJans/poe2-ai-assistant)"
);
const CACHE_TTL_SECONDS: i64 = 1800; // 30 minutes

const POE_NINJA_EXCHANGE_CATEGORIES: &[&str] = &[
    "Currency",
    "Fragments",
    "Runes",
    "SoulCores",
    "Essences",
    "Delirium",
    "Ritual",
    "Expedition",
    "Ultimatum",
    "Breach",
];

const POE2SCOUT_UNIQUE_CATEGORIES: &[&str] = &[
    "accessory",
    "armour",
    "flask",
    "jewel",
    "map",
    "weapon",
    "sanctum",
];

#[derive(Debug, Deserialize)]
struct ScoutUniquePage {
    #[serde(rename = "Items", default)]
    items: Vec<ScoutUniqueItem>,
}

#[derive(Debug, Deserialize)]
struct ScoutUniqueItem {
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "Type", default)]
    base_type: String,
    #[serde(rename = "CategoryApiId", default)]
    category_api_id: String,
    #[serde(rename = "CurrentPrice", default)]
    current_price: Option<f64>,
    #[serde(rename = "PriceLogs", default)]
    price_logs: Vec<Option<ScoutPriceLog>>,
}

#[derive(Debug, Deserialize)]
struct ScoutPriceLog {
    #[serde(rename = "Quantity", default)]
    quantity: Option<u64>,
}

pub struct MarketService {
    http: Client,
    sync_in_flight: AtomicBool,
}

#[derive(Debug, Deserialize)]
struct NinjaIndexState {
    #[serde(rename = "economyLeagues", default)]
    economy_leagues: Vec<NinjaLeague>,
}

#[derive(Debug, Deserialize)]
struct NinjaLeague {
    name: String,
    #[serde(default)]
    indexed: bool,
}

#[derive(Debug, Deserialize)]
struct NinjaExchangeOverview {
    core: Option<NinjaCore>,
    #[serde(default)]
    lines: Vec<NinjaExchangeLine>,
    #[serde(default)]
    items: Vec<NinjaExchangeItem>,
}

#[derive(Debug, Deserialize)]
struct NinjaCore {
    #[serde(default)]
    rates: HashMap<String, f64>,
    #[serde(default)]
    primary: String,
}

#[derive(Debug, Deserialize)]
struct NinjaExchangeLine {
    id: String,
    #[serde(rename = "primaryValue", default)]
    primary_value: f64,
}

#[derive(Debug, Deserialize)]
struct NinjaExchangeItem {
    id: String,
    name: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    image: String,
}

impl MarketService {
    pub fn new() -> Self {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(10))
            .gzip(true)
            .build()
            .expect("failed to build reqwest client");
        Self {
            http,
            sync_in_flight: AtomicBool::new(false),
        }
    }

    /// Fetches active PoE 2 economy leagues from poe.ninja index-state.
    pub async fn fetch_leagues(&self) -> Result<Vec<String>, String> {
        let url = "https://poe.ninja/poe2/api/data/index-state";
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Failed to reach poe.ninja: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!("poe.ninja index-state HTTP {}", resp.status()));
        }

        let state: NinjaIndexState = resp
            .json()
            .await
            .map_err(|e| format!("Invalid index-state JSON: {e}"))?;

        let mut leagues: Vec<NinjaLeague> = state.economy_leagues;
        // Put currently indexed leagues first
        leagues.sort_by_key(|l| !l.indexed);
        let names: Vec<String> = leagues.into_iter().map(|l| l.name).collect();
        if names.is_empty() {
            Ok(vec!["Standard".to_string()])
        } else {
            Ok(names)
        }
    }

    /// Ensures the local SQLite price cache for `league` is fresh (TTL = 30 min).
    /// Returns cached metadata if still within TTL.
    pub async fn ensure_synced(
        &self,
        storage: &Storage,
        league: &str,
        force: bool,
    ) -> Result<MarketSyncInfo, String> {
        if !force {
            if let Some(meta) = storage.market_meta(league) {
                let age = Utc::now().timestamp() - meta.updated_at;
                if age < CACHE_TTL_SECONDS && meta.item_count > 0 {
                    return Ok(meta);
                }
            }
        }

        if !force
            && self
                .sync_in_flight
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
        {
            if let Some(meta) = storage.market_meta(league) {
                return Ok(meta);
            }
        }
        let res = self.sync_poe_ninja(storage, league).await;
        self.sync_in_flight.store(false, Ordering::SeqCst);
        res
    }

    async fn sync_poe_ninja(
        &self,
        storage: &Storage,
        league: &str,
    ) -> Result<MarketSyncInfo, String> {
        let encoded_league = url_encode_query(league);
        let mut all_prices: Vec<CachedPrice> = Vec::with_capacity(300);
        let mut currency_icons: HashMap<String, String> = HashMap::with_capacity(200);
        let mut divine_to_exalted: f64 = 100.0;
        let mut divine_to_chaos: Option<f64> = None;
        let now = Utc::now().timestamp();

        for &category in POE_NINJA_EXCHANGE_CATEGORIES {
            let url = format!(
                "https://poe.ninja/poe2/api/economy/exchange/current/overview?league={encoded_league}&type={category}"
            );

            let resp = match self.http.get(&url).send().await {
                Ok(r) if r.status().is_success() => r,
                _ => continue,
            };

            let overview: NinjaExchangeOverview = match resp.json().await {
                Ok(o) => o,
                Err(_) => continue,
            };

            if let Some(core) = &overview.core {
                if let Some(&ex_rate) = core.rates.get("exalted") {
                    if ex_rate > 0.0 {
                        divine_to_exalted = ex_rate;
                    }
                }
                if let Some(&ch_rate) = core.rates.get("chaos") {
                    if ch_rate > 0.0 {
                        divine_to_chaos = Some(ch_rate);
                    }
                }
            }

            let primary_is_divine = overview
                .core
                .as_ref()
                .map(|c| c.primary == "divine" || c.primary.is_empty())
                .unwrap_or(true);

            let item_map: HashMap<String, (String, String)> = overview
                .items
                .into_iter()
                .map(|i| {
                    if !i.image.is_empty() && !i.name.is_empty() {
                        let raw_img = i.image.trim();
                        let full_url = if raw_img.starts_with("https://web.poecdn.com/")
                            || raw_img.starts_with("https://assets.poe.ninja/")
                        {
                            Some(raw_img.to_string())
                        } else if !raw_img.contains("://") && !raw_img.starts_with("//") {
                            let rel = raw_img.trim_start_matches('/');
                            if rel.is_empty() {
                                None
                            } else {
                                Some(format!("https://web.poecdn.com/{rel}"))
                            }
                        } else {
                            None
                        };
                        if let Some(url) = full_url {
                            currency_icons.insert(i.name.to_lowercase(), url);
                        }
                    }
                    let cat = if i.category.is_empty() {
                        category.to_string()
                    } else {
                        i.category
                    };
                    (i.id, (i.name, cat))
                })
                .collect();

            for line in overview.lines {
                if let Some((name, cat)) = item_map.get(&line.id) {
                    let (divine_value, exalted_value) = if primary_is_divine {
                        (line.primary_value, line.primary_value * divine_to_exalted)
                    } else {
                        (line.primary_value / divine_to_exalted, line.primary_value)
                    };
                    let chaos_value = divine_to_chaos.map(|c| round2(divine_value * c));

                    all_prices.push(CachedPrice {
                        item_name: name.clone(),
                        category: cat.clone(),
                        exalted_value: round2(exalted_value),
                        divine_value: round4(divine_value),
                        chaos_value,
                        source: "poe.ninja".to_string(),
                        updated_at: now,
                    });
                }
            }
        }

        // Always seed the anchor currencies themselves so lookups on Divine/Exalted/Chaos succeed
        all_prices.push(CachedPrice {
            item_name: "Divine Orb".to_string(),
            category: "Currency".to_string(),
            exalted_value: round2(divine_to_exalted),
            divine_value: 1.0,
            chaos_value: divine_to_chaos.map(round2),
            source: "poe.ninja".to_string(),
            updated_at: now,
        });
        all_prices.push(CachedPrice {
            item_name: "Exalted Orb".to_string(),
            category: "Currency".to_string(),
            exalted_value: 1.0,
            divine_value: round4(1.0 / divine_to_exalted),
            chaos_value: divine_to_chaos.map(|c| round2(c / divine_to_exalted)),
            source: "poe.ninja".to_string(),
            updated_at: now,
        });
        if let Some(ch_rate) = divine_to_chaos {
            all_prices.push(CachedPrice {
                item_name: "Chaos Orb".to_string(),
                category: "Currency".to_string(),
                exalted_value: round2(divine_to_exalted / ch_rate),
                divine_value: round4(1.0 / ch_rate),
                chaos_value: Some(1.0),
                source: "poe.ninja".to_string(),
                updated_at: now,
            });
        }

        storage.save_currency_icons(&currency_icons);

        // Fetch PoE 2 Unique baseline prices from open-source poe2scout API (7 lightweight requests).
        // Best-effort: if poe2scout is unavailable, poe.ninja currency sync still succeeds.
        let mut unique_bases: HashMap<String, Vec<String>> = HashMap::with_capacity(180);
        for &cat in POE2SCOUT_UNIQUE_CATEGORIES {
            let scout_url = format!(
                "https://api.poe2scout.com/poe2/Leagues/{encoded_league}/Uniques/ByCategory?category={cat}&perPage=250&page=1"
            );
            let resp = match self.http.get(&scout_url).send().await {
                Ok(r) if r.status().is_success() => r,
                _ => continue,
            };
            let page: ScoutUniquePage = match resp.json().await {
                Ok(p) => p,
                Err(_) => continue,
            };
            for it in page.items {
                let name = it.name.trim();
                let Some(ex_val) = it.current_price else {
                    continue;
                };
                if name.is_empty() || !ex_val.is_finite() || ex_val <= 0.0 || name.eq_ignore_ascii_case("INCOMPLETE") {
                    continue;
                }
                let base_clean = it.base_type.trim();
                if !base_clean.is_empty() {
                    let list = unique_bases.entry(base_clean.to_lowercase()).or_default();
                    if !list.iter().any(|existing| existing.eq_ignore_ascii_case(name)) {
                        list.push(name.to_string());
                    }
                }
                let div_val = ex_val / divine_to_exalted.max(1.0);
                let chaos_val = divine_to_chaos.map(|c| round2(div_val * c));
                let qty = it
                    .price_logs
                    .iter()
                    .rev()
                    .flatten()
                    .find_map(|l| l.quantity)
                    .filter(|&q| q > 0);
                let source = match qty {
                    Some(q) => format!("poe2scout ({q} lots)"),
                    None => "poe2scout".to_string(),
                };
                let cat_label = if it.category_api_id.is_empty() {
                    format!("unique:{cat}")
                } else {
                    format!("unique:{}", it.category_api_id)
                };
                all_prices.push(CachedPrice {
                    item_name: name.to_string(),
                    category: cat_label,
                    exalted_value: round2(ex_val),
                    divine_value: round4(div_val),
                    chaos_value: chaos_val,
                    source,
                    updated_at: now,
                });
            }
        }
        storage.save_unique_bases(&unique_bases);

        if all_prices.len() <= 3 {
            return Err(format!(
                "No market data returned for league '{league}'. Check league name or internet connection."
            ));
        }

        storage.upsert_market_snapshot(
            league,
            "poe.ninja + poe2scout",
            divine_to_exalted,
            &all_prices,
        )
    }

    pub fn lookup_item(
        &self,
        storage: &Storage,
        league: &str,
        item: &ParsedItem,
    ) -> Option<CachedPrice> {
        // 1. Canonical lookup name (handles RU -> EN currency/unique mapping)
        if let Some(price) = storage.lookup_price(league, &item.canonical_lookup_name) {
            return Some(price);
        }
        // 2. Direct item name
        if let Some(price) = storage.lookup_price(league, &item.name) {
            return Some(price);
        }
        // 3. Base type (for currencies/runes/fragments)
        if item.is_direct_market_lookup() {
            if let Some(price) = storage.lookup_price(league, &item.base_type) {
                return Some(price);
            }
        }
        None
    }
}

impl Default for MarketService {
    fn default() -> Self {
        Self::new()
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
