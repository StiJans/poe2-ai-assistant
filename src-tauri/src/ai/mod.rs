use crate::build::{BuildContext, BuildFitReport};
use crate::market::trade_api::TradeEstimate;
use crate::parser::{score_rare_item, AffixType, ItemRarity, ModKind, ParsedItem, ScoreFactor};
use crate::passive::calc::NodeDeltaReport;
use crate::storage::{AppSettings, CachedPrice};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerdictAction {
    Trash,
    Sell,
    Craft,
    Keep,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub enum ModelTier {
    Fast,
    Smart,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiModelOption {
    pub id: String,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiModelsResult {
    pub models: Vec<AiModelOption>,
    pub current_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AskAiResult {
    pub verdict: ItemVerdict,
    pub remaining_today: Option<u32>,
    pub daily_limit: Option<u32>,
    pub used_cloud: bool,
    pub latency_ms: u64,
}

#[derive(Debug, Deserialize)]
struct CloudAiResponse {
    content: Option<String>,
    model: Option<String>,
    remaining_today: Option<u32>,
    daily_limit: Option<u32>,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ModelsListResponse {
    #[serde(default)]
    data: Vec<RawModelEntry>,
}

#[derive(Debug, Deserialize)]
struct RawModelEntry {
    id: String,
    #[serde(default)]
    pricing: Option<RawModelPricing>,
}

#[derive(Debug, Deserialize)]
struct RawModelPricing {
    #[serde(default)]
    prompt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemVerdict {
    pub action: VerdictAction,
    #[serde(default)]
    pub action_label: Option<String>,
    pub summary: String,
    pub craft_advice: Option<String>,
    pub key_mods: Vec<String>,
    pub highlights: Vec<String>,
    pub local_score: Option<u8>,
    pub score_grade: Option<String>,
    pub score_breakdown: Vec<ScoreFactor>,
    pub estimated_tier: String, // "vendor" | "low" | "mid" | "high" | "chase"
    pub model_used: String,
    pub from_ai: bool,
}

#[derive(Debug, Serialize)]
struct ChatCompletionRequest {
    model: String,
    messages: Vec<ChatMessage>,
    temperature: f32,
    max_tokens: u32,
}

#[derive(Debug, Serialize)]
struct ChatMessage {
    role: &'static str,
    content: String,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Debug, Deserialize)]
struct ChatChoice {
    message: ChatChoiceMessage,
}

#[derive(Debug, Deserialize)]
struct ChatChoiceMessage {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawAiVerdict {
    action: String,
    summary: String,
    #[serde(default)]
    craft_advice: Option<String>,
    #[serde(default)]
    key_mods: Vec<String>,
    #[serde(default)]
    estimated_tier: String,
}

pub struct AiClient {
    http: Client,
}

impl AiClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(25))
            .gzip(true)
            .build()
            .expect("failed to build AI reqwest client");
        Self { http }
    }

    pub fn is_local_endpoint(base_url: &str) -> bool {
        let lower = base_url.to_lowercase();
        lower.contains("localhost") || lower.contains("127.0.0.1") || lower.contains("0.0.0.0")
    }

    /// Evaluates a parsed item via the configured endpoint, or falls back to local scoring.
    #[allow(clippy::too_many_arguments)]
    pub async fn evaluate_item(
        &self,
        settings: &AppSettings,
        api_key: Option<&str>,
        item: &ParsedItem,
        market_price: Option<&CachedPrice>,
        divine_to_exalted: Option<f64>,
        build_ctx: Option<&BuildContext>,
        build_fit: Option<&BuildFitReport>,
        response_lang: &str,
        tier: ModelTier,
    ) -> Result<ItemVerdict, String> {
        let is_local = Self::is_local_endpoint(&settings.ai_base_url);
        let key = api_key.map(str::trim).filter(|k| !k.is_empty());

        // Unidentified items cannot be scored; prompt to identify first.
        if item.unidentified {
            return Ok(unidentified_verdict(item, response_lang));
        }

        // Quest items are untradeable progression items (e.g. Book of Specialisation)
        if item.rarity == ItemRarity::Quest {
            return Ok(quest_item_verdict(item, response_lang));
        }

        // Use local evaluation when AI auto-run is off, key is missing, plain Normal base, or price is already cached.
        if !settings.ai_enabled
            || !settings.ai_auto_evaluate
            || (!is_local && key.is_none())
            || item.rarity == ItemRarity::Normal
            || (settings.ai_skip_priced_items && market_price.is_some())
        {
            return Ok(deterministic_fallback(
                item,
                market_price,
                settings.min_value_exalted,
                response_lang,
            ));
        }

        self.call_byok_llm(
            settings,
            key,
            item,
            market_price,
            divine_to_exalted,
            None,
            build_ctx,
            build_fit,
            response_lang,
            tier,
        )
        .await
    }

    /// On-demand AI analysis triggered from the overlay button.
    /// Uses the user's own API key (BYOK) when configured, otherwise falls back to the rate-limited Cloud AI proxy.
    #[allow(clippy::too_many_arguments)]
    pub async fn ask_on_demand(
        &self,
        settings: &AppSettings,
        api_key: Option<&str>,
        cloud_endpoint: &str,
        item: &ParsedItem,
        market_price: Option<&CachedPrice>,
        divine_to_exalted: Option<f64>,
        trade_estimate: Option<&TradeEstimate>,
        build_ctx: Option<&BuildContext>,
        build_fit: Option<&BuildFitReport>,
        response_lang: &str,
    ) -> Result<AskAiResult, String> {
        let started = std::time::Instant::now();
        let is_local = Self::is_local_endpoint(&settings.ai_base_url);
        let key = api_key.map(str::trim).filter(|k| !k.is_empty());

        if settings.ai_enabled && (is_local || key.is_some()) {
            let verdict = self
                .call_byok_llm(
                    settings,
                    key,
                    item,
                    market_price,
                    divine_to_exalted,
                    trade_estimate,
                    build_ctx,
                    build_fit,
                    response_lang,
                    ModelTier::Fast,
                )
                .await?;
            return Ok(AskAiResult {
                verdict,
                remaining_today: None,
                daily_limit: None,
                used_cloud: false,
                latency_ms: started.elapsed().as_millis() as u64,
            });
        }

        if cloud_endpoint.is_empty() {
            return Err(if response_lang == "ru" {
                "Подключите свой API-ключ в Настройках для AI-разбора.".to_string()
            } else {
                "Configure an API key in Settings to use AI analysis.".to_string()
            });
        }

        let pre_score = if matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic) {
            Some(score_rare_item(item))
        } else {
            None
        };
        let user_payload = build_item_prompt_context(
            item,
            market_price,
            divine_to_exalted,
            pre_score.as_ref(),
            trade_estimate,
            build_ctx,
            build_fit,
            settings.min_value_exalted,
        );

        let url = format!("{}/v1/ai", cloud_endpoint.trim_end_matches('/'));
        let resp = self
            .http
            .post(&url)
            .json(&serde_json::json!({
                "item_context": user_payload,
                "lang": response_lang,
                "min_exalted": settings.min_value_exalted,
            }))
            .send()
            .await
            .map_err(|e| format!("Cloud AI request failed: {e}"))?;

        let status = resp.status();
        let parsed_resp: CloudAiResponse = resp
            .json()
            .await
            .map_err(|e| format!("Cloud AI HTTP {status}: invalid JSON ({e})"))?;

        if !status.is_success() {
            let msg = parsed_resp
                .message
                .or(parsed_resp.error)
                .unwrap_or_else(|| format!("Cloud AI HTTP {status}"));
            return Err(msg);
        }

        let content = parsed_resp
            .content
            .ok_or_else(|| "Cloud AI returned empty response".to_string())?;
        let model = parsed_resp
            .model
            .unwrap_or_else(|| "cloud-ai".to_string());
        let mut verdict = parse_ai_verdict_json(&content, pre_score.as_ref(), &model)?;
        apply_ai_guardrails(
            &mut verdict,
            item,
            market_price,
            trade_estimate,
            settings.min_value_exalted,
            response_lang,
        );

        Ok(AskAiResult {
            verdict,
            remaining_today: parsed_resp.remaining_today,
            daily_limit: parsed_resp.daily_limit,
            used_cloud: true,
            latency_ms: started.elapsed().as_millis() as u64,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn call_byok_llm(
        &self,
        settings: &AppSettings,
        key: Option<&str>,
        item: &ParsedItem,
        market_price: Option<&CachedPrice>,
        divine_to_exalted: Option<f64>,
        trade_estimate: Option<&TradeEstimate>,
        build_ctx: Option<&BuildContext>,
        build_fit: Option<&BuildFitReport>,
        response_lang: &str,
        tier: ModelTier,
    ) -> Result<ItemVerdict, String> {
        let is_local = Self::is_local_endpoint(&settings.ai_base_url);
        let pre_score = if matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic) {
            Some(score_rare_item(item))
        } else {
            None
        };

        let model = match tier {
            ModelTier::Fast => settings.fast_model.trim(),
            ModelTier::Smart => settings.smart_model.trim(),
        };
        if model.is_empty() {
            return Err("AI model name is empty in Settings".to_string());
        }

        let lang_instruction = if response_lang == "ru" {
            "Respond strictly in concise Russian (PoE 2 terms allowed: экзы, дивайны, префикс, суффикс, крафт, омен)."
        } else {
            "Respond strictly in concise English."
        };

        let system_prompt = format!(
            "You are a strict, veteran Path of Exile 2 trade & crafting assistant inside a compact in-game overlay.\n\
            POE 2 RULES:\n\
            1. NEVER invent exact currency prices. Cite market numbers ONLY if provided in `Verified Market Price` or `Live Trade Estimate`.\n\
            2. Tier numbering: T1 is BEST, higher numbers are lower tiers. Judge by ACTUAL STAT VALUES (Life, Res, DPS, Spirit, +Skills, MS), NOT tier number alone — Life/Armour/Damage have 10+ tiers so T4-T5 (+100 Life, 28% Res) are still solid rolls.\n\
            3. NO Crafting Bench exists in PoE 2 — never suggest 'adding a crafted mod'. Crafting uses Exalted Orbs, Omens, Essences, Chaos, Vaal, Runes/Soul Cores.\n\
            4. Attack weapons at ilvl 65+ with low DPS (<150 tDPS 1H / <260 tDPS 2H) and weak stats are `trash` — never `sell` or `craft`.\n\
            5. Action rules (anchor on `Local Heuristic Baseline`, `Verified Market Price`, and `Live Trade Estimate`): `sell` = strong tradeable endgame item (Grade A/S at ilvl 65+, or verified/trade price >= min threshold); `keep` = usable self-use/leveling gear (Grade B or low ilvl) not worth trading; `craft` = clean ilvl 65+ rare/magic base with strong rolls AND open slots worth an Exalt/Omen; `trash` = weak rolls/base or cheap commodity. Never mark Grade A/S (score >= 65) as `trash` without a fatal flaw. NEVER output `craft` for Unique or Corrupted items; set `craft_advice` to `null` for `trash`, Unique, Corrupted, or full 0P/0S items.\n\
            6. HARD MARKET RULE: If `Verified Market Price` or `Live Trade Estimate` is present and BELOW {:.1} Exalted (with no Vaal overroll), NEVER output `sell` — output `trash` (or `keep` only if useful for leveling). If NO market/trade price is provided, NEVER mention the sell threshold in `summary`.\n\
            7. WAYSTONES (Maps): When Class is Waystones / Путевые камни, evaluate map danger vs loot juice (Rarity/Pack/Maps/Revives), NOT gear prefixes/suffixes or crafting. Use `keep` for runnable maps, `sell` only for high-tier juiced T15+ maps, and `trash` for rippy/dangerous maps (e.g. -max res, less recovery, pen, stacked extra damage). Set `craft_advice` to `null`.\n\
            8. Write 1-2 complete, natural sentences (up to ~170 chars, NEVER cut off mid-word) in `summary` matching your `action`: for `trash`, state clearly what is weak or missing (never praise a trash item as 'good'); for `sell`/`keep`/`craft`, cite the 2-3 key mods/synergy. NEVER repeat item name/grade or write vague stubs. Keep `craft_advice` short and complete. {lang_instruction}\n\
            9. Output ONLY raw JSON (no markdown fences):\n\
            {{\"action\":\"trash\"|\"sell\"|\"craft\"|\"keep\",\"summary\":\"...\",\"craft_advice\":null|\"...\",\"key_mods\":[\"...\"],\"estimated_tier\":\"vendor\"|\"low\"|\"mid\"|\"high\"|\"chase\"}}",
            settings.min_value_exalted
        );

        let user_payload = build_item_prompt_context(
            item,
            market_price,
            divine_to_exalted,
            pre_score.as_ref(),
            trade_estimate,
            build_ctx,
            build_fit,
            settings.min_value_exalted,
        );

        let endpoint = format!(
            "{}/chat/completions",
            settings.ai_base_url.trim_end_matches('/')
        );

        let req_body = ChatCompletionRequest {
            model: model.to_string(),
            messages: vec![
                ChatMessage {
                    role: "system",
                    content: system_prompt,
                },
                ChatMessage {
                    role: "user",
                    content: user_payload,
                },
            ],
            temperature: 0.0,
            max_tokens: 800,
        };

        let mut req = self.http.post(&endpoint).json(&req_body);
        if let Some(k) = key {
            req = req.bearer_auth(k);
        } else if is_local {
            req = req.bearer_auth("local");
        }

        // OpenRouter recommended optional headers
        if settings.ai_base_url.contains("openrouter.ai") {
            req = req
                .header("HTTP-Referer", "https://github.com/StiJans/poe2-ai-assistant")
                .header("X-Title", "PoE2 AI Assistant");
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("AI request failed: {e}"))?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let snippet: String = body.chars().take(220).collect();
            return Err(format!("AI HTTP {status}: {snippet}"));
        }

        let completion: ChatCompletionResponse = resp
            .json()
            .await
            .map_err(|e| format!("Invalid AI JSON response: {e}"))?;

        let content = completion
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .ok_or_else(|| "AI returned empty response".to_string())?;

        let mut verdict = parse_ai_verdict_json(&content, pre_score.as_ref(), model)?;
        apply_ai_guardrails(
            &mut verdict,
            item,
            market_price,
            trade_estimate,
            settings.min_value_exalted,
            response_lang,
        );
        Ok(verdict)
    }

    /// Lightweight connectivity check for Settings ("Test Connection").
    pub async fn test_connection(
        &self,
        base_url: &str,
        model: &str,
        api_key: Option<&str>,
    ) -> Result<String, String> {
        let is_local = Self::is_local_endpoint(base_url);
        let key = api_key.map(str::trim).filter(|k| !k.is_empty());
        if !is_local && key.is_none() {
            return Err("API key is required for remote providers".to_string());
        }

        let endpoint = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let body = ChatCompletionRequest {
            model: model.trim().to_string(),
            messages: vec![ChatMessage {
                role: "user",
                content: "Reply with OK".to_string(),
            }],
            temperature: 0.0,
            max_tokens: 8,
        };

        let mut req = self.http.post(&endpoint).json(&body);
        if let Some(k) = key {
            req = req.bearer_auth(k);
        } else if is_local {
            req = req.bearer_auth("local");
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("Connection error: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            let snippet: String = text.chars().take(180).collect();
            return Err(format!("HTTP {status}: {snippet}"));
        }

        Ok(format!("Connected to {model}"))
    }

    /// Fetches chat models from an OpenAI-compatible `/models` endpoint and checks
    /// whether `current_model` is still listed by the provider.
    pub async fn fetch_models(
        &self,
        base_url: &str,
        api_key: Option<&str>,
        current_model: Option<&str>,
    ) -> Result<AiModelsResult, String> {
        let is_local = Self::is_local_endpoint(base_url);
        let key = api_key.map(str::trim).filter(|k| !k.is_empty());
        let endpoint = format!("{}/models", base_url.trim_end_matches('/'));

        let mut req = self.http.get(&endpoint);
        if let Some(k) = key {
            req = req.bearer_auth(k);
        } else if is_local {
            req = req.bearer_auth("local");
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("Failed to fetch models: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            let snippet: String = text.chars().take(140).collect();
            return Err(format!("HTTP {status}: {snippet}"));
        }

        let list: ModelsListResponse = resp
            .json()
            .await
            .map_err(|e| format!("Invalid /models JSON: {e}"))?;

        let cur_norm = current_model
            .map(|s| s.trim().trim_start_matches("models/").to_lowercase())
            .filter(|s| !s.is_empty());
        let current_available = match &cur_norm {
            Some(target) => list.data.iter().any(|m| {
                m.id.trim()
                    .trim_start_matches("models/")
                    .eq_ignore_ascii_case(target)
            }),
            None => false,
        };

        let is_openrouter = base_url.to_lowercase().contains("openrouter.ai");
        let mut out: Vec<AiModelOption> = list
            .data
            .into_iter()
            .filter_map(|m| {
                let id = m.id.trim().trim_start_matches("models/").to_string();
                let lower = id.to_lowercase();
                if id.is_empty()
                    || lower.contains(":batch")
                    || lower.contains(":free")
                    || lower.contains(":extended")
                    || lower.contains(":thinking")
                    || lower.contains("-image")
                    || lower.contains("embedding")
                    || lower.contains("whisper")
                    || lower.contains("tts")
                    || lower.contains("dall-e")
                    || lower.contains("moderation")
                    || lower.contains("sora")
                    || lower.contains("realtime")
                    || lower.contains("audio")
                    || lower.contains("transcribe")
                    || lower.contains("imagen")
                    || lower.contains("veo")
                    || lower.contains("preview")
                    || lower.contains("reasoner")
                    || lower.contains("thinking")
                    || lower.contains("coder")
                    || lower.contains("cyber")
                    || lower.contains("-2024-")
                    || lower.contains("-2025-")
                    || lower.contains("-2026-")
                {
                    return None;
                }

                let prompt_per_m = m
                    .pricing
                    .and_then(|pr| pr.prompt)
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|p| p * 1_000_000.0);

                if is_openrouter {
                    let is_auto = lower == "openrouter/auto";
                    let is_fast_family = lower.starts_with("google/gemini-") && lower.contains("flash")
                        || lower.starts_with("openai/gpt-")
                            && (lower.contains("mini") || lower.contains("nano"))
                        || lower.starts_with("deepseek/deepseek-chat")
                        || lower.starts_with("anthropic/claude-haiku");
                    if !is_auto && !is_fast_family {
                        return None;
                    }
                    // Skip overly expensive models (> $1.20 / 1M prompt tokens)
                    if !is_auto && prompt_per_m.is_some_and(|p| p > 1.20) {
                        return None;
                    }
                } else if !is_local {
                    // For direct OpenAI / Gemini / DeepSeek endpoints, keep fast non-reasoning chat models.
                    let is_fast = lower.contains("flash")
                        || lower.contains("mini")
                        || lower.contains("nano")
                        || lower == "deepseek-chat"
                        || lower == "gpt-4o";
                    if !is_fast {
                        return None;
                    }
                }

                let hint = if lower == "openrouter/auto" {
                    "auto".to_string()
                } else if let Some(per_m) = prompt_per_m {
                    if per_m > 0.0 && per_m < 100.0 {
                        format!("${per_m:.2}/1M")
                    } else if per_m == 0.0 {
                        "free".to_string()
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                Some(AiModelOption { id, hint })
            })
            .collect();

        let priority = |id: &str| -> u8 {
            let l = id.to_lowercase();
            if l == "openrouter/auto" {
                0
            } else if l.contains("gemini-3.5-flash-lite") || l.contains("gpt-5-mini") || l.contains("gpt-4o-mini") {
                1
            } else if l.starts_with("google/gemini-3") || l.starts_with("gemini-") {
                2
            } else if l.starts_with("openai/gpt-") || l.starts_with("gpt-") {
                3
            } else if l.starts_with("deepseek/") || l.starts_with("deepseek-") {
                4
            } else if l.starts_with("anthropic/claude-haiku") {
                5
            } else {
                6
            }
        };

        out.sort_by(|a, b| priority(&a.id).cmp(&priority(&b.id)).then_with(|| a.id.cmp(&b.id)));
        out.dedup_by(|a, b| a.id == b.id);
        out.truncate(if is_local { 25 } else { 15 });
        Ok(AiModelsResult {
            models: out,
            current_available,
        })
    }

    /// Formats precomputed `StatEngine` deltas into a short explanation.
    pub async fn explain_passive_report(
        &self,
        settings: &AppSettings,
        api_key: Option<&str>,
        report: &NodeDeltaReport,
        build: Option<&BuildContext>,
        response_lang: &str,
    ) -> Result<String, String> {
        let is_local = Self::is_local_endpoint(&settings.ai_base_url);
        let key = api_key.map(str::trim).filter(|k| !k.is_empty());
        if !is_local && key.is_none() {
            return Err("No API key".to_string());
        }

        let model = settings.fast_model.trim();
        if model.is_empty() {
            return Err("Model empty".to_string());
        }

        let lang_note = if response_lang == "ru" {
            "Answer in concise Russian (max 2 short sentences)."
        } else {
            "Answer in concise English (max 2 short sentences)."
        };

        let system = format!(
            "You are a Path of Exile 2 passive tree advisor.\n\
            STRICT RULE: NEVER recalculate or invent percentages. Cite ONLY the exact pre-computed numbers provided.\n\
            {lang_note}"
        );

        let nearby_str = if report.better_nearby.is_empty() {
            "none".to_string()
        } else {
            report
                .better_nearby
                .iter()
                .map(|n| format!("{} (+{:.1}% DPS in {} pts)", n.name, n.dps_delta_pct, n.steps))
                .collect::<Vec<_>>()
                .join(", ")
        };

        let build_line = build
            .map(|b| {
                format!(
                    "Build: {} (Lv {}, Res F/C/L/Ch: {}/{}/{}/{})",
                    b.name, b.level, b.fire_res, b.cold_res, b.lightning_res, b.chaos_res
                )
            })
            .unwrap_or_else(|| "Build: generic endgame".to_string());

        let user = format!(
            "{build_line}\nNode: {} (cost: {} pt, rec: {})\nStats: {}\nExact Calculated Delta: {:+.1}% DPS ({:+.1}%/pt), {:+.1}% EHP, Res Δ {:?}, Attr Δ {:?}, Spirit Δ {}\nCloses Resist Gaps: {:?}\nStronger Nearby Nodes: {nearby_str}",
            report.node_name,
            report.points_cost,
            report.recommendation,
            report.stats.join("; "),
            report.dps_delta_pct,
            report.dps_per_point,
            report.ehp_delta_pct,
            report.res_deltas,
            report.attr_deltas,
            report.spirit_delta,
            report.closes_res_gaps
        );

        let endpoint = format!(
            "{}/chat/completions",
            settings.ai_base_url.trim_end_matches('/')
        );
        let req_body = ChatCompletionRequest {
            model: model.to_string(),
            messages: vec![
                ChatMessage {
                    role: "system",
                    content: system,
                },
                ChatMessage {
                    role: "user",
                    content: user,
                },
            ],
            temperature: 0.15,
            max_tokens: 150,
        };

        let mut req = self.http.post(&endpoint).json(&req_body);
        if let Some(k) = key {
            req = req.bearer_auth(k);
        } else {
            req = req.bearer_auth("local");
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("AI passive explain failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("AI HTTP {}", resp.status()));
        }

        let completion: ChatCompletionResponse = resp
            .json()
            .await
            .map_err(|e| format!("Invalid AI JSON: {e}"))?;
        completion
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Empty AI explanation".to_string())
    }
}

impl Default for AiClient {
    fn default() -> Self {
        Self::new()
    }
}

fn sanitize_optional_text(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_string()).filter(|s| {
        if s.is_empty() {
            return false;
        }
        let low = s.to_lowercase();
        !matches!(low.as_str(), "null" | "none" | "n/a" | "na" | "-" | "нет")
    })
}

fn parse_ai_verdict_json(
    content: &str,
    pre_score: Option<&crate::parser::LocalScoreReport>,
    model: &str,
) -> Result<ItemVerdict, String> {
    let cleaned = extract_json_object(content);
    let parsed: RawAiVerdict = serde_json::from_str(cleaned)
        .map_err(|e| format!("Failed to parse AI verdict JSON: {e}"))?;

    let action = match parsed.action.trim().to_lowercase().as_str() {
        "sell" => VerdictAction::Sell,
        "craft" => VerdictAction::Craft,
        "keep" => VerdictAction::Keep,
        _ => VerdictAction::Trash,
    };

    Ok(ItemVerdict {
        action,
        action_label: None,
        summary: parsed.summary.trim().to_string(),
        craft_advice: sanitize_optional_text(parsed.craft_advice),
        key_mods: parsed.key_mods.into_iter().take(3).collect(),
        highlights: pre_score
            .as_ref()
            .map(|s| s.highlights.clone())
            .unwrap_or_default(),
        local_score: pre_score.as_ref().map(|s| s.score),
        score_grade: pre_score.as_ref().map(|s| s.grade.clone()),
        score_breakdown: pre_score
            .as_ref()
            .map(|s| s.breakdown.clone())
            .unwrap_or_default(),
        estimated_tier: if parsed.estimated_tier.is_empty() {
            "low".to_string()
        } else {
            parsed.estimated_tier.to_lowercase()
        },
        model_used: model.to_string(),
        from_ai: true,
    })
}

fn apply_ai_guardrails(
    verdict: &mut ItemVerdict,
    item: &ParsedItem,
    market_price: Option<&CachedPrice>,
    trade_estimate: Option<&TradeEstimate>,
    min_exalted: f64,
    response_lang: &str,
) {
    let ru = response_lang == "ru";
    let has_overroll = item.mods.iter().any(|m| m.is_overroll);

    let known_price = trade_estimate
        .filter(|est| est.sample_count >= 1)
        .map(|est| est.median_exalted)
        .or_else(|| market_price.map(|p| p.exalted_value));

    // Uniques, Corrupted, and Trash items cannot be Exalt/Omen-crafted.
    if item.rarity == ItemRarity::Unique || item.corrupted || verdict.action == VerdictAction::Trash {
        verdict.craft_advice = None;
        if verdict.action == VerdictAction::Craft {
            verdict.action = if known_price.is_some_and(|p| p >= min_exalted) {
                VerdictAction::Sell
            } else if verdict.local_score.is_some_and(|s| s >= 45) {
                VerdictAction::Keep
            } else {
                VerdictAction::Trash
            };
        }
    }

    // Discard hallucinated LLM craft advice that contradicts actual open Prefix/Suffix counts.
    if let Some(advice) = &verdict.craft_advice {
        let low = advice.to_lowercase();
        let bad_prefix = item.open_prefixes == Some(0)
            && (low.contains("add a prefix")
                || low.contains("third prefix")
                || low.contains("open prefix")
                || low.contains("добавить префикс")
                || low.contains("третий префикс"));
        let bad_suffix = item.open_suffixes == Some(0)
            && (low.contains("add a suffix")
                || low.contains("third suffix")
                || low.contains("open suffix")
                || low.contains("добавить суффикс")
                || low.contains("третий суффикс"));
        if bad_prefix || bad_suffix {
            verdict.craft_advice = None;
        }
    }

    // Never recommend SELL when verified market/trade price is below the user's sell threshold (unless Vaal-overrolled).
    if verdict.action == VerdictAction::Sell
        && !has_overroll
        && known_price.is_some_and(|p| p < min_exalted)
    {
        let p = known_price.unwrap_or(0.0);
        if item.rarity == ItemRarity::Unique || item.rarity == ItemRarity::Currency {
            verdict.action = VerdictAction::Trash;
            verdict.summary = if ru {
                format!(
                    "Рынок ~{p:.1} экз, ниже порога ({min_exalted:.0} экз), продавать невыгодно."
                )
            } else {
                format!(
                    "Market ~{p:.1} ex, below your sell threshold ({min_exalted:.0} ex), not worth listing."
                )
            };
        } else {
            verdict.action = if verdict.local_score.is_some_and(|s| s >= 45) {
                VerdictAction::Keep
            } else {
                VerdictAction::Trash
            };
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_item_prompt_context(
    item: &ParsedItem,
    market_price: Option<&CachedPrice>,
    divine_to_exalted: Option<f64>,
    pre_score: Option<&crate::parser::LocalScoreReport>,
    trade_estimate: Option<&TradeEstimate>,
    build_ctx: Option<&BuildContext>,
    build_fit: Option<&BuildFitReport>,
    min_exalted: f64,
) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "Item: {} ({}) | Class: {} | Rarity: {:?}",
        item.name, item.base_type, item.item_class, item.rarity
    ));
    if let Some(ilvl) = item.item_level {
        lines.push(format!("Item Level: {ilvl}"));
    }
    if let Some(spirit) = item.spirit {
        lines.push(format!("Spirit: {spirit}"));
    }
    if item.sockets > 0 {
        lines.push(format!("Sockets: {}", item.sockets));
    }
    if let Some(ws) = &item.weapon_stats {
        lines.push(format!(
            "Weapon DPS: {:.1} total ({:.1} phys, {:.1} elem), {:.2} APS, crit: {:?}",
            ws.total_dps, ws.physical_dps, ws.elemental_dps, ws.attacks_per_second, ws.crit_chance
        ));
    }
    if item.defences.armour.is_some()
        || item.defences.evasion.is_some()
        || item.defences.energy_shield.is_some()
    {
        lines.push(format!(
            "Defences: AR={:?} EV={:?} ES={:?} Block={:?}",
            item.defences.armour,
            item.defences.evasion,
            item.defences.energy_shield,
            item.defences.block_chance
        ));
    }
    if item.open_prefixes.is_some() || item.open_suffixes.is_some() {
        let op = item.open_prefixes.unwrap_or(0);
        let os = item.open_suffixes.unwrap_or(0);
        let p_note = if op == 0 { "0 Prefixes (FULL)" } else { "" };
        let s_note = if os == 0 { "0 Suffixes (FULL)" } else { "" };
        let p_str = if p_note.is_empty() {
            format!("{op} open Prefix(es)")
        } else {
            p_note.to_string()
        };
        let s_str = if s_note.is_empty() {
            format!("{os} open Suffix(es)")
        } else {
            s_note.to_string()
        };
        lines.push(format!("Open Affixes: {p_str}, {s_str}"));
    }
    if matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic) {
        if let Some(meta) = crate::parser::poe2db::build_ai_slot_meta(
            &item.item_class,
            item.item_level,
            item.open_prefixes,
            item.open_suffixes,
        ) {
            lines.push(meta);
        }
    }
    if item.corrupted {
        lines.push("Status: Corrupted".to_string());
    }

    if !item.mods.is_empty() {
        lines.push("Mods:".to_string());
        for m in &item.mods {
            let tag = match m.kind {
                ModKind::Implicit => "[implicit]",
                ModKind::Enchant => "[enchant]",
                ModKind::Rune => "[rune]",
                ModKind::Fractured => "[fractured]",
                ModKind::Desecrated => "[desecrated]",
                ModKind::Explicit => match (m.affix_type, m.tier) {
                    (Some(AffixType::Prefix), Some(t)) => {
                        lines.push(format!("  - [Prefix T{t}] {}", m.text));
                        continue;
                    }
                    (Some(AffixType::Suffix), Some(t)) => {
                        lines.push(format!("  - [Suffix T{t}] {}", m.text));
                        continue;
                    }
                    _ => "[explicit]",
                },
            };
            lines.push(format!("  - {tag} {}", m.text));
        }
    }

    if let Some(sc) = pre_score {
        lines.push(format!(
            "Local Heuristic Baseline: {}/100 (Grade {}, suggested: {})",
            sc.score, sc.grade, sc.suggested_action
        ));
    }
    if let Some(est) = trade_estimate {
        if est.sample_count > 0 {
            lines.push(format!(
                "Live Trade Estimate: {:.1}-{:.1} Exalted (median {:.1} Exalted, {} matching lots)",
                est.min_exalted, est.max_exalted, est.median_exalted, est.total_matches
            ));
        }
    }
    if let Some(price) = market_price {
        lines.push(format!(
            "Verified Market Price ({}): {:.2} Exalted ({:.3} Divine)",
            price.source, price.exalted_value, price.divine_value
        ));
    } else {
        lines.push("Verified Market Price: none (Rare/unindexed — do NOT invent exact price)".to_string());
    }

    if let Some(rate) = divine_to_exalted {
        lines.push(format!("League Rate: 1 Divine = {:.1} Exalted", rate));
    }
    if let Some(b) = build_ctx {
        lines.push(format!(
            "Active Player Build: {} (Lv {}, {}, Main: {}, Res F/C/L/Ch: {}/{}/{}/{}, Attr S/D/I: {}/{}/{})",
            b.name,
            b.level,
            b.ascendancy,
            b.main_skill,
            b.fire_res,
            b.cold_res,
            b.lightning_res,
            b.chaos_res,
            b.strength,
            b.dexterity,
            b.intelligence
        ));
    }
    if let Some(fit) = build_fit {
        if !fit.notes.is_empty() {
            let joined: Vec<&str> = fit.notes.iter().map(|n| n.text.as_str()).collect();
            lines.push(format!("Deterministic Build Fit: {}", joined.join("; ")));
        }
    }
    lines.push(format!("User Min Sell Threshold: {:.1} Exalted", min_exalted));
    lines.join("\n")
}

fn is_two_hand_or_body_class(cls_low: &str) -> bool {
    cls_low.contains("body")
        || cls_low.contains("доспех")
        || cls_low.contains("two hand")
        || cls_low.contains("двуручн")
        || cls_low.contains("bow")
        || cls_low.contains("лук")
        || cls_low.contains("crossbow")
        || cls_low.contains("арбалет")
        || cls_low.contains("самострел")
        || cls_low.contains("quartersta")
        || cls_low.contains("stave")
        || cls_low.contains("staff")
        || cls_low.contains("посох")
        || cls_low.contains("talisman")
        || cls_low.contains("талисман")
}

fn is_salvageable_gear_class(cls_low: &str) -> bool {
    !(cls_low.contains("ring")
        || cls_low.contains("кольц")
        || cls_low.contains("amulet")
        || cls_low.contains("амулет")
        || cls_low.contains("belt")
        || cls_low.contains("пояс")
        || cls_low.contains("ремен")
        || cls_low.contains("jewel")
        || cls_low.contains("самоцвет")
        || cls_low.contains("flask")
        || cls_low.contains("флакон")
        || cls_low.contains("charm")
        || cls_low.contains("оберег")
        || cls_low.contains("waystone")
        || cls_low.contains("путев")
        || cls_low.contains("tablet")
        || cls_low.contains("плитк")
        || cls_low.contains("скрижал")
        || cls_low.contains("relic")
        || cls_low.contains("реликв"))
}

fn has_exceptional_base_properties(item: &ParsedItem) -> bool {
    if item.corrupted {
        return false;
    }
    let cls_low = item.item_class.to_lowercase();
    if !is_salvageable_gear_class(&cls_low) {
        return false;
    }
    let raw_base_low = item.base_type.to_lowercase();
    let has_exc_prefix = raw_base_low.starts_with("exceptional ")
        || raw_base_low.starts_with("образцовый ")
        || raw_base_low.starts_with("образцовая ")
        || raw_base_low.starts_with("образцовое ")
        || raw_base_low.starts_with("образцовые ");
    let has_exc_quality = item.quality.unwrap_or(0) > 20;
    let is_body_or_2h = is_two_hand_or_body_class(&cls_low);
    let has_exc_sockets = (is_body_or_2h && item.sockets >= 3) || (!is_body_or_2h && item.sockets >= 2);
    has_exc_prefix || has_exc_quality || has_exc_sockets
}

fn evaluate_normal_base(item: &ParsedItem, ru: bool) -> Option<ItemVerdict> {
    let base_low = item.canonical_lookup_name.to_lowercase();
    let raw_base_low = item.base_type.to_lowercase();

    // 0. Exceptional bases (>20% quality or extra sockets beyond normal cap) must NEVER go to Salvage Bench!
    if has_exceptional_base_properties(item) {
        let ilvl_part = item
            .item_level
            .map(|lv| format!(" (ilvl {lv})"))
            .unwrap_or_default();
        let detail = if let Some(q) = item.quality.filter(|&q| q > 20) {
            if ru {
                format!("+{q}% качества (выше лимита 20%)")
            } else {
                format!("+{q}% Quality (above 20% cap)")
            }
        } else if item.sockets >= 2 {
            if ru {
                format!("{} гнёзд(а) (сверх обычного лимита)", item.sockets)
            } else {
                format!("{} sockets (above normal cap)", item.sockets)
            }
        } else if ru {
            "образцовая база".to_string()
        } else {
            "exceptional crafting base".to_string()
        };
        return Some(ItemVerdict {
            action: VerdictAction::Keep,
            action_label: Some(if ru { "ОБРАЗЦОВАЯ" } else { "EXCEPTIONAL" }.to_string()),
            summary: if ru {
                format!("Образцовая крафт-база{ilvl_part}: {detail}. Не разбирайте на верстаке, проверьте цену через Trade.")
            } else {
                format!("Exceptional crafting base{ilvl_part}: {detail}. Do NOT salvage, check live Trade price.")
            },
            craft_advice: None,
            key_mods: vec![],
            highlights: vec!["Exceptional Base".to_string()],
            local_score: None,
            score_grade: None,
            score_breakdown: vec![],
            estimated_tier: "mid".to_string(),
            model_used: "exceptional-base".to_string(),
            from_ai: false,
        });
    }

    let chance_target: Option<(&str, &str)> = if base_low.contains("stellar amulet")
        || raw_base_low.contains("звёздный амулет")
        || raw_base_low.contains("звездный амулет")
    {
        Some(("Astramentis", "Астраментис (Astramentis)"))
    } else if base_low.contains("heavy belt")
        || raw_base_low.contains("тяжёлый ремень")
        || raw_base_low.contains("тяжелый ремень")
        || raw_base_low.contains("тяжёлый пояс")
        || raw_base_low.contains("тяжелый пояс")
    {
        Some(("Headhunter", "Охотник за головами (Headhunter)"))
    } else if base_low.contains("utility belt")
        || raw_base_low.contains("практичный ремень")
    {
        Some(("Mageblood", "Волшебная кровь (Mageblood)"))
    } else if base_low.contains("sapphire ring") || raw_base_low.contains("кольцо с сапфиром") {
        Some(("Dream Fragments", "Фрагменты сновидений (Dream Fragments)"))
    } else {
        None
    };

    if let Some((target_en, target_ru)) = chance_target {
        return Some(ItemVerdict {
            action: VerdictAction::Sell,
            action_label: Some(if ru { "БАЗА" } else { "CHANCE BASE" }.to_string()),
            summary: if ru {
                format!(
                    "Ценная база под Сферу удачи ({target_ru}): имеет спрос на рынке."
                )
            } else {
                format!(
                    "Valuable white Chance Orb base ({target_en}): do NOT vendor, sell in bulk or Chance Orb."
                )
            },
            craft_advice: Some(if ru {
                "Белые базы этого типа скупают под Сферу удачи (Orb of Chance).".to_string()
            } else {
                "Players buy white copies of this base for Orb of Chance gambling.".to_string()
            }),
            key_mods: vec![],
            highlights: vec!["Chance Base".to_string()],
            local_score: None,
            score_grade: None,
            score_breakdown: vec![],
            estimated_tier: "mid".to_string(),
            model_used: "chance-base".to_string(),
            from_ai: false,
        });
    }

    // Special endgame crafting / enchanted white bases (Distorted/Twisted Amulet with double-allocates,
    // Breach Ring, Ritual Dusk/Gloam/Tenebrous Ring, or any Normal item carrying Enchant/Anoint mods).
    let enchant_mods: Vec<&crate::parser::ItemMod> = item
        .mods
        .iter()
        .filter(|m| m.kind == crate::parser::ModKind::Enchant)
        .collect();
    let is_special_craft_base = [
        "distorted amulet",
        "искажённый амулет",
        "искаженный амулет",
        "twisted amulet",
        "искривлённый амулет",
        "искривленный амулет",
        "breach ring",
        "кольцо разлома",
        "dusk ring",
        "сумеречное кольцо",
        "gloam ring",
        "мглистое кольцо",
        "penumbra ring",
        "кольцо полутени",
        "tenebrous ring",
        "тусклое кольцо",
        "dusk amulet",
        "сумеречный амулет",
        "gloam amulet",
        "мглистый амулет",
        "penumbra amulet",
        "амулет полутени",
        "tenebrous amulet",
        "тусклый амулет",
    ]
    .iter()
    .any(|kw| base_low.contains(kw) || raw_base_low.contains(kw));
    if !enchant_mods.is_empty() || is_special_craft_base {
        let breakdown: Vec<ScoreFactor> = enchant_mods
            .iter()
            .map(|m| ScoreFactor {
                label: m.text.clone(),
                points: 10,
                quality: crate::parser::RollQuality::Good,
                tier: None,
                affix_kind: Some("enchant".to_string()),
                is_hybrid: false,
                roll_pct: None,
                min_value: None,
                max_value: None,
                tier_bands: Vec::new(),
                is_avg_bounds: false,
            })
            .collect();
        let key_mods: Vec<String> = enchant_mods.iter().map(|m| m.text.clone()).collect();
        return Some(ItemVerdict {
            action: VerdictAction::Keep,
            action_label: Some(if ru { "ПРОВЕРИТЬ" } else { "CHECK TRADE" }.to_string()),
            summary: if !enchant_mods.is_empty() {
                if ru {
                    "Особая база с зачарованием/пассивками: цена зависит от комбинации пассивок, проверьте через Trade.".to_string()
                } else {
                    "Special enchanted base: price depends on allocated passives, click Trade to check live listings.".to_string()
                }
            } else if ru {
                "Особая крафт-база (Ритуал / Разлом): проверьте цену через Trade перед продажей или крафтом.".to_string()
            } else {
                "Special endgame crafting base (Ritual / Breach): click Trade to check base value.".to_string()
            },
            craft_advice: None,
            key_mods,
            highlights: vec![if !enchant_mods.is_empty() {
                "Enchanted Base".to_string()
            } else {
                "Special Base".to_string()
            }],
            local_score: None,
            score_grade: None,
            score_breakdown: breakdown,
            estimated_tier: "mid".to_string(),
            model_used: "special-base".to_string(),
            from_ai: false,
        });
    }

    if item.item_level.unwrap_or(0) >= 82 {
        let ilvl = item.item_level.unwrap_or(82);
        return Some(ItemVerdict {
            action: VerdictAction::Craft,
            action_label: Some(if ru { "БАЗА" } else { "CRAFT BASE" }.to_string()),
            summary: if ru {
                format!(
                    "Высокоуровневая база (ilvl {ilvl}): доступен пул модификаторов 1-го тира."
                )
            } else {
                format!(
                    "High-ilvl white crafting base (ilvl {ilvl}): unlocks T1 mod pool for Transmute/Aug or Essence craft."
                )
            },
            craft_advice: None,
            key_mods: vec![],
            highlights: vec![format!("ilvl {ilvl} Base")],
            local_score: None,
            score_grade: None,
            score_breakdown: vec![],
            estimated_tier: "mid".to_string(),
            model_used: "craft-base".to_string(),
            from_ai: false,
        });
    }

    None
}

fn quest_item_verdict(item: &ParsedItem, lang: &str) -> ItemVerdict {
    let ru = lang == "ru";
    let summary = if ru {
        format!(
            "Квестовый предмет ({}): не подлежит торговле.",
            item.name
        )
    } else {
        format!(
            "Quest item ({}): untradeable. Use or turn it in for character progression.",
            item.name
        )
    };

    ItemVerdict {
        action: VerdictAction::Keep,
        action_label: Some(if ru { "КВЕСТ" } else { "QUEST" }.to_string()),
        summary,
        craft_advice: None,
        key_mods: vec![],
        highlights: vec![],
        local_score: None,
        score_grade: None,
        score_breakdown: vec![],
        estimated_tier: "quest".to_string(),
        model_used: "quest-item".to_string(),
        from_ai: false,
    }
}

fn unidentified_verdict(item: &ParsedItem, lang: &str) -> ItemVerdict {
    let ru = lang == "ru";
    let ilvl_note = item
        .item_level
        .map(|lv| format!(" (ilvl {lv})"))
        .unwrap_or_default();

    let summary = if item.rarity == ItemRarity::Unique {
        if ru {
            format!(
                "Неопознанный уникальный предмет{ilvl_note}: требуется опознание для оценки цены."
            )
        } else {
            format!(
                "Unidentified Unique{ilvl_note}: identify it first (Scroll of Wisdom / Hooded One) to reveal its name and price."
            )
        }
    } else if ru {
        format!(
            "Неопознанный предмет{ilvl_note}: требуется опознание для оценки модификаторов."
        )
    } else {
        format!(
            "Unidentified item{ilvl_note}: identify it first to evaluate its mods and Score."
        )
    };

    ItemVerdict {
        action: VerdictAction::Keep,
        action_label: Some(if ru { "ОПОЗНАТЬ" } else { "IDENTIFY" }.to_string()),
        summary,
        craft_advice: None,
        key_mods: vec![],
        highlights: vec![],
        local_score: None,
        score_grade: None,
        score_breakdown: vec![],
        estimated_tier: "unknown".to_string(),
        model_used: "unidentified".to_string(),
        from_ai: false,
    }
}

pub(crate) fn deterministic_fallback(
    item: &ParsedItem,
    market_price: Option<&CachedPrice>,
    min_exalted: f64,
    lang: &str,
) -> ItemVerdict {
    let ru = lang == "ru";

    if let Some(price) = market_price {
        let is_currency = item.rarity == ItemRarity::Currency;
        let stack_count = item.stack_size.map(|(cur, _)| cur.max(1)).unwrap_or(1);
        let total_ex = if is_currency {
            price.exalted_value * (stack_count as f64)
        } else {
            price.exalted_value
        };
        let total_div = if is_currency {
            price.divine_value * (stack_count as f64)
        } else {
            price.divine_value
        };

        let cls_low = item.item_class.to_lowercase();
        let is_unique = item.rarity == ItemRarity::Unique;
        let is_unique_jewel =
            is_unique && (cls_low.contains("jewel") || cls_low.contains("самоцвет"));
        let is_unique_tablet = is_unique
            && (cls_low.contains("tablet")
                || cls_low.contains("плитк")
                || cls_low.contains("скрижал"));
        let is_body_or_2h = is_two_hand_or_body_class(&cls_low);
        let has_extra_vaal_socket = is_unique
            && item.corrupted
            && ((is_body_or_2h && item.sockets >= 3) || (!is_body_or_2h && item.sockets >= 2));
        let has_corrupted_enchant = is_unique
            && item.corrupted
            && item.mods.iter().any(|m| {
                if m.kind != ModKind::Enchant {
                    return false;
                }
                let l = m.text.to_lowercase();
                // Ignore filler Vaal enchants (attribute reqs, light radius, minor stun/regen) on 1 ex uniques.
                !(l.contains("attribute requirements")
                    || l.contains("требований к характеристикам")
                    || l.contains("light radius")
                    || l.contains("радиуса обзора")
                    || l.contains("stun threshold")
                    || l.contains("порогу оглушения"))
            });
        let has_corrupted_upside =
            is_unique && (item.has_overroll || has_extra_vaal_socket || has_corrupted_enchant);

        // Extract approximate market listing count from source like "poe2scout (6525 lots)"
        let listing_count: Option<u64> = price
            .source
            .split('(')
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .and_then(|n| n.parse::<u64>().ok());
        let max_mod_roll = item.mods.iter().filter_map(|m| m.roll_pct).max().unwrap_or(0);
        let has_premium_roll = is_unique
            && (item.has_overroll
                || item.avg_roll_pct.unwrap_or(0) >= 90
                || (max_mod_roll == 100 && listing_count.is_none_or(|c| c < 5000)));
        let needs_unique_check =
            is_unique_jewel || is_unique_tablet || has_corrupted_upside || has_premium_roll;

        let valuable = total_ex >= min_exalted;
        let is_chase_unique = is_unique && total_div >= 1.0;
        let is_high_unique = is_unique && !is_chase_unique && total_ex >= (min_exalted * 4.0).max(20.0);

        let action = if is_currency {
            if total_div >= 1.0 {
                VerdictAction::Sell
            } else {
                VerdictAction::Keep
            }
        } else if valuable {
            VerdictAction::Sell
        } else if needs_unique_check {
            VerdictAction::Keep
        } else {
            VerdictAction::Trash
        };

        let unique_grade: Option<String> = if is_unique {
            Some(
                if is_chase_unique {
                    "S"
                } else if is_high_unique {
                    "A"
                } else if valuable {
                    "B"
                } else if needs_unique_check {
                    "C"
                } else {
                    "D"
                }
                .to_string(),
            )
        } else {
            None
        };

        let tier = if total_div >= 5.0 {
            "chase"
        } else if total_div >= 1.0 {
            "high"
        } else if valuable || needs_unique_check {
            "mid"
        } else {
            "low"
        };

        let roll_note = item
            .avg_roll_pct
            .map(|pct| {
                if ru {
                    if pct >= 90 {
                        format!(" Топ-ролл ({pct}%): может стоить дороже базы.")
                    } else if pct >= 80 {
                        format!(" Хороший ролл ({pct}%).")
                    } else if pct <= 30 {
                        format!(" Низкий ролл ({pct}%).")
                    } else {
                        format!(" Средний ролл ({pct}%).")
                    }
                } else if pct >= 90 {
                    format!(" Top roll ({pct}%): may sell above base price.")
                } else if pct >= 80 {
                    format!(" Good roll ({pct}%).")
                } else if pct <= 30 {
                    format!(" Low roll ({pct}%).")
                } else {
                    format!(" Mid roll ({pct}%).")
                }
            })
            .unwrap_or_default();

        let overroll_note = if item.has_overroll {
            if ru {
                " Сверх максимума (Ваал): возможна наценка."
            } else {
                " Vaal overroll above max range: may sell above normal price."
            }
        } else {
            ""
        };

        let ex_str = if price.exalted_value < 1.0 {
            format!("{:.2}", price.exalted_value)
        } else if price.exalted_value >= 10.0
            || (price.exalted_value - price.exalted_value.round()).abs() < 0.05
        {
            format!("{:.0}", price.exalted_value)
        } else {
            format!("{:.1}", price.exalted_value)
        };
        let price_display = if price.divine_value >= 1.0 {
            if ru {
                format!("{:.2} див", price.divine_value)
            } else {
                format!("{:.2} div", price.divine_value)
            }
        } else if ru {
            format!("{ex_str} экз")
        } else {
            format!("{ex_str} ex")
        };

        let summary = if is_currency {
            let stack_part = if stack_count > 1 {
                if total_div >= 1.0 {
                    if ru {
                        format!(" (×{stack_count} = {:.2} див)", total_div)
                    } else {
                        format!(" (×{stack_count} = {:.2} div)", total_div)
                    }
                } else if ru {
                    format!(" (×{stack_count} = {:.1} экз)", total_ex)
                } else {
                    format!(" (×{stack_count} = {:.1} ex)", total_ex)
                }
            } else {
                String::new()
            };
            if ru {
                format!("Рынок ~{price_display}/шт{stack_part}. Торгуется на Бирже валюты.")
            } else {
                format!("Market ~{price_display} each{stack_part}. Tradeable on the Currency Exchange.")
            }
        } else if ru {
            if is_chase_unique {
                format!("Редкий дорогой уник: ~{price_display}.{roll_note}{overroll_note}")
            } else if valuable {
                format!(
                    "Рынок ~{price_display}, выше порога {:.0} экз, стоит продавать.{roll_note}{overroll_note}",
                    min_exalted
                )
            } else if is_unique_jewel {
                format!("Уникальный самоцвет (база ~{price_display}): цена сильно зависит от конкретных модов. Проверьте через Trade.")
            } else if is_unique_tablet {
                format!("Уникальная плитка (база ~{price_display}): цена сильно зависит от зарядов и роллов. Проверьте через Trade.")
            } else if has_corrupted_upside {
                let reason = if item.has_overroll {
                    "оверролл выше максимума"
                } else if has_extra_vaal_socket {
                    "дополнительное гнездо после Ваал"
                } else {
                    "осквернённое зачарование"
                };
                format!("База ~{price_display}, но есть {reason}. Проверьте цену через Trade.")
            } else if has_premium_roll {
                format!(
                    "База ~{price_display}, но максимальный ролл. Проверьте цену через Trade с фильтрами роллов.{roll_note}"
                )
            } else {
                format!(
                    "Рынок ~{price_display}, ниже порога ({:.0} экз), продавать невыгодно.{roll_note}{overroll_note}",
                    min_exalted
                )
            }
        } else if is_chase_unique {
            format!("Rare chase unique: ~{price_display}.{roll_note}{overroll_note}")
        } else if valuable {
            format!(
                "Market ~{price_display}, above your {:.0} ex threshold, worth selling.{roll_note}{overroll_note}",
                min_exalted
            )
        } else if is_unique_jewel {
            format!("Unique Jewel (floor ~{price_display}): price depends heavily on exact rolled mods. Check Trade.")
        } else if is_unique_tablet {
            format!("Unique Tablet (floor ~{price_display}): price depends heavily on remaining uses and rolls. Check Trade.")
        } else if has_corrupted_upside {
            let reason = if item.has_overroll {
                "Vaal overroll"
            } else if has_extra_vaal_socket {
                "extra corrupted socket"
            } else {
                "corrupted enchant"
            };
            format!("Base floor ~{price_display}, but has {reason}. Check Trade before vendoring.")
        } else if has_premium_roll {
            format!(
                "Base floor ~{price_display}, but max roll detected. Check Trade with roll filters before vendoring.{roll_note}"
            )
        } else {
            format!(
                "Market ~{price_display}, below your {:.0} ex threshold, safe to vendor/disenchant.{roll_note}{overroll_note}",
                min_exalted
            )
        };

        let overrolled_mods: Vec<String> = if is_unique && item.has_overroll {
            item.mods
                .iter()
                .filter(|m| m.is_overroll)
                .map(|m| m.text.clone())
                .collect()
        } else {
            vec![]
        };

        return ItemVerdict {
            action,
            action_label: if is_currency {
                Some(if ru { "ВАЛЮТА" } else { "CURRENCY" }.to_string())
            } else if is_chase_unique {
                Some(if ru { "ДЖЕКПОТ" } else { "CHASE" }.to_string())
            } else if !valuable && needs_unique_check {
                Some(if ru { "ПРОВЕРИТЬ" } else { "CHECK TRADE" }.to_string())
            } else {
                None
            },
            summary,
            craft_advice: None,
            key_mods: overrolled_mods,
            highlights: vec![],
            local_score: None,
            score_grade: unique_grade,
            score_breakdown: vec![],
            estimated_tier: tier.to_string(),
            model_used: "instant-market".to_string(),
            from_ai: false,
        };
    }

    // Normal (white) items: valuable Chance/ilvl 82+ bases, salvageable quality/sockets, or plain trash.
    if item.rarity == ItemRarity::Normal {
        if !item.corrupted {
            if let Some(verdict) = evaluate_normal_base(item, ru) {
                return verdict;
            }
        }
        let cls_low = item.item_class.to_lowercase();
        let is_map_like = cls_low.contains("waystone")
            || cls_low.contains("путев")
            || cls_low.contains("tablet")
            || cls_low.contains("скрижал")
            || cls_low.contains("плитк")
            || cls_low.contains("relic")
            || cls_low.contains("реликв");
        if !is_map_like {
            let ilvl_str = item
                .item_level
                .map(|lv| format!(" (ilvl {lv})"))
                .unwrap_or_default();
            let salvageable = item.quality.unwrap_or(0) >= 5 || item.sockets > 0;
            if salvageable {
                let summary = if ru {
                    format!("Обычная база с качеством/гнёздами{ilvl_str}: разберите на верстаке ради деталей или осколков.")
                } else {
                    format!("Normal item with quality/sockets{ilvl_str}: salvage at the Salvage Bench for scraps or shards.")
                };
                return ItemVerdict {
                    action: VerdictAction::Keep,
                    action_label: Some(if ru { "НА РАЗБОР" } else { "SALVAGE" }.to_string()),
                    summary,
                    craft_advice: None,
                    key_mods: vec![],
                    highlights: vec!["Salvage".to_string()],
                    local_score: None,
                    score_grade: None,
                    score_breakdown: vec![],
                    estimated_tier: "low".to_string(),
                    model_used: "normal-base".to_string(),
                    from_ai: false,
                };
            }
            let summary = if ru {
                format!("Обычная белая база{ilvl_str}: не представляет ценности для продажи или крафта.")
            } else {
                format!("Ordinary white base{ilvl_str}: no trade or crafting value, safe to skip.")
            };
            return ItemVerdict {
                action: VerdictAction::Trash,
                action_label: None,
                summary,
                craft_advice: None,
                key_mods: vec![],
                highlights: vec![],
                local_score: None,
                score_grade: None,
                score_breakdown: vec![],
                estimated_tier: "low".to_string(),
                model_used: "normal-base".to_string(),
                from_ai: false,
            };
        }
    }

    // Non-gear items (Currency, Trial Keys, Uniques, Gems) without a cached static price
    // should NOT be scored by the rare-gear roll scorer (which would unfairly rate them 0/100 TRASH).
    let cls_low_check = item.item_class.to_lowercase();
    let is_normal_tablet_or_waystone = item.rarity == ItemRarity::Normal
        && (cls_low_check.contains("waystone")
            || cls_low_check.contains("путев")
            || cls_low_check.contains("tablet")
            || cls_low_check.contains("скрижал")
            || cls_low_check.contains("плитк"));
    if !matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic) && !is_normal_tablet_or_waystone {
        let ilvl_str = item
            .item_level
            .map(|lv| format!(" (ilvl {lv})"))
            .unwrap_or_default();
        let summary = if ru {
            format!(
                "Нет фиксированной цены в кэше{ilvl_str}. Нажмите Trade для проверки лотов."
            )
        } else {
            format!(
                "No fixed price in local cache{ilvl_str}. Click Trade below to check live listings."
            )
        };
        return ItemVerdict {
            action: VerdictAction::Keep,
            action_label: Some(if ru { "ПРОВЕРИТЬ" } else { "CHECK TRADE" }.to_string()),
            summary,
            craft_advice: None,
            key_mods: vec![],
            highlights: vec![],
            local_score: None,
            score_grade: None,
            score_breakdown: vec![],
            estimated_tier: "mid".to_string(),
            model_used: "local-lookup".to_string(),
            from_ai: false,
        };
    }

    // Local heuristic scorer for Rare and Magic items.
    let report = score_rare_item(item);
    let action = match report.suggested_action {
        "sell" => VerdictAction::Sell,
        "craft" => VerdictAction::Craft,
        "keep" => VerdictAction::Keep,
        _ => VerdictAction::Trash,
    };
    let tier = if report.score >= 75 {
        "high"
    } else if report.score >= 50 {
        "mid"
    } else if report.score >= 30 {
        "low"
    } else {
        "vendor"
    };

    let cls_low = item.item_class.to_lowercase();
    let base_low = item.base_type.to_lowercase();
    let is_waystone = cls_low.contains("waystone")
        || cls_low.contains("путев")
        || base_low.contains("waystone")
        || base_low.contains("путев");
    let has_danger_mod = report
        .breakdown
        .iter()
        .any(|f| f.quality == crate::parser::scorer::RollQuality::Penalty);

    let is_exceptional_magic_rare =
        matches!(action, VerdictAction::Trash) && has_exceptional_base_properties(item);
    let is_salvageable_trash = matches!(action, VerdictAction::Trash)
        && !is_exceptional_magic_rare
        && !is_waystone
        && is_salvageable_gear_class(&cls_low)
        && (item.quality.unwrap_or(0) >= 5 || item.sockets > 0);

    let (action, action_label, summary_override) = if is_waystone {
        let lbl = match action {
            VerdictAction::Trash => if ru { "ОПАСНО" } else { "DANGER" },
            VerdictAction::Sell => if ru { "БЕЖАТЬ" } else { "RUN" },
            VerdictAction::Keep if has_danger_mod => if ru { "ОСТОРОЖНО" } else { "CAUTION" },
            _ => if ru { "БЕЖАТЬ" } else { "RUN" },
        };
        (action, Some(lbl.to_string()), None)
    } else if is_exceptional_magic_rare {
        let msg = if ru {
            "Образцовая база (>20% качества или доп. гнёзда): не разбирайте и не распыляйте, проверьте цену базы через Trade.".to_string()
        } else {
            "Exceptional base (>20% quality or extra sockets): do NOT salvage or disenchant, check base value on Trade.".to_string()
        };
        (
            VerdictAction::Keep,
            Some(if ru { "ОБРАЗЦОВАЯ" } else { "EXCEPTIONAL" }.to_string()),
            Some(msg),
        )
    } else if is_salvageable_trash {
        let reason = match (item.quality.filter(|&q| q >= 5), item.sockets > 0) {
            (Some(q), true) => if ru {
                format!("+{q}% качества и {} гнёзд(а)", item.sockets)
            } else {
                format!("+{q}% quality and {} socket(s)", item.sockets)
            },
            (Some(q), false) => if ru {
                format!("+{q}% качества")
            } else {
                format!("+{q}% quality")
            },
            (None, true) => if ru {
                format!("{} гнёзд(а)", item.sockets)
            } else {
                format!("{} socket(s)", item.sockets)
            },
            (None, false) => String::new(),
        };
        let msg = if ru {
            format!("Слабые статы, но есть {reason}: отнесите на Верстак разбора ради деталей/осколков вместо распыления.")
        } else {
            format!("Weak stats, but has {reason}: salvage at the Salvage Bench for scraps/shards instead of disenchanting.")
        };
        (
            VerdictAction::Keep,
            Some(if ru { "НА РАЗБОР" } else { "SALVAGE" }.to_string()),
            Some(msg),
        )
    } else {
        (action, None, None)
    };

    ItemVerdict {
        action,
        action_label,
        summary: summary_override.unwrap_or(if ru { report.summary_ru } else { report.summary_en }),
        craft_advice: if ru { report.craft_ru } else { report.craft_en },
        key_mods: report.key_mods,
        highlights: report.highlights,
        local_score: Some(report.score),
        score_grade: Some(report.grade),
        score_breakdown: report.breakdown,
        estimated_tier: tier.to_string(),
        model_used: "instant-scorer".to_string(),
        from_ai: false,
    }
}

fn extract_json_object(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if end > start {
            return &trimmed[start..=end];
        }
    }
    trimmed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_item;

    #[test]
    fn flags_normal_ru_stellar_amulet_as_valuable_chance_base() {
        let raw = "\
Класс предмета: Амулеты
Редкость: Обычный
Звёздный амулет
--------
Уровень предмета: 72
--------
+6 ко всем характеристикам (собственное)";
        let item = parse_item(raw).expect("valid normal stellar amulet");
        let verdict = evaluate_normal_base(&item, true).expect("should recognize chance base");
        assert_eq!(verdict.action, VerdictAction::Sell);
        assert!(verdict.summary.contains("Astramentis"));
    }

    #[test]
    fn overrolled_unique_with_low_floor_price_is_keep_not_trash() {
        let raw = "\
Класс предмета: Кольца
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
Осквернено";
        let item = parse_item(raw).expect("valid overrolled Polcirkeln");
        let floor = CachedPrice {
            item_name: "Полярный круг".to_string(),
            category: "Unique".to_string(),
            exalted_value: 1.0,
            divine_value: 0.01,
            chaos_value: Some(0.5),
            source: "trade2".to_string(),
            updated_at: 0,
        };
        let verdict = deterministic_fallback(&item, Some(&floor), 2.0, "ru");
        assert_eq!(verdict.action, VerdictAction::Keep);
        assert!(!verdict.summary.contains("продавать невыгодно"));
        assert!(verdict.key_mods.iter().any(|m| m.contains("32%")));
    }

    #[test]
    fn ordinary_white_ilvl65_boots_are_trash_and_socketed_white_is_salvage() {
        let plain_raw = "\
Класс предмета: Сапоги
Редкость: Обычный
Клёпаные сандалии
--------
Энергетический щит: 58
--------
Уровень предмета: 65";
        let plain = parse_item(plain_raw).expect("valid white boots");
        let v_plain = deterministic_fallback(&plain, None, 2.0, "ru");
        assert_eq!(v_plain.action, VerdictAction::Trash);

        let socketed_raw = "\
Класс предмета: Сапоги
Редкость: Обычный
Клёпаные сандалии
--------
Гнезда: S
--------
Уровень предмета: 65";
        let sock = parse_item(socketed_raw).expect("valid socketed white boots");
        let v_sock = deterministic_fallback(&sock, None, 2.0, "ru");
        assert_eq!(v_sock.action, VerdictAction::Keep);
        assert!(v_sock.summary.contains("верстаке"));
    }

    #[test]
    fn guardrails_block_ai_sell_on_cheap_unique_below_threshold() {
        let raw = "\
Класс предмета: Копья
Редкость: Уникальный
Цепное жало
Охотничье копьё
--------
Уровень предмета: 66
--------
{ Уникальное свойство }
25(20-25)% шанс изувечить при нанесении удара
{ Уникальное свойство }
Добавляет от 13(10-15) до 27(20-30) физического урона";
        let item = parse_item(raw).expect("valid unique spear");
        let price = CachedPrice {
            item_name: "Цепное жало".to_string(),
            category: "Unique".to_string(),
            exalted_value: 0.35,
            divine_value: 0.002,
            chaos_value: None,
            source: "poe.ninja".to_string(),
            updated_at: 0,
        };
        let mut verdict = parse_ai_verdict_json(
            r#"{"action":"sell","summary":"Уникальное копьё с неплохим уроном","craft_advice":"Докрафтить экзальтом","key_mods":[],"estimated_tier":"mid"}"#,
            None,
            "llama-4-scout",
        )
        .expect("valid json");

        apply_ai_guardrails(&mut verdict, &item, Some(&price), None, 2.0, "ru");
        assert_eq!(verdict.action, VerdictAction::Trash);
        assert!(verdict.craft_advice.is_none());
        assert!(verdict.summary.contains("ниже порога"));
    }

    #[test]
    fn currency_stack_gets_neutral_currency_label_never_trash() {
        let raw = "\
Item Class: Stackable Currency
Rarity: Currency
Blacksmith's Whetstone
--------
Stack Size: 22/20";
        let item = parse_item(raw).expect("valid currency");
        let price = CachedPrice {
            item_name: "Blacksmith's Whetstone".to_string(),
            category: "Currency".to_string(),
            exalted_value: 1.84,
            divine_value: 0.007,
            chaos_value: None,
            source: "poe.ninja".to_string(),
            updated_at: 0,
        };
        let v = deterministic_fallback(&item, Some(&price), 2.0, "en");
        assert_ne!(v.action, VerdictAction::Trash);
        assert_eq!(v.action_label.as_deref(), Some("CURRENCY"));
        assert!(v.summary.contains("×22"));
        assert!(!v.summary.contains("vendor"));
    }

    #[test]
    fn unique_ranks_assign_chase_s_trash_d_and_guard_jewels_and_corrupted_sockets() {
        // 1. Chase Unique (>= 1 div) -> Rank S + CHASE / ДЖЕКПОТ
        let chase_raw = "\
Item Class: Charms
Rarity: Unique
The Fall of the Axe
Silver Charm
--------
Item Level: 74";
        let chase = parse_item(chase_raw).unwrap();
        let chase_price = CachedPrice {
            item_name: "The Fall of the Axe".to_string(),
            category: "unique:flask".to_string(),
            exalted_value: 1356.0,
            divine_value: 4.3,
            chaos_value: None,
            source: "poe2scout (444 lots)".to_string(),
            updated_at: 0,
        };
        let v_chase = deterministic_fallback(&chase, Some(&chase_price), 2.0, "ru");
        assert_eq!(v_chase.score_grade.as_deref(), Some("S"));
        assert_eq!(v_chase.action_label.as_deref(), Some("ДЖЕКПОТ"));
        assert!(v_chase.summary.contains("4.30 див"));

        // 2. Cheap Unique Jewel -> Rank C (CHECK TRADE), NEVER Trash D
        let jewel_raw = "\
Item Class: Jewels
Rarity: Unique
Against the Darkness
Time-Lost Diamond
--------
Item Level: 80";
        let jewel = parse_item(jewel_raw).unwrap();
        let cheap_price = CachedPrice {
            item_name: "Against the Darkness".to_string(),
            category: "unique:jewel".to_string(),
            exalted_value: 1.0,
            divine_value: 0.003,
            chaos_value: None,
            source: "poe2scout (1200 lots)".to_string(),
            updated_at: 0,
        };
        let v_jewel = deterministic_fallback(&jewel, Some(&cheap_price), 2.0, "en");
        assert_eq!(v_jewel.score_grade.as_deref(), Some("C"));
        assert_eq!(v_jewel.action, VerdictAction::Keep);
        assert_eq!(v_jewel.action_label.as_deref(), Some("CHECK TRADE"));

        // 3. Corrupted cheap helmet with extra 2nd socket -> Rank C (CHECK TRADE), NEVER Trash D
        let helm_raw = "\
Item Class: Helmets
Rarity: Unique
Erian's Cobble
Guarded Helm
--------
Sockets: S S
--------
Item Level: 70
--------
Corrupted";
        let helm = parse_item(helm_raw).unwrap();
        let v_helm = deterministic_fallback(&helm, Some(&cheap_price), 2.0, "ru");
        assert_eq!(v_helm.score_grade.as_deref(), Some("C"));
        assert_eq!(v_helm.action, VerdictAction::Keep);

        // 4. RU Unique resolves via embedded ru_uniques.json
        let ru_ring_raw = "\
Класс предмета: Кольца
Редкость: Уникальный
Шёпот братства
Кольцо с сапфиром
--------
Уровень предмета: 69";
        let ru_ring = parse_item(ru_ring_raw).unwrap();
        assert_eq!(ru_ring.canonical_lookup_name, "Whisper of the Brotherhood");

        // 5. RU Normal Heavy Belt ("Тяжёлый ремень") & Utility Belt ("Практичный ремень") -> Chance Orb Base
        let ru_heavy_belt = parse_item("\
Класс предмета: Пояса
Редкость: Обычный
Тяжёлый ремень
--------
Уровень предмета: 78").unwrap();
        assert_eq!(ru_heavy_belt.canonical_lookup_name, "Heavy Belt");
        let v_hb = deterministic_fallback(&ru_heavy_belt, None, 2.0, "ru");
        assert_eq!(v_hb.action, VerdictAction::Sell);
        assert_eq!(v_hb.action_label.as_deref(), Some("БАЗА"));
        assert!(v_hb.summary.contains("Headhunter"));

        let ru_util_belt = parse_item("\
Класс предмета: Пояса
Редкость: Обычный
Практичный ремень
--------
Уровень предмета: 80").unwrap();
        assert_eq!(ru_util_belt.canonical_lookup_name, "Utility Belt");
        let v_ub = deterministic_fallback(&ru_util_belt, None, 2.0, "ru");
        assert_eq!(v_ub.action, VerdictAction::Sell);
        assert!(v_ub.summary.contains("Mageblood"));
    }
}
