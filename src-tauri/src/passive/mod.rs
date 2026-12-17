pub mod calc;
pub mod capture;
pub mod ocr;
pub mod tree;

use calc::{HybridStatEngine, NodeDeltaReport, StatEngine};
use ocr::{create_native_ocr, recognize_with_vision_llm};
use serde::{Deserialize, Serialize};
use tree::PassiveTreeIndex;

use crate::ai::AiClient;
use crate::build::BuildContext;
use crate::storage::AppSettings;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PassiveCheckResult {
    pub report: NodeDeltaReport,
    pub verdict_text: String,
    pub ocr_engine: String,
    pub from_ai: bool,
    pub latency_ms: u64,
}

/// Captures cursor area, runs native OCR (with optional Vision fallback), resolves node in tree.json,
/// calculates deterministic DPS/EHP deltas, and formats a crisp verdict.
pub async fn analyze_hovered_passive(
    cursor_x: i32,
    cursor_y: i32,
    settings: &AppSettings,
    api_key: Option<&str>,
    build: Option<&BuildContext>,
    ai: &AiClient,
    lang: &str,
) -> Result<PassiveCheckResult, String> {
    let started = std::time::Instant::now();

    let mut region = tokio::task::spawn_blocking(move || capture::capture_around_cursor(cursor_x, cursor_y))
        .await
        .map_err(|e| format!("Capture task error: {e}"))??;

    // Keep raw copy only if Vision-LLM fallback is enabled
    let raw_for_vision = if settings.ocr_vision_fallback {
        Some(region.clone())
    } else {
        None
    };

    region.enhance_for_fontin_ocr();

    let native_res = tokio::task::spawn_blocking(move || {
        let provider = create_native_ocr();
        provider.recognize(&region)
    })
    .await
    .map_err(|e| format!("OCR task error: {e}"))?;

    let mut ocr_out = match native_res {
        Ok(res) if !res.lines.is_empty() => res,
        err_or_empty => {
            if settings.ocr_vision_fallback && settings.ai_enabled {
                if let Some(ref raw_reg) = raw_for_vision {
                    recognize_with_vision_llm(
                        raw_reg,
                        &settings.ai_base_url,
                        &settings.fast_model,
                        api_key,
                    )
                    .await?
                } else {
                    return Err("OCR produced no text".to_string());
                }
            } else {
                match err_or_empty {
                    Err(e) => return Err(e),
                    Ok(_) => {
                        return Err(
                            "No passive node tooltip detected near cursor (hover a node in PoE 2 first)"
                                .to_string(),
                        )
                    }
                }
            }
        }
    };

    let tree = PassiveTreeIndex::load_or_default(&settings.tree_json_path);
    let mut resolved = tree.resolve_from_ocr_lines(&ocr_out.lines);

    // If native OCR failed to match any node/stats and Vision fallback is enabled, try Vision once
    if resolved.is_none() && settings.ocr_vision_fallback && settings.ai_enabled {
        if let Some(ref raw_reg) = raw_for_vision {
            if let Ok(vis) = recognize_with_vision_llm(
                raw_reg,
                &settings.ai_base_url,
                &settings.fast_model,
                api_key,
            )
            .await
            {
                ocr_out = vis;
                resolved = tree.resolve_from_ocr_lines(&ocr_out.lines);
            }
        }
    }

    let (node, matched) = resolved.ok_or_else(|| {
        format!(
            "Could not parse passive node from OCR ({}). Hover directly over a node tooltip.",
            ocr_out.lines.first().cloned().unwrap_or_default()
        )
    })?;

    analyze_passive_node(
        &node,
        matched,
        &tree,
        &ocr_out.engine,
        settings,
        api_key,
        build,
        ai,
        lang,
        started,
    )
    .await
}

