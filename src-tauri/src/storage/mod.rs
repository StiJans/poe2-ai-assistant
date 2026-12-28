use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

const KEYRING_SERVICE: &str = "io.github.poe2-ai-assistant";
const KEYRING_ACCOUNT: &str = "ai_api_key";
const KEYRING_GGG_TOKENS: &str = "ggg_oauth_tokens";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub ui_language: String,        // "auto" | "en" | "ru"
    pub ai_language: String,        // "follow_ui" | "en" | "ru"
    pub league: String,             // e.g. "Conquerors of Wraeclast"
    pub hotkey: String,             // e.g. "Alt+E"
    pub passive_hotkey: String,     // e.g. "Alt+Q" (Passive Node Hover Advisor)
    pub one_click_copy: bool,       // true = Alt+E sends Ctrl+C; false = passive clipboard read
    pub advanced_mod_copy: bool,    // true = Ctrl+Alt+C (includes tiers/prefixes/suffixes)
    pub only_when_poe2_focused: bool,
    pub min_value_exalted: f64,     // configurable threshold ("from 5 exalts")
    pub auto_hide_seconds: u32,     // 0 = stay until Esc/close
    pub ai_enabled: bool,
    pub ai_auto_evaluate: bool,     // when Own Key is enabled, auto-run AI on hotkey instead of on-demand button
    pub ai_skip_priced_items: bool, // skip LLM for currency/uniques already priced by market feed
    pub ai_provider_preset: String, // "openai" | "openrouter" | "gemini" | "deepseek" | "ollama" | "lmstudio" | "custom"
    pub ai_base_url: String,
    pub fast_model: String,
    pub smart_model: String,
    pub market_source: String,      // "auto" | "poe_ninja" | "poe2scout"
    pub ggg_client_id: String,      // optional GGG OAuth 2.1 public client_id
    pub ggg_character_name: String, // selected character for 1-click GGG refresh
    pub trade_tolerance_pct: u8,    // default 15% min-roll tolerance for Trade API search
    pub trade_status: String,       // "securable" (Instant Buyout) | "available" (Buyout + In Person)
    pub ocr_vision_fallback: bool,  // fallback to Vision-LLM if native OS OCR fails/low confidence
    pub pob2_install_path: String,  // optional path to local PathOfBuilding-PoE2 for headless LuaJIT calc
    pub tree_json_path: String,     // optional path to custom PoE 2 tree.json
    pub enable_eval_log: bool,      // write each check & trade query to eval_log.jsonl for batch audit
    pub send_anomaly_reports: bool, // send anonymous parser/scoring mismatch reports (no PII)
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            ui_language: "auto".to_string(),
            ai_language: "follow_ui".to_string(),
            league: "Conquerors of Wraeclast".to_string(),
            hotkey: "Alt+E".to_string(),
            passive_hotkey: "Alt+Q".to_string(),
            one_click_copy: true,
            advanced_mod_copy: true,
            only_when_poe2_focused: true,
            min_value_exalted: 5.0,
            auto_hide_seconds: 7,
            ai_enabled: false,
            ai_auto_evaluate: false,
            ai_skip_priced_items: true,
            ai_provider_preset: "gemini".to_string(),
            ai_base_url: "https://generativelanguage.googleapis.com/v1beta/openai".to_string(),
            fast_model: "gemini-2.5-flash-lite".to_string(),
            smart_model: "gemini-2.5-flash".to_string(),
            market_source: "auto".to_string(),
            ggg_client_id: String::new(),
            ggg_character_name: String::new(),
            trade_tolerance_pct: 15,
            trade_status: "securable".to_string(),
            ocr_vision_fallback: false,
            pob2_install_path: String::new(),
            tree_json_path: String::new(),
            enable_eval_log: true,
            send_anomaly_reports: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedPrice {
    pub item_name: String,
    pub category: String,
    pub exalted_value: f64,
    pub divine_value: f64,
    pub chaos_value: Option<f64>,
    pub source: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketSyncInfo {
    pub league: String,
    pub source: String,
    pub divine_to_exalted: f64,
    pub item_count: usize,
    pub updated_at: i64,
}

pub struct Storage {
    conn: Mutex<Connection>,
    data_dir: PathBuf,
    log_lock: Mutex<()>,
}

impl Storage {
    pub fn open(db_path: PathBuf) -> Result<Self, String> {
        let data_dir = db_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        std::fs::create_dir_all(&data_dir).map_err(|e| format!("Failed to create app dir: {e}"))?;
        let conn = Connection::open(&db_path).map_err(|e| format!("SQLite open error: {e}"))?;
        // Lightweight pragmas for fast startup and minimal footprint
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA cache_size = -2000;

            CREATE TABLE IF NOT EXISTS kv_store (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS market_prices (
                league TEXT NOT NULL,
                item_key TEXT NOT NULL,
                item_name TEXT NOT NULL,
                category TEXT NOT NULL,
                exalted_value REAL NOT NULL,
                divine_value REAL NOT NULL,
                chaos_value REAL,
                source TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (league, item_key)
            );

            CREATE TABLE IF NOT EXISTS market_meta (
                league TEXT PRIMARY KEY,
                source TEXT NOT NULL,
                divine_to_exalted REAL NOT NULL,
                item_count INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            ",
        )
        .map_err(|e| format!("SQLite schema error: {e}"))?;

        Ok(Self {
            conn: Mutex::new(conn),
            data_dir,
            log_lock: Mutex::new(()),
        })
    }

    pub fn eval_log_path(&self) -> PathBuf {
        self.data_dir.join("eval_log.jsonl")
    }

    /// Appends one JSONL audit record, rotating at 5 MB.
    pub fn append_eval_log(&self, entry: &serde_json::Value) {
        use std::io::Write;
        let Ok(_guard) = self.log_lock.lock() else {
            return;
        };
        let path = self.eval_log_path();
        if let Ok(meta) = std::fs::metadata(&path) {
            if meta.len() > 5 * 1024 * 1024 {
                let prev = self.data_dir.join("eval_log.prev.jsonl");
                let _ = std::fs::rename(&path, prev);
            }
        }
        let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        else {
            return;
        };
        if let Ok(line) = serde_json::to_string(entry) {
            let _ = writeln!(file, "{line}");
        }
    }

    pub fn load_settings(&self) -> AppSettings {
        let conn = self.conn.lock().unwrap();
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM kv_store WHERE key = 'app_settings'",
                [],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();

        raw.and_then(|s| serde_json::from_str::<AppSettings>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let json =
            serde_json::to_string(settings).map_err(|e| format!("Serialize settings error: {e}"))?;
        self.set_kv("app_settings", &json)
    }

    pub fn get_kv(&self, key: &str) -> Option<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT value FROM kv_store WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten()
    }

    pub fn set_kv(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO kv_store (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| format!("SQLite KV save error: {e}"))?;
        Ok(())
    }

    pub fn delete_kv(&self, key: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM kv_store WHERE key = ?1", params![key])
            .map_err(|e| format!("SQLite KV delete error: {e}"))?;
        Ok(())
    }

    pub fn save_currency_icons(&self, icons: &std::collections::HashMap<String, String>) {
        if icons.is_empty() {
            return;
        }
        if let Ok(json) = serde_json::to_string(icons) {
            let _ = self.set_kv("currency_icons_v1", &json);
        }
    }

    pub fn load_currency_icons(&self) -> std::collections::HashMap<String, String> {
        self.get_kv("currency_icons_v1")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_unique_bases(&self, bases: &std::collections::HashMap<String, Vec<String>>) {
        if bases.is_empty() {
            return;
        }
        if let Ok(json) = serde_json::to_string(bases) {
            let _ = self.set_kv("unique_bases_v1", &json);
        }
    }

    pub fn load_unique_bases(&self) -> std::collections::HashMap<String, Vec<String>> {
        self.get_kv("unique_bases_v1")
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn upsert_market_snapshot(
        &self,
        league: &str,
        source: &str,
        divine_to_exalted: f64,
        prices: &[CachedPrice],
    ) -> Result<MarketSyncInfo, String> {
        let now = Utc::now().timestamp();
        let mut conn = self.conn.lock().unwrap();
        let tx = conn
            .transaction()
            .map_err(|e| format!("SQLite tx error: {e}"))?;

        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO market_prices
                     (league, item_key, item_name, category, exalted_value, divine_value, chaos_value, source, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                     ON CONFLICT(league, item_key) DO UPDATE SET
                       item_name = excluded.item_name,
                       category = excluded.category,
                       exalted_value = excluded.exalted_value,
                       divine_value = excluded.divine_value,
                       chaos_value = excluded.chaos_value,
                       source = excluded.source,
                       updated_at = excluded.updated_at",
                )
                .map_err(|e| format!("Prepare error: {e}"))?;

            for p in prices {
                let key = p.item_name.trim().to_lowercase();
                stmt.execute(params![
                    league,
                    key,
                    p.item_name,
                    p.category,
                    p.exalted_value,
                    p.divine_value,
                    p.chaos_value,
                    p.source,
                    now
                ])
                .map_err(|e| format!("Insert price error: {e}"))?;
            }
        }

        tx.execute(
            "INSERT INTO market_meta (league, source, divine_to_exalted, item_count, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(league) DO UPDATE SET
               source = excluded.source,
               divine_to_exalted = excluded.divine_to_exalted,
               item_count = excluded.item_count,
               updated_at = excluded.updated_at",
            params![league, source, divine_to_exalted, prices.len() as i64, now],
        )
        .map_err(|e| format!("Insert meta error: {e}"))?;

        tx.commit().map_err(|e| format!("Commit error: {e}"))?;

        Ok(MarketSyncInfo {
            league: league.to_string(),
            source: source.to_string(),
            divine_to_exalted,
            item_count: prices.len(),
            updated_at: now,
        })
    }

    pub fn upsert_single_price(
        &self,
        league: &str,
        key_name: &str,
        price: &CachedPrice,
    ) -> Result<(), String> {
        let key = key_name.trim().to_lowercase();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO market_prices
             (league, item_key, item_name, category, exalted_value, divine_value, chaos_value, source, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(league, item_key) DO UPDATE SET
               item_name = excluded.item_name,
               category = excluded.category,
               exalted_value = excluded.exalted_value,
               divine_value = excluded.divine_value,
               chaos_value = excluded.chaos_value,
               source = excluded.source,
               updated_at = excluded.updated_at",
            params![
                league,
                key,
                price.item_name,
                price.category,
                price.exalted_value,
                price.divine_value,
                price.chaos_value,
                price.source,
                price.updated_at
            ],
        )
        .map_err(|e| format!("Upsert single price error: {e}"))?;
        Ok(())
    }

    pub fn lookup_price(&self, league: &str, name: &str) -> Option<CachedPrice> {
        let key = name.trim().to_lowercase();
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT item_name, category, exalted_value, divine_value, chaos_value, source, updated_at
             FROM market_prices
             WHERE league = ?1 AND item_key = ?2",
            params![league, key],
            |row| {
                Ok(CachedPrice {
                    item_name: row.get(0)?,
                    category: row.get(1)?,
                    exalted_value: row.get(2)?,
                    divine_value: row.get(3)?,
                    chaos_value: row.get(4)?,
                    source: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            },
        )
        .optional()
        .ok()
        .flatten()
    }

    pub fn market_meta(&self, league: &str) -> Option<MarketSyncInfo> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT league, source, divine_to_exalted, item_count, updated_at
             FROM market_meta WHERE league = ?1",
            params![league],
            |row| {
                Ok(MarketSyncInfo {
                    league: row.get(0)?,
                    source: row.get(1)?,
                    divine_to_exalted: row.get(2)?,
                    item_count: row.get::<_, i64>(3)? as usize,
                    updated_at: row.get(4)?,
                })
            },
        )
        .optional()
        .ok()
        .flatten()
    }

    /// Clears all cached market prices, Trade2 stat dictionaries, currency icons, and unique-base maps
    /// while preserving user settings, builds, and keychain credentials.
    pub fn clear_caches(&self) -> Result<(), String> {
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn
            .transaction()
            .map_err(|e| format!("SQLite tx error: {e}"))?;
        tx.execute("DELETE FROM market_prices", [])
            .map_err(|e| format!("Clear market_prices error: {e}"))?;
        tx.execute("DELETE FROM market_meta", [])
            .map_err(|e| format!("Clear market_meta error: {e}"))?;
        tx.execute(
            "DELETE FROM kv_store
             WHERE key LIKE 'trade2\\_stats\\_%' ESCAPE '\\'
                OR key LIKE 'currency\\_icons\\_%' ESCAPE '\\'
                OR key LIKE 'unique\\_bases\\_%' ESCAPE '\\'",
            [],
        )
        .map_err(|e| format!("Clear kv_store cache error: {e}"))?;
        tx.commit().map_err(|e| format!("Commit error: {e}"))?;
        Ok(())
    }
}

/// Secure OS keychain storage for the user's BYOK API key (Windows Credential Manager / macOS Keychain / Linux Secret Service).
pub fn save_api_key(key: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
        .map_err(|e| format!("Keyring init error: {e}"))?;
    if key.trim().is_empty() {
        let _ = entry.delete_credential();
        return Ok(());
    }
    entry
        .set_password(key.trim())
        .map_err(|e| format!("Keyring save error: {e}"))
}

pub fn load_api_key() -> Option<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT).ok()?;
    entry
        .get_password()
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn save_ggg_tokens(json: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_GGG_TOKENS)
        .map_err(|e| format!("Keyring init error: {e}"))?;
    if json.trim().is_empty() {
        let _ = entry.delete_credential();
        return Ok(());
    }
    entry
        .set_password(json)
        .map_err(|e| format!("Keyring save error: {e}"))
}

