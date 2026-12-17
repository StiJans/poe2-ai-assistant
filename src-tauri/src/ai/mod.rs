use crate::build::{BuildContext, BuildFitReport};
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
pub struct ItemVerdict {
    pub action: VerdictAction,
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

        // Use local evaluation when AI is off, key is missing, or price is already cached.
        if !settings.ai_enabled
            || (!is_local && key.is_none())
            || (settings.ai_skip_priced_items && market_price.is_some())
        {
            return Ok(deterministic_fallback(
                item,
                market_price,
                settings.min_value_exalted,
                response_lang,
            ));
        }

        // Precompute local highlights/score for rare gear to enrich the overlay card alongside AI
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
            "Respond strictly in concise Russian (poe2 gaming terminology allowed: экзы, дивайны, префикс, суффикс, крафт)."
        } else {
            "Respond strictly in concise English."
        };

        let system_prompt = format!(
            "You are a veteran Path of Exile 2 trade & crafting assistant inside a minimal in-game overlay.\n\
            STRICT RULES:\n\
            1. NEVER invent or hallucinate exact currency prices. Only cite exact market numbers if provided in `market_price`.\n\
            2. Respect the player's minimum sell threshold ({:.1} Exalted Orbs).\n\
            3. For Rare items without live market price, judge mod synergy, item level, weapon DPS/defences, open prefixes/suffixes (if known), and pick the 2-3 most valuable mods for trade lookup.\n\
            4. Keep `summary` under 180 characters and `craft_advice` under 130 characters.\n\
            5. {lang_instruction}\n\
            6. Output ONLY raw JSON matching this schema (no markdown fences):\n\
            {{\"action\":\"trash\"|\"sell\"|\"craft\"|\"keep\",\"summary\":\"...\",\"craft_advice\":null|\"...\",\"key_mods\":[\"...\"],\"estimated_tier\":\"vendor\"|\"low\"|\"mid\"|\"high\"|\"chase\"}}",
            settings.min_value_exalted
        );

        let user_payload = build_item_prompt_context(
            item,
            market_price,
            divine_to_exalted,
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
            temperature: 0.15,
            max_tokens: 280,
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
                .header("HTTP-Referer", "https://github.com/poe2-ai-assistant")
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

        let cleaned = extract_json_object(&content);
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
            summary: parsed.summary.trim().to_string(),
            craft_advice: parsed
                .craft_advice
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            key_mods: parsed.key_mods.into_iter().take(3).collect(),
            highlights: pre_score.as_ref().map(|s| s.highlights.clone()).unwrap_or_default(),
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

fn build_item_prompt_context(
    item: &ParsedItem,
    market_price: Option<&CachedPrice>,
    divine_to_exalted: Option<f64>,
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
        lines.push(format!(
            "Open Affixes: {:?} prefix(es), {:?} suffix(es)",
            item.open_prefixes, item.open_suffixes
        ));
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

fn evaluate_normal_base(item: &ParsedItem, ru: bool) -> Option<ItemVerdict> {
    let base_low = item.canonical_lookup_name.to_lowercase();
    let raw_base_low = item.base_type.to_lowercase();

    let chance_target: Option<(&str, &str)> = if base_low.contains("stellar amulet")
        || raw_base_low.contains("звёздный амулет")
        || raw_base_low.contains("звездный амулет")
    {
        Some(("Astramentis", "Астраментис (Astramentis)"))
    } else if base_low.contains("heavy belt")
        || raw_base_low.contains("тяжёлый пояс")
        || raw_base_low.contains("тяжелый пояс")
    {
        Some(("Headhunter", "Охотник за головами (Headhunter)"))
    } else if base_low.contains("sapphire ring") || raw_base_low.contains("кольцо с сапфиром") {
        Some(("Dream Fragments", "Фрагменты сновидений (Dream Fragments)"))
    } else {
        None
    };

    if let Some((target_en, target_ru)) = chance_target {
        return Some(ItemVerdict {
            action: VerdictAction::Sell,
            summary: if ru {
                format!(
                    "Ценная база под Сферу удачи ({target_ru}) — имеет спрос на рынке."
                )
            } else {
                format!(
                    "Valuable white Chance Orb base ({target_en}) — do NOT vendor! Sell in bulk or Chance Orb."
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

    if item.item_level.unwrap_or(0) >= 82 {
        let ilvl = item.item_level.unwrap_or(82);
        return Some(ItemVerdict {
            action: VerdictAction::Craft,
            summary: if ru {
                format!(
                    "Высокоуровневая база (ilvl {ilvl}) — доступен пул модификаторов 1-го тира."
                )
            } else {
                format!(
                    "High-ilvl white crafting base (ilvl {ilvl}) — unlocks T1 mod pool for Transmute/Aug or Essence craft."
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
            "Квестовый предмет ({}) — не подлежит торговле.",
            item.name
        )
    } else {
        format!(
            "Quest item ({}) — untradeable. Use or turn it in for character progression.",
            item.name
        )
    };

    ItemVerdict {
        action: VerdictAction::Keep,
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
                "Неопознанный уникальный предмет{ilvl_note} — требуется опознание для оценки цены."
            )
        } else {
            format!(
                "Unidentified Unique{ilvl_note} — identify it first (Scroll of Wisdom / Hooded One) to reveal its name and price."
            )
        }
    } else if ru {
        format!(
            "Неопознанный предмет{ilvl_note} — требуется опознание для оценки модификаторов."
        )
    } else {
        format!(
            "Unidentified item{ilvl_note} — identify it first to evaluate its mods and Score."
        )
    };

    ItemVerdict {
        action: VerdictAction::Keep,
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

fn deterministic_fallback(
    item: &ParsedItem,
    market_price: Option<&CachedPrice>,
    min_exalted: f64,
    lang: &str,
) -> ItemVerdict {
    let ru = lang == "ru";

    if let Some(price) = market_price {
        let valuable = price.exalted_value >= min_exalted;
        let has_premium_roll = item.rarity == ItemRarity::Unique
            && (item.has_overroll || item.avg_roll_pct.unwrap_or(0) >= 85);
        let action = if valuable {
            VerdictAction::Sell
        } else if has_premium_roll {
            VerdictAction::Keep
        } else {
            VerdictAction::Trash
        };
        let tier = if price.divine_value >= 5.0 {
            "chase"
        } else if price.divine_value >= 1.0 {
            "high"
        } else if valuable || has_premium_roll {
            "mid"
        } else {
            "low"
        };
        let roll_note = item.avg_roll_pct.map(|pct| {
            if ru {
                if pct >= 85 {
                    format!(" Высокий ролл ({pct}%) — стоимость может быть выше минимальной.")
                } else if pct <= 30 {
                    format!(" Низкий ролл ({pct}%).")
                } else {
                    format!(" Средний ролл ({pct}%).")
                }
            } else if pct >= 85 {
                format!(" High roll ({pct}%) — may sell above median.")
            } else if pct <= 30 {
                format!(" Low roll ({pct}%).")
            } else {
                format!(" Mid roll ({pct}%).")
            }
        }).unwrap_or_default();

        let overroll_note = if item.has_overroll {
            if ru {
                " Превышение верхнего предела (осквернение) — возможна наценка."
            } else {
                " Vaal overroll above max range — may sell above normal price."
            }
        } else {
            ""
        };

        let summary = if ru {
            if valuable {
                format!(
                    "Рынок ~{:.1} экз ({:.2} див) — выше порога {:.0} экз, стоит продавать.{roll_note}{overroll_note}",
                    price.exalted_value, price.divine_value, min_exalted
                )
            } else if has_premium_roll {
                let reason = if item.has_overroll {
                    "есть Ваал-превышение предела"
                } else {
                    "высокий ролл"
                };
                format!(
                    "Базовый минимум ~{:.1} экз, но {reason} — проверьте реальную цену через Trade по роллам.{roll_note}",
                    price.exalted_value
                )
            } else {
                format!(
                    "Рынок ~{:.1} экз — ниже порога ({:.0} экз), продавать невыгодно.{roll_note}{overroll_note}",
                    price.exalted_value, min_exalted
                )
            }
        } else if valuable {
            format!(
                "Market ~{:.1} ex ({:.2} div) — above your {:.0} ex threshold, worth selling.{roll_note}{overroll_note}",
                price.exalted_value, price.divine_value, min_exalted
            )
        } else if has_premium_roll {
            let reason = if item.has_overroll {
                "Vaal overroll detected"
            } else {
                "high roll detected"
            };
            format!(
                "Base floor ~{:.1} ex, but {reason} — check Trade with roll filters before vendoring.{roll_note}",
                price.exalted_value
            )
        } else {
            format!(
                "Market ~{:.1} ex — below your {:.0} ex threshold, safe to vendor/disenchant.{roll_note}{overroll_note}",
                price.exalted_value, min_exalted
            )
        };

        let overrolled_mods: Vec<String> = if item.rarity == ItemRarity::Unique && item.has_overroll
        {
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
            summary,
            craft_advice: None,
            key_mods: overrolled_mods,
            highlights: vec![],
            local_score: None,
            score_grade: None,
            score_breakdown: vec![],
            estimated_tier: tier.to_string(),
            model_used: "instant-market".to_string(),
            from_ai: false,
        };
    }

    // Valuable Normal (white) crafting & Orb of Chance bases (Stellar Amulet, Heavy Belt, Sapphire Ring, ilvl 82+)
    if item.rarity == ItemRarity::Normal && !item.corrupted {
        if let Some(verdict) = evaluate_normal_base(item, ru) {
            return verdict;
        }
    }

    // Non-gear items (Currency, Trial Keys, Uniques, Gems) without a cached static price
    // should NOT be scored by the rare-gear roll scorer (which would unfairly rate them 0/100 TRASH).
    if !matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic) {
        let ilvl_str = item
            .item_level
            .map(|lv| format!(" (ilvl {lv})"))
            .unwrap_or_default();
        let summary = if ru {
            format!(
                "Нет фиксированной цены в кэше{ilvl_str} — используйте кнопку Trade для проверки лотов."
            )
        } else {
            format!(
                "No fixed price in local cache{ilvl_str} — click Trade below to check live listings."
            )
        };
        return ItemVerdict {
            action: VerdictAction::Keep,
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

    ItemVerdict {
        action,
        summary: if ru { report.summary_ru } else { report.summary_en },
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
}