/// Evaluates a passive node directly from manual text input (used in Settings -> Test without launching PoE 2).
pub async fn analyze_passive_from_text(
    input: &str,
    settings: &AppSettings,
    api_key: Option<&str>,
    build: Option<&BuildContext>,
    ai: &AiClient,
    lang: &str,
) -> Result<PassiveCheckResult, String> {
    let started = std::time::Instant::now();
    let lines: Vec<String> = input
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();
    if lines.is_empty() {
        return Err("Enter a passive node name or stat lines".to_string());
    }

    let tree = PassiveTreeIndex::load_or_default(&settings.tree_json_path);
    let (node, matched) = tree
        .resolve_from_ocr_lines(&lines)
        .ok_or_else(|| "Node not found in tree and no numeric stats detected".to_string())?;

    analyze_passive_node(
        &node,
        matched,
        &tree,
        "manual-input",
        settings,
        api_key,
        build,
        ai,
        lang,
        started,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn analyze_passive_node(
    node: &tree::PassiveNode,
    matched: bool,
    tree: &PassiveTreeIndex,
    ocr_engine: &str,
    settings: &AppSettings,
    api_key: Option<&str>,
    build: Option<&BuildContext>,
    ai: &AiClient,
    lang: &str,
    started: std::time::Instant,
) -> Result<PassiveCheckResult, String> {
    let engine = HybridStatEngine {
        pob2_install_path: settings.pob2_install_path.clone(),
    };
    let report = engine.evaluate_node(node, matched, build, tree);

    // Optionally generate an AI summary from the precomputed deltas.
    let (verdict_text, from_ai) = if settings.ai_enabled {
        match ai
            .explain_passive_report(settings, api_key, &report, build, lang)
            .await
        {
            Ok(txt) => (txt, true),
            Err(_) => (format_deterministic_verdict(&report, build, lang), false),
        }
    } else {
        (format_deterministic_verdict(&report, build, lang), false)
    };

    Ok(PassiveCheckResult {
        report,
        verdict_text,
        ocr_engine: ocr_engine.to_string(),
        from_ai,
        latency_ms: started.elapsed().as_millis() as u64,
    })
}

fn format_deterministic_verdict(
    r: &NodeDeltaReport,
    build: Option<&BuildContext>,
    lang: &str,
) -> String {
    let ru = lang == "ru";
    let mut parts: Vec<String> = Vec::new();

    if r.is_keystone {
        parts.push(if ru {
            "Ключевое умение (Keystone) — изменяет механику билда, оценивается по синергии.".to_string()
        } else {
            "Keystone node — build-defining mechanic, evaluate by synergy rather than raw DPS."
                .to_string()
        });
    } else if r.recommendation == "take" {
        parts.push(if ru {
            format!(
                "Сильная нода: {:+.1}% DPS ({:+.1}%/очко), {:+.1}% EHP — рекомендуется.",
                r.dps_delta_pct, r.dps_per_point, r.ehp_delta_pct
            )
        } else {
            format!(
                "Strong value: {:+.1}% DPS ({:+.1}%/pt), {:+.1}% EHP — recommended.",
                r.dps_delta_pct, r.dps_per_point, r.ehp_delta_pct
            )
        });
    } else if r.recommendation == "situational" {
        parts.push(if ru {
            format!(
                "Ситуативно: {:+.1}% DPS/очко, {:+.1}% EHP.",
                r.dps_per_point, r.ehp_delta_pct
            )
        } else {
            format!(
                "Situational: {:+.1}% DPS/pt, {:+.1}% EHP — worth taking if you need its utility.",
                r.dps_per_point, r.ehp_delta_pct
            )
        });
    } else {
        parts.push(if ru {
            format!(
                "Слабо: {:+.1}% DPS за очко ({:+.1}% EHP) — не рекомендуется.",
                r.dps_per_point, r.ehp_delta_pct
            )
        } else {
            format!(
                "Low efficiency: {:+.1}% DPS per point ({:+.1}% EHP) — skip.",
                r.dps_per_point, r.ehp_delta_pct
            )
        });
    }

    if !r.closes_res_gaps.is_empty() {
        parts.push(if ru {
            format!("Закрывает недокап: {}.", r.closes_res_gaps.join(", "))
        } else {
            format!("Fixes resist gaps: {}.", r.closes_res_gaps.join(", "))
        });
    } else if let Some(b) = build {
        if b.lightning_res > 0 && b.lightning_res < 75 {
            let gap = 75 - b.lightning_res;
            parts.push(if ru {
                format!("Недокап сопротивления молнии: -{gap}%.")
            } else {
                format!("Note: uncapped Lightning Res (-{gap}%).")
            });
        }
    }

    if let Some(best) = r.better_nearby.first() {
        parts.push(if ru {
            format!(
                "В {} шаг(ах) есть сильнее: {} ({:+.1}% DPS).",
                best.steps, best.name, best.dps_delta_pct
            )
        } else {
            format!(
                "Stronger node {} step(s) away: {} ({:+.1}% DPS).",
                best.steps, best.name, best.dps_delta_pct
            )
        });
    }

    parts.join(" ")
}