pub fn load_ggg_tokens() -> Option<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_GGG_TOKENS).ok()?;
    entry
        .get_password()
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_caches_wipes_market_and_trade_caches_but_keeps_settings() {
        let dir = std::env::temp_dir().join(format!(
            "poe2_ai_cache_test_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let storage = Storage::open(dir.join("test.db")).expect("open sqlite");

        let cfg = AppSettings {
            min_value_exalted: 42.0,
            ..Default::default()
        };
        storage.save_settings(&cfg).unwrap();
        storage.set_kv("trade2_stats_v5_ru", "{}").unwrap();
        storage.set_kv("currency_icons_v1", "{}").unwrap();
        storage.set_kv("unique_bases_v1", "{}").unwrap();
        storage
            .set_kv("active_build_v1", "{\"name\":\"KeepMe\"}")
            .unwrap();
        storage
            .upsert_market_snapshot(
                "Standard",
                "poe.ninja",
                120.0,
                &[CachedPrice {
                    item_name: "Divine Orb".into(),
                    category: "Currency".into(),
                    exalted_value: 120.0,
                    divine_value: 1.0,
                    chaos_value: Some(15.0),
                    source: "poe.ninja".into(),
                    updated_at: 1,
                }],
            )
            .unwrap();

        storage.clear_caches().unwrap();

        assert!(storage.market_meta("Standard").is_none());
        assert!(storage.lookup_price("Standard", "Divine Orb").is_none());
        assert!(storage.get_kv("trade2_stats_v5_ru").is_none());
        assert!(storage.get_kv("currency_icons_v1").is_none());
        assert!(storage.get_kv("unique_bases_v1").is_none());
        assert_eq!(storage.load_settings().min_value_exalted, 42.0);
        assert!(storage.get_kv("active_build_v1").is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
