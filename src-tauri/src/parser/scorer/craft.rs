use super::{RollQuality, ScoreFactor, SlotContext};
use crate::parser::{ItemRarity, ModKind, ParsedItem};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CraftStep {
    pub currency_id: String,
    pub currency_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_ex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hit_approx: bool,
    pub tag: String,
    pub text: String,
    pub tooltip: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CraftPlan {
    pub primary: Vec<CraftStep>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub advanced: Vec<CraftStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CraftValueDelta {
    pub mod_text: String,
    pub prev_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CraftDiff {
    pub prev_score: u8,
    pub cur_score: u8,
    pub score_delta: i16,
    pub prev_grade: String,
    pub cur_grade: String,
    pub added_mods: Vec<String>,
    pub removed_mods: Vec<String>,
    pub changed_mods: Vec<CraftValueDelta>,
    pub became_corrupted: bool,
    pub sockets_delta: i32,
    #[serde(default)]
    pub orb_id: String,
    #[serde(default)]
    pub orb_name_en: String,
    #[serde(default)]
    pub orb_name_ru: String,
    /// "win" | "neutral" | "miss"
    pub outcome: String,
    pub summary_en: String,
    pub summary_ru: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CraftLogStep {
    pub step_num: usize,
    pub prev_score: u8,
    pub cur_score: u8,
    pub score_delta: i16,
    pub grade: String,
    pub open_prefixes: Option<u8>,
    pub open_suffixes: Option<u8>,
    #[serde(default)]
    pub orb_id: String,
    #[serde(default)]
    pub orb_name_en: String,
    #[serde(default)]
    pub orb_name_ru: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orb_icon_url: Option<String>,
    pub outcome: String,
    pub summary_en: String,
    pub summary_ru: String,
    pub added_mods: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub added_factors: Vec<ScoreFactor>,
    pub removed_mods: Vec<String>,
    pub ts: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CraftSessionLog {
    pub id: String,
    pub item_name: String,
    pub base_type: String,
    pub item_class: String,
    pub item_level: Option<u32>,
    pub current_score: u8,
    pub current_grade: String,
    pub started_at: i64,
    pub updated_at: i64,
    pub steps: Vec<CraftLogStep>,
}

const CRAFT_LOG_TTL_SECS: i64 = 3600; // 60 minutes in-memory TTL
const CRAFT_LOG_MAX_SESSIONS: usize = 20;
const CRAFT_LOG_MAX_STEPS: usize = 12;

/// Appends a craft diff step to the short-lived in-memory Craft Log (60-min TTL)
/// and returns all recorded steps for this item's current craft session.
pub fn record_craft_session_step(
    sessions: &mut VecDeque<CraftSessionLog>,
    item: &ParsedItem,
    diff: &CraftDiff,
    breakdown: &[ScoreFactor],
    icons: &HashMap<String, String>,
    now_ts: i64,
) -> Vec<CraftLogStep> {
    sessions.retain(|s| now_ts.saturating_sub(s.updated_at) < CRAFT_LOG_TTL_SECS);

    let is_rarity_upgrade = matches!(diff.orb_id.as_str(), "transmute" | "alchemy" | "regal");
    let matched_idx = sessions.iter().position(|s| {
        if s.item_name == item.name
            && s.base_type == item.base_type
            && s.item_level == item.item_level
        {
            return true;
        }
        // Only merge by base_type substring on genuine Normal/Magic -> Rare rarity transitions
        // so batch-crafting two different Rare items with the same base/ilvl never collides.
        if !is_rarity_upgrade {
            return false;
        }
        let sb = s.base_type.to_lowercase();
        let ib = item.base_type.to_lowercase();
        !sb.is_empty()
            && !ib.is_empty()
            && s.item_class == item.item_class
            && s.item_level == item.item_level
            && now_ts.saturating_sub(s.updated_at) <= 1800
            && (sb.contains(&ib) || ib.contains(&sb))
    });

    let mut session = if let Some(idx) = matched_idx {
        sessions.remove(idx).unwrap()
    } else {
        CraftSessionLog {
            id: format!("{}:{}:{}", item.name, item.item_level.unwrap_or(0), now_ts),
            item_name: item.name.clone(),
            base_type: item.base_type.clone(),
            item_class: item.item_class.clone(),
            item_level: item.item_level,
            current_score: diff.cur_score,
            current_grade: diff.cur_grade.clone(),
            started_at: now_ts,
            updated_at: now_ts,
            steps: Vec::new(),
        }
    };

    session.item_name = item.name.clone();
    session.base_type = item.base_type.clone();
    session.current_score = diff.cur_score;
    session.current_grade = diff.cur_grade.clone();
    session.updated_at = now_ts;

    let icon_lookup_key = match diff.orb_id.as_str() {
        "regal" => "regal orb".to_string(),
        _ => diff.orb_name_en.to_lowercase(),
    };
    let orb_icon_url = icons.get(&icon_lookup_key).cloned();
    let mut added_factors: Vec<ScoreFactor> = diff
        .added_mods
        .iter()
        .filter_map(|m| breakdown.iter().find(|f| f.label == *m).cloned())
        .collect();
    for ch in &diff.changed_mods {
        if !added_factors.iter().any(|f| f.label == ch.mod_text) {
            if let Some(f) = breakdown.iter().find(|f| f.label == ch.mod_text) {
                added_factors.push(f.clone());
            }
        }
    }

    let step_num = session
        .steps
        .last()
        .map_or(1, |s| s.step_num.saturating_add(1));
    session.steps.push(CraftLogStep {
        step_num,
        prev_score: diff.prev_score,
        cur_score: diff.cur_score,
        score_delta: diff.score_delta,
        grade: diff.cur_grade.clone(),
        open_prefixes: item.open_prefixes,
        open_suffixes: item.open_suffixes,
        orb_id: diff.orb_id.clone(),
        orb_name_en: diff.orb_name_en.clone(),
        orb_name_ru: diff.orb_name_ru.clone(),
        orb_icon_url,
        outcome: diff.outcome.clone(),
        summary_en: diff.summary_en.clone(),
        summary_ru: diff.summary_ru.clone(),
        added_mods: diff.added_mods.clone(),
        added_factors,
        removed_mods: diff.removed_mods.clone(),
        ts: now_ts,
    });
    if session.steps.len() > CRAFT_LOG_MAX_STEPS {
        let excess = session.steps.len() - CRAFT_LOG_MAX_STEPS;
        session.steps.drain(0..excess);
    }

    let steps_out = session.steps.clone();
    sessions.push_front(session);
    while sessions.len() > CRAFT_LOG_MAX_SESSIONS {
        sessions.pop_back();
    }
    steps_out
}

/// Returns previously recorded craft steps for this item within the 60-min TTL,
/// even when re-checking the item without applying a new orb.
pub fn lookup_craft_session_steps(
    sessions: &mut VecDeque<CraftSessionLog>,
    item: &ParsedItem,
    now_ts: i64,
) -> Vec<CraftLogStep> {
    sessions.retain(|s| now_ts.saturating_sub(s.updated_at) < CRAFT_LOG_TTL_SECS);
    sessions
        .iter()
        .find(|s| {
            s.item_name == item.name
                && s.base_type == item.base_type
                && s.item_level == item.item_level
        })
        .map(|s| s.steps.clone())
        .unwrap_or_default()
}

#[derive(Debug, Clone)]
pub struct CraftSnapshot {
    pub name: String,
    pub base_type: String,
    pub item_level: Option<u32>,
    pub rarity: ItemRarity,
    pub score: u8,
    pub grade: String,
    pub mods: Vec<String>,
    pub corrupted: bool,
    pub sockets: u32,
    pub quality: u32,
    pub weapon_dps: f64,
    pub ts: i64,
}

fn mod_value_template(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_num = false;
    for ch in s.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            if !in_num {
                out.push('#');
                in_num = true;
            }
        } else {
            in_num = false;
            out.push(ch.to_ascii_lowercase());
        }
    }
    out
}

/// Compares the newly evaluated item against the recent in-memory craft history (`VecDeque`)
/// and updates the history. Tracks Exalt / Chaos / Regal / Essence / Annul / Divine / Vaal steps.
pub fn compute_craft_diff(
    history: &mut VecDeque<CraftSnapshot>,
    item: &ParsedItem,
    cur_score: Option<u8>,
    cur_grade: Option<&str>,
    breakdown: &[ScoreFactor],
    now_ts: i64,
) -> Option<CraftDiff> {
    if !matches!(
        item.rarity,
        ItemRarity::Rare | ItemRarity::Magic | ItemRarity::Normal
    ) || item.unidentified
    {
        return None;
    }

    // Expire snapshots older than 30 minutes
    history.retain(|s| now_ts.saturating_sub(s.ts) < 1800);

    let cur_mods: Vec<String> = item
        .mods
        .iter()
        .filter(|m| !matches!(m.kind, ModKind::Implicit | ModKind::Rune))
        .map(|m| m.text.clone())
        .collect();
    let score_val = cur_score.unwrap_or(0);
    let grade_val = cur_grade.unwrap_or("C").to_string();

    // 1. Exact match by (name, base_type, ilvl)
    let mut matched_idx = history.iter().rposition(|s| {
        s.name == item.name && s.base_type == item.base_type && s.item_level == item.item_level
    });

    // 2. Fallback for Magic -> Rare (Regal / Essence), Magic -> Magic (Augment/Annul), or Normal -> Magic/Rare.
    // Magic items keep prefix/suffix words inside `base_type` (e.g. "Выносливая Шляпа флибустьера вихря"),
    // so check case-insensitive substring containment against the Rare/Normal base ("Шляпа флибустьера").
    // Crucially: Regal / Greater Essence / Exalt NEVER removes a Magic mod, so require ALL previous Magic
    // mods to remain present (`s.mods.iter().all(...)`) to prevent unrelated dropped Rares from linking to old blues.
    if matched_idx.is_none() && matches!(item.rarity, ItemRarity::Rare | ItemRarity::Magic) {
        let cur_base_low = item.base_type.to_lowercase();
        matched_idx = history.iter().rposition(|s| {
            let prev_base_low = s.base_type.to_lowercase();
            let base_matches = !prev_base_low.is_empty()
                && !cur_base_low.is_empty()
                && (prev_base_low == cur_base_low
                    || prev_base_low.contains(&cur_base_low)
                    || cur_base_low.contains(&prev_base_low));
            if !base_matches || s.item_level != item.item_level {
                return false;
            }
            let age = now_ts.saturating_sub(s.ts);
            match (s.rarity, item.rarity) {
                (ItemRarity::Normal, _) => age <= 300 && s.mods.is_empty(),
                (ItemRarity::Magic, ItemRarity::Rare) => {
                    age <= 1800
                        && !s.mods.is_empty()
                        && s.mods.iter().all(|pm| cur_mods.contains(pm))
                }
                (ItemRarity::Magic, ItemRarity::Magic) => {
                    age <= 1800
                        && !s.mods.is_empty()
                        && ((cur_mods.len() > s.mods.len()
                            && s.mods.iter().all(|pm| cur_mods.contains(pm)))
                            || (cur_mods.len() < s.mods.len()
                                && cur_mods.iter().all(|cm| s.mods.contains(cm))))
                }
                _ => false,
            }
        });
    }

    let cur_dps = item.weapon_stats.as_ref().map(|w| w.total_dps).unwrap_or(0.0);
    let new_snap = CraftSnapshot {
        name: item.name.clone(),
        base_type: item.base_type.clone(),
        item_level: item.item_level,
        rarity: item.rarity,
        score: score_val,
        grade: grade_val.clone(),
        mods: cur_mods.clone(),
        corrupted: item.corrupted,
        sockets: item.sockets,
        quality: item.quality.unwrap_or(0),
        weapon_dps: cur_dps,
        ts: now_ts,
    };

    let Some(idx) = matched_idx else {
        history.push_back(new_snap);
        while history.len() > 24 {
            history.pop_front();
        }
        return None;
    };

    let prev = history[idx].clone();
    // Compute multiset diff of mods
    let mut prev_unmatched: Vec<String> = Vec::new();
    let mut cur_used = vec![false; cur_mods.len()];
    for pm in &prev.mods {
        if let Some(pos) = cur_mods
            .iter()
            .enumerate()
            .position(|(i, cm)| !cur_used[i] && cm == pm)
        {
            cur_used[pos] = true;
        } else {
            prev_unmatched.push(pm.clone());
        }
    }
    let mut cur_unmatched: Vec<String> = cur_mods
        .iter()
        .enumerate()
        .filter(|(i, _)| !cur_used[*i])
        .map(|(_, cm)| cm.clone())
        .collect();

    // Pair same-template changed rolls (e.g. Divine Orb / Vaal overroll)
    let mut changed_mods: Vec<CraftValueDelta> = Vec::new();
    let mut removed_mods: Vec<String> = Vec::new();
    for pm in prev_unmatched {
        let ptpl = mod_value_template(&pm);
        if let Some(pos) = cur_unmatched
            .iter()
            .position(|cm| mod_value_template(cm) == ptpl)
        {
            let cm = cur_unmatched.remove(pos);
            changed_mods.push(CraftValueDelta {
                mod_text: cm,
                prev_text: pm,
            });
        } else {
            removed_mods.push(pm);
        }
    }
    let added_mods = cur_unmatched;
    let became_corrupted = !prev.corrupted && item.corrupted;
    let sockets_delta = (i64::from(item.sockets) - i64::from(prev.sockets))
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let quality_delta = (i64::from(item.quality.unwrap_or(0)) - i64::from(prev.quality))
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;

    // No meaningful change (user just re-hovered the unchanged item) -> update ts and return None
    if added_mods.is_empty()
        && removed_mods.is_empty()
        && changed_mods.is_empty()
        && !became_corrupted
        && sockets_delta <= 0
        && quality_delta <= 0
    {
        history[idx].ts = now_ts;
        return None;
    }

    let slot_ctx = SlotContext::from_item(item);
    let (orb_id, orb_name_en, orb_name_ru) = if became_corrupted {
        ("vaal", "Vaal Orb", "Сфера Ваал")
    } else if sockets_delta > 0 && added_mods.is_empty() && removed_mods.is_empty() {
        ("artificer", "Artificer's Orb", "Сфера ремесленника")
    } else if quality_delta > 0 && added_mods.is_empty() && removed_mods.is_empty() {
        if item.weapon_stats.is_some() {
            ("whetstone", "Blacksmith's Whetstone", "Точильный камень")
        } else if slot_ctx.is_caster && slot_ctx.poe2db_slot != Some("focus") {
            ("etcher", "Arcanist's Etcher", "Резец чародея")
        } else {
            ("scrap", "Armourer's Scrap", "Деталь доспеха")
        }
    } else if prev.rarity == ItemRarity::Normal && item.rarity == ItemRarity::Magic {
        ("transmute", "Orb of Transmutation", "Сфера превращения")
    } else if prev.rarity == ItemRarity::Normal && item.rarity == ItemRarity::Rare {
        ("alchemy", "Orb of Alchemy", "Сфера алхимии")
    } else if prev.rarity == ItemRarity::Magic && item.rarity == ItemRarity::Rare {
        ("regal", "Regal / Essence", "Сфера царей / Сущность")
    } else if prev.rarity == ItemRarity::Magic
        && item.rarity == ItemRarity::Magic
        && !added_mods.is_empty()
        && removed_mods.is_empty()
    {
        ("augment", "Orb of Augmentation", "Сфера усиления")
    } else if !added_mods.is_empty() && removed_mods.is_empty() {
        ("exalt", "Exalted Orb", "Сфера возвышения")
    } else if added_mods.is_empty() && !removed_mods.is_empty() {
        ("annul", "Orb of Annulment", "Сфера отмены")
    } else if !added_mods.is_empty() && !removed_mods.is_empty() {
        ("chaos", "Chaos Orb", "Сфера хаоса")
    } else if !changed_mods.is_empty() {
        ("divine", "Divine Orb", "Божественная сфера")
    } else {
        ("exalt", "Exalted Orb", "Крафт")
    };

    // Replace stored snapshot with the updated state
    history.remove(idx);
    history.push_back(new_snap);

    let score_delta = (score_val as i16) - (prev.score as i16);
    let added_factors: Vec<&ScoreFactor> = added_mods
        .iter()
        .filter_map(|m| breakdown.iter().find(|f| f.label == *m))
        .collect();
    let added_good_count = added_factors
        .iter()
        .filter(|f| f.points >= 10 || matches!(f.quality, RollQuality::Top | RollQuality::Good))
        .count();
    let is_useful_stat_family = |label: &str| -> bool {
        let low = label.to_lowercase();
        if low.contains("thorns") || low.contains("шипами") {
            return false;
        }
        [
            "maximum life",
            "максимуму здоровья",
            "maximum mana",
            "максимуму маны",
            "resistance",
            "сопротивлению",
            "movement speed",
            "скорости передвижения",
            "attack speed",
            "скорости атаки",
            "cast speed",
            "скорости сотворения",
            "evasion",
            "уклонения",
            "armour",
            "брони",
            "броне",
            "energy shield",
            "энергетического щита",
            "to spirit",
            "к духу",
            "critical",
            "критическ",
            "spell damage",
            "урона от чар",
            "physical damage",
            "физического урона",
            "damage to attacks",
            "урона к атакам",
            "damage with bow",
            "урона умениями лука",
            "level of all",
            "уровню всех",
            "rarity of items",
            "редкости найденных",
            "leech",
            "похищается",
        ]
        .iter()
        .any(|kw| low.contains(kw))
    };
    let added_useful_low_roll = added_factors.iter().find(|f| {
        !matches!(f.quality, RollQuality::Top | RollQuality::Good)
            && f.tier.is_none_or(|t| t >= 3)
            && ((f.points >= 4
                && f.quality == RollQuality::Mid
                && (f.roll_pct.is_some_and(|p| p <= 25) || f.tier.is_some_and(|t| t >= 4)))
                || (is_useful_stat_family(&f.label)
                    && (f.tier.is_some_and(|t| t >= 4) || f.roll_pct.is_some_and(|p| p <= 35))))
    });
    let added_dead_count = added_factors
        .iter()
        .filter(|f| {
            f.points <= 2
                && f.quality == RollQuality::Weak
                && !(f.is_hybrid && f.tier.is_some_and(|t| t <= 3))
        })
        .count();
    let added_useful_high_tier = added_factors
        .iter()
        .any(|f| is_useful_stat_family(&f.label) && f.tier.is_some_and(|t| t <= 3));

    let dps_delta = if prev.weapon_dps > 0.0 && cur_dps > 0.0 {
        (cur_dps - prev.weapon_dps).round() as i32
    } else {
        0
    };
    let (outcome, summary_en, summary_ru) = if score_delta >= 8
        || (added_good_count > 0 && score_delta >= 0)
        || (dps_delta >= 35 && removed_mods.is_empty())
        || sockets_delta > 0
        || (quality_delta > 0 && added_mods.is_empty() && removed_mods.is_empty())
    {
        let en = if sockets_delta > 0 && added_mods.is_empty() {
            format!("+{sockets_delta} socket hit! Score {} -> {}", prev.score, score_val)
        } else if quality_delta > 0 && added_mods.is_empty() {
            format!("+{quality_delta}% Quality · Score {} -> {}", prev.score, score_val)
        } else if dps_delta >= 35 && score_delta <= 0 {
            format!(
                "+{dps_delta} DPS ({:.0} -> {:.0}) · Score {} -> {}",
                prev.weapon_dps, cur_dps, prev.score, score_val
            )
        } else if dps_delta >= 35 {
            format!(
                "Score {} -> {} ({:+}, +{dps_delta} DPS) · Nice roll!",
                prev.score, score_val, score_delta
            )
        } else {
            format!(
                "Score {} -> {} ({:+}) · Nice roll!",
                prev.score, score_val, score_delta
            )
        };
        let ru = if sockets_delta > 0 && added_mods.is_empty() {
            format!("Прокнуло +{sockets_delta} гнездо! Оценка {} -> {}", prev.score, score_val)
        } else if quality_delta > 0 && added_mods.is_empty() {
            format!("+{quality_delta}% качества · Оценка {} -> {}", prev.score, score_val)
        } else if dps_delta >= 35 && score_delta <= 0 {
            format!(
                "+{dps_delta} DPS ({:.0} -> {:.0}) · Оценка {} -> {}",
                prev.weapon_dps, cur_dps, prev.score, score_val
            )
        } else if dps_delta >= 35 {
            format!(
                "Оценка {} -> {} ({:+}, +{dps_delta} DPS) · Удачный прок!",
                prev.score, score_val, score_delta
            )
        } else {
            format!(
                "Оценка {} -> {} ({:+}) · Удачный прок!",
                prev.score, score_val, score_delta
            )
        };
        ("win".to_string(), en, ru)
    } else if let Some(low_f) = added_useful_low_roll {
        let is_bottom_zero_roll =
            low_f.points == 0 && low_f.roll_pct.is_some_and(|p| p <= 15) && score_delta <= -4;
        if is_bottom_zero_roll {
            (
                "miss".to_string(),
                format!(
                    "Score {} -> {} ({:+}) · Miss: minimal roll",
                    prev.score, score_val, score_delta
                ),
                format!(
                    "Оценка {} -> {} ({:+}) · Мимо: минимальный ролл",
                    prev.score, score_val, score_delta
                ),
            )
        } else {
            let tier_tag = low_f
                .tier
                .filter(|&t| t >= 4)
                .map(|t| format!(" (T{t})"))
                .unwrap_or_default();
            let out_kind = if score_delta < 0 { "miss" } else { "neutral" };
            (
                out_kind.to_string(),
                format!(
                    "Score {} -> {} ({:+}) · Useful stat, but low roll{tier_tag}",
                    prev.score, score_val, score_delta
                ),
                format!(
                    "Оценка {} -> {} ({:+}) · Нужный стат, но слабый ролл{tier_tag}",
                    prev.score, score_val, score_delta
                ),
            )
        }
    } else if score_delta <= -4 && added_dead_count == 0 && added_useful_high_tier {
        let (en_msg, ru_msg) = if score_val >= 68 {
            (
                format!(
                    "Score {} -> {} ({:+}) · Final slot filled, solid base",
                    prev.score, score_val, score_delta
                ),
                format!(
                    "Оценка {} -> {} ({:+}) · Последний слот закрыт, база усилена",
                    prev.score, score_val, score_delta
                ),
            )
        } else {
            (
                format!(
                    "Score {} -> {} ({:+}) · Slot filled, overall base stays weak",
                    prev.score, score_val, score_delta
                ),
                format!(
                    "Оценка {} -> {} ({:+}) · Слот закрыт, но база осталась слабой",
                    prev.score, score_val, score_delta
                ),
            )
        };
        ("neutral".to_string(), en_msg, ru_msg)
    } else if score_delta <= -4 || (added_dead_count > 0 && added_good_count == 0 && score_delta <= 0) {
        let delta_str = if score_delta == 0 {
            "0".to_string()
        } else {
            format!("{:+}", score_delta)
        };
        let en = format!(
            "Score {} -> {} ({delta_str}) · Missed: dead/weak mod",
            prev.score, score_val
        );
        let ru = format!(
            "Оценка {} -> {} ({delta_str}) · Мимо: слабый/мёртвый мод",
            prev.score, score_val
        );
        ("miss".to_string(), en, ru)
    } else {
        (
            "neutral".to_string(),
            format!("Score {} -> {} ({:+}) · Modest roll", prev.score, score_val, score_delta),
            format!("Оценка {} -> {} ({:+}) · Скромный прок", prev.score, score_val, score_delta),
        )
    };

    Some(CraftDiff {
        prev_score: prev.score,
        cur_score: score_val,
        score_delta,
        prev_grade: prev.grade,
        cur_grade: grade_val,
        added_mods,
        removed_mods,
        changed_mods,
        became_corrupted,
        sockets_delta,
        orb_id: orb_id.to_string(),
        orb_name_en: orb_name_en.to_string(),
        orb_name_ru: orb_name_ru.to_string(),
        outcome,
        summary_en,
        summary_ru,
    })
}

/// Builds a deterministic, ROI-aware CraftPlan with currency IDs, icons, and live prices.
/// Never hallucinates open Prefix/Suffix slots or suggests expensive Omens on weak bases.
#[allow(clippy::too_many_arguments)]
pub fn build_craft_plan(
    item: &ParsedItem,
    local_score: Option<u8>,
    breakdown: &[ScoreFactor],
    price_lookup: &dyn Fn(&str) -> Option<f64>,
    icons: &HashMap<String, String>,
    lang: &str,
) -> Option<CraftPlan> {
    if item.corrupted || item.unidentified || matches!(item.rarity, ItemRarity::Unique | ItemRarity::Currency | ItemRarity::Gem | ItemRarity::Quest) {
        return None;
    }

    let ru = lang == "ru";
    let score = local_score.unwrap_or(0);
    let ilvl = item.item_level.unwrap_or(75);
    let cls_low = item.item_class.to_lowercase();
    let base_low = item.base_type.to_lowercase();
    let is_tablet = cls_low.contains("tablet") || cls_low.contains("скрижал") || cls_low.contains("плитк");
    let is_waystone = cls_low.contains("waystone") || cls_low.contains("путев") || base_low.contains("waystone") || base_low.contains("путев");

    let mk_step = |currency_id: &str,
                   ninja_name: &str,
                   label_en: &str,
                   label_ru: &str,
                   tag: &str,
                   text_en: String,
                   text_ru: String,
                   tip_en: &str,
                   tip_ru: &str|
     -> CraftStep {
        let icon_url = icons.get(&ninja_name.to_lowercase()).cloned();
        let price_ex = price_lookup(ninja_name);
        CraftStep {
            currency_id: currency_id.to_string(),
            currency_name: if ru { label_ru } else { label_en }.to_string(),
            icon_url,
            price_ex,
            hit_pct: None,
            hit_approx: false,
            tag: tag.to_string(),
            text: if ru { text_ru } else { text_en },
            tooltip: if ru { tip_ru } else { tip_en }.to_string(),
        }
    };

    let mut primary: Vec<CraftStep> = Vec::new();
    let mut advanced: Vec<CraftStep> = Vec::new();

    // 1. Normal/Magic Tablets & Waystones
    if is_waystone {
        if item.rarity == ItemRarity::Normal {
            primary.push(mk_step(
                "alchemy",
                "Orb of Alchemy",
                "Alchemy",
                "Алхимия",
                "A",
                "Upgrade to Rare for loot & Waystone sustain".to_string(),
                "Сделать редким для бонуса к луту и выпадению камней".to_string(),
                "Upgrades a Normal Waystone directly to Rare (4 mods).",
                "Превращает белый путевой камень сразу в редкий (4 мода).",
            ));
            return Some(CraftPlan { primary, advanced });
        }
        return None;
    }

    if is_tablet {
        if item.rarity == ItemRarity::Normal {
            primary.push(mk_step(
                "transmute",
                "Orb of Transmutation",
                "Transmute + Augment",
                "Превращение + Усиление",
                "A",
                "Roll Quant / Rarity / Rare Monsters before running".to_string(),
                "Добавить моды (Редкость / Количество / Редкие монстры)".to_string(),
                "Turns a Normal Tablet Magic and adds a 2nd mod cheaply.",
                "Делает белую табличку синей и дёшево добавляет 2-й мод.",
            ));
            advanced.push(mk_step(
                "alchemy",
                "Orb of Alchemy",
                "Alchemy",
                "Алхимия",
                "A",
                "Upgrade directly to 4-mod Rare Tablet".to_string(),
                "Сразу сделать редкую табличку на 4 мода".to_string(),
                "Upgrades a Normal Tablet straight to Rare with 4 mods.",
                "Сразу улучшает белую табличку до редкой с 4 модами.",
            ));
            return Some(CraftPlan { primary, advanced });
        }
        if item.rarity == ItemRarity::Magic {
            let explicit_cnt = item
                .mods
                .iter()
                .filter(|m| {
                    let l = m.text.to_lowercase();
                    m.kind != ModKind::Implicit
                        && !l.contains("uses remaining")
                        && !l.contains("осталось использован")
                        && !l.starts_with("adds ")
                        && !l.starts_with("добавляет ")
                })
                .count();
            if explicit_cnt < 2 {
                primary.push(mk_step(
                    "augment",
                    "Orb of Augmentation",
                    "Augment",
                    "Усиление",
                    "A",
                    "Add a 2nd mod (practically free)".to_string(),
                    "Добавить 2-й мод (почти бесплатно)".to_string(),
                    "Adds a second modifier to a 1-mod Magic Tablet.",
                    "Добавляет второй мод на синюю табличку с 1 модом.",
                ));
                return Some(CraftPlan { primary, advanced });
            }
        }
        return None;
    }

    // 2. Magic high-ilvl crafting base with T1/T2 anchor mod
    let slot = SlotContext::from_item(item);
    let open_p = item.open_prefixes.unwrap_or(0);
    let open_s = item.open_suffixes.unwrap_or(0);
    let has_open = open_p > 0 || open_s > 0;

    if item.rarity == ItemRarity::Magic {
        if slot.is_jewel && score >= 46 {
            let strong_jewel = breakdown
                .iter()
                .filter(|f| f.points >= 10 && !f.label.starts_with("Base ilvl"))
                .count();
            if strong_jewel >= 2 {
                primary.push(mk_step(
                    "regal",
                    "Regal Orb",
                    "Regal Orb",
                    "Сфера царей",
                    "A",
                    "Upgrade strong 2-mod Magic Jewel to Rare (then Exalt if 3rd hits)".to_string(),
                    "Улучшить сильный синий самоцвет в редкий (дальше Экзальт при удачном 3-м моде)".to_string(),
                    "Upgrades a 2-mod Magic Jewel to Rare, adding a 3rd modifier for a fraction of an Exalt.",
                    "Улучшает синий самоцвет с 2 сильными модами до редкого (добавляет 3-й мод за копейки).",
                ));
                return Some(CraftPlan { primary, advanced });
            }
        }
        if super::is_elite_magic_craft_base(item, slot, breakdown) {
            if super::magic_item_has_open_slot(item) {
                primary.push(mk_step(
                    "augment",
                    "Orb of Augmentation",
                    "Orb of Augmentation",
                    "Сфера усиления",
                    "A",
                    "Roll the 2nd Magic mod first (practically free) before Essence/Regal".to_string(),
                    "Сначала докрутить 2-й синий мод (почти бесплатно) до Сущности/Regal".to_string(),
                    "Adds the missing Prefix or Suffix to a 1-mod Magic crafting base before upgrading to Rare.",
                    "Добавляет недостающий префикс или суффикс синей базе с 1 модом перед апгрейдом в редкую.",
                ));
            }
            // Pick the verified PoE 2 Greater Essence matching this slot and missing stat
            let has_magic_mod = |pats: &[&str]| -> bool {
                item.mods.iter().any(|m| {
                    let low = m.text.to_lowercase();
                    pats.iter().any(|p| low.contains(p))
                })
            };
            let has_life = has_magic_mod(&["maximum life", "максимуму здоровья"]);
            let has_fire = has_magic_mod(&["fire resistance", "сопротивлению огню"]);
            let has_cold = has_magic_mod(&["cold resistance", "сопротивлению холоду"]);
            let has_light = has_magic_mod(&["lightning resistance", "сопротивлению молнии"]);
            let has_phys_pct =
                has_magic_mod(&["increased physical damage", "увеличение физического урона"]);
            let has_spell_dmg = has_magic_mod(&["spell damage", "урона от чар"]);

            let (ess_key, ess_en, ess_ru, desc_en, desc_ru) = if slot.is_attack_weapon {
                if !has_phys_pct {
                    (
                        "Greater Essence of Abrasion",
                        "Greater Essence of Abrasion",
                        "Большая сущность разрушения",
                        "Upgrade to Rare guaranteeing high % Physical Damage",
                        "Апгрейд в редкую с гарантией % физ. урона",
                    )
                } else {
                    (
                        "Greater Essence of Haste",
                        "Greater Essence of Haste",
                        "Большая сущность спешки",
                        "Upgrade to Rare guaranteeing Attack Speed (or Seeking for Crit)",
                        "Апгрейд в редкую с гарантией скорости атаки (или искания на крит)",
                    )
                }
            } else if slot.is_sceptre {
                (
                    "Greater Essence of Command",
                    "Greater Essence of Command",
                    "Большая сущность повеления",
                    "Upgrade to Rare guaranteeing Ally/Minion aura mod (or use Greater Regal)",
                    "Апгрейд в редкую с гарантией ауры для союзников/приспешников (или Большой Regal)",
                )
            } else if slot.is_quiver {
                (
                    "Greater Essence of Seeking",
                    "Greater Essence of Seeking",
                    "Большая сущность искания",
                    "Upgrade to Rare guaranteeing Critical Hit Chance (or Greater Regal)",
                    "Апгрейд в редкую с гарантией шанса крита (или Большая сфера царей)",
                )
            } else if slot.is_caster {
                if !has_spell_dmg {
                    (
                        "Greater Essence of Sorcery",
                        "Greater Essence of Sorcery",
                        "Большая сущность колдовства",
                        "Upgrade to Rare guaranteeing Spell Damage",
                        "Апгрейд в редкую с гарантией урона от чар",
                    )
                } else {
                    (
                        "Greater Essence of Seeking",
                        "Greater Essence of Seeking",
                        "Большая сущность искания",
                        "Upgrade to Rare guaranteeing Spell Critical Chance",
                        "Апгрейд в редкую с гарантией шанса крита для чар",
                    )
                }
            } else if (slot.is_armour_slot || slot.is_belt || slot.is_amulet)
                && !has_life
                && !slot.has_base_es
            {
                (
                    "Greater Essence of the Body",
                    "Greater Essence of the Body",
                    "Большая сущность тела",
                    "Upgrade to Rare guaranteeing +(100-139) maximum Life",
                    "Апгрейд в редкую с гарантией +(100-139) к максимуму здоровья",
                )
            } else if slot.is_armour_slot && !slot.is_belt {
                (
                    "Greater Essence of Enhancement",
                    "Greater Essence of Enhancement",
                    "Большая сущность улучшения",
                    "Guarantees 68-79% Armour/Evasion/ES (or Insulation/Thawing/Grounding for Res)",
                    "Гарантия 68-79% защиты базы (или изоляции/таяния/заземления на резист)",
                )
            } else if !has_cold {
                (
                    "Greater Essence of Thawing",
                    "Greater Essence of Thawing",
                    "Большая сущность таяния",
                    "Upgrade to Rare guaranteeing +(31-35)% Cold Resistance (or Ruin for Chaos Res)",
                    "Апгрейд в редкую с гарантией +(31-35)% к холоду (или гибели на хаос-рез)",
                )
            } else if !has_fire {
                (
                    "Greater Essence of Insulation",
                    "Greater Essence of Insulation",
                    "Большая сущность изоляции",
                    "Upgrade to Rare guaranteeing +(31-35)% Fire Resistance (or Ruin for Chaos Res)",
                    "Апгрейд в редкую с гарантией +(31-35)% к огню (или гибели на хаос-рез)",
                )
            } else if !has_light {
                (
                    "Greater Essence of Grounding",
                    "Greater Essence of Grounding",
                    "Большая сущность заземления",
                    "Upgrade to Rare guaranteeing +(31-35)% Lightning Resistance",
                    "Апгрейд в редкую с гарантией +(31-35)% к молнии",
                )
            } else {
                (
                    "Greater Essence of Ruin",
                    "Greater Essence of Ruin",
                    "Большая сущность гибели",
                    "Upgrade to Rare guaranteeing +(16-19)% Chaos Resistance",
                    "Апгрейд в редкую с гарантией +(16-19)% к сопротивлению хаосу",
                )
            };

            primary.push(mk_step(
                "essence",
                ess_key,
                ess_en,
                ess_ru,
                "A",
                desc_en.to_string(),
                desc_ru.to_string(),
                "Upgrades a Magic item to Rare while guaranteeing a high-tier modifier for this slot.",
                "Превращает синюю вещь в редкую и гарантирует нужный стат высокого тира для этого слота.",
            ));
            advanced.push(mk_step(
                "greater_regal",
                "Greater Regal Orb",
                "Greater Regal",
                "Большая сфера царей",
                "A",
                "Upgrade to Rare with a higher minimum mod tier".to_string(),
                "Апгрейд в редкую с отсечением низких тиров".to_string(),
                "Upgrades a Magic item to Rare, guaranteeing a higher minimum modifier level.",
                "Улучшает синюю вещь до редкой, отсекая слабые низкие тиры.",
            ));
            return Some(CraftPlan { primary, advanced });
        }
        return None;
    }

    if item.rarity != ItemRarity::Rare {
        return None;
    }

    let has_mod = |patterns: &[&str]| -> bool {
        item.mods.iter().any(|m| {
            let low = m.text.to_lowercase();
            patterns.iter().any(|p| low.contains(p))
        })
    };

    let attach_odds = |step: &mut CraftStep, odds: Option<crate::parser::poe2db::RollOdds>| {
        if let Some(o) = odds {
            if o.hit_pct >= 1.0 {
                step.hit_pct = Some(o.hit_pct);
                step.hit_approx = o.approx;
            }
        }
    };

    let fmt_odds_tip = |odds: Option<crate::parser::poe2db::RollOdds>,
                        orb_price: Option<f64>|
     -> (String, String) {
        let Some(o) = odds else {
            return (String::new(), String::new());
        };
        if o.hit_pct < 0.5 {
            return (String::new(), String::new());
        }
        let approx_en = if o.approx { "approx " } else { "" };
        let approx_ru = if o.approx { "прим. " } else { "" };
        if let Some(p) = orb_price.filter(|&v| v > 0.0) {
            let avg_cost = p / (o.hit_pct / 100.0);
            let cost_str = if avg_cost >= 10.0 {
                format!("~{:.0} ex", avg_cost)
            } else {
                format!("~{:.1} ex", avg_cost)
            };
            (
                format!(" Hit chance: {approx_en}{:.1}% ({cost_str} avg).", o.hit_pct),
                format!(" Шанс прока: {approx_ru}{:.1}% (в среднем {cost_str}).", o.hit_pct),
            )
        } else {
            (
                format!(" Hit chance: {approx_en}{:.1}%.", o.hit_pct),
                format!(" Шанс прока: {approx_ru}{:.1}%.", o.hit_pct),
            )
        }
    };

    let strong_explicit = breakdown
        .iter()
        .filter(|f| {
            f.affix_kind.as_deref() != Some("implicit")
                && matches!(f.quality, RollQuality::Top | RollQuality::Good)
        })
        .count();

    // Classic PoE 2 Boots 1-Exalt gamble: no Movement Speed yet (-20 penalty drops score to ~30),
    // but strong T1/T2 rolls AND an open Prefix where 1 cheap Exalt can hit 25-35% MS.
    let boots_no_ms = slot.is_boots && !has_mod(&["movement speed", "скорости передвижения"]);
    if boots_no_ms && open_p >= 1 && ilvl >= 65 && score >= 28 && strong_explicit >= 2 {
        let ms_targets: &[(&str, f64)] = &[("MovementVelocity", 25.0)];
        let ex_odds = crate::parser::poe2db::compute_step_odds(item, true, ms_targets, 0, false);
        let ex_price = price_lookup("Exalted Orb").or(Some(1.0));
        let (ex_tip_en, ex_tip_ru) = fmt_odds_tip(ex_odds, ex_price);
        let mut ex_step = mk_step(
            "exalt",
            "Exalted Orb",
            "Exalt",
            "Сфера возвышения",
            "P",
            "1-Exalt gamble for 25-35% Movement Speed".to_string(),
            "Рискнуть 1 Экзальтом ради 25-35% скорости бега".to_string(),
            &format!(
                "Strong boots missing Movement Speed with an open Prefix: 1 Exalt can turn them into an endgame pair.{ex_tip_en}"
            ),
            &format!(
                "Сильные сапоги без скорости бега со свободным префиксом: 1 дешёвый Экзальт может превратить их в дорогую вещь.{ex_tip_ru}"
            ),
        );
        attach_odds(&mut ex_step, ex_odds);
        primary.push(ex_step);
        if open_s > 0 && ilvl >= 78 {
            let sin_odds = crate::parser::poe2db::compute_step_odds(item, true, ms_targets, 0, true);
            let sin_price = price_lookup("Omen of Sinistral Exaltation");
            let (sin_tip_en, sin_tip_ru) = fmt_odds_tip(sin_odds, sin_price);
            let mut sin_step = mk_step(
                "sinistral_exalt",
                "Omen of Sinistral Exaltation",
                "Sinistral Exaltation",
                "Предзнам. левого возв.",
                "P",
                "Force Prefix for 25-35% MS (only if cheap)".to_string(),
                "Строго в префикс на 25-35% MS (если омен дешёвый)".to_string(),
                &format!(
                    "Forces your next Exalt into the open Prefix slot instead of the open Suffix.{sin_tip_en}"
                ),
                &format!(
                    "Заставляет следующий Экзальт лечь именно в префикс вместо суффикса.{sin_tip_ru}"
                ),
            );
            attach_odds(&mut sin_step, sin_odds);
            advanced.push(sin_step);
        }
        return Some(CraftPlan { primary, advanced });
    }

    // Strict ROI guard: never suggest spending currency on low-score, prefix-bricked, or 0P no-MS boots.
    let body_bricked = breakdown.iter().any(|f| {
        f.quality == RollQuality::Penalty
            && (f.label.contains("0 open Prefixes") || f.label.contains("0 свободных префиксов"))
    });
    let boots_no_ms_bricked = slot.is_boots
        && !has_mod(&["movement speed", "скорости передвижения"])
        && item.open_prefixes == Some(0);
    if score < 48 || body_bricked || boots_no_ms_bricked {
        return None;
    }
    let weapon_dps = item.weapon_stats.as_ref().map(|w| w.total_dps).unwrap_or(0.0);
    let has_plus_skills = has_mod(&[
        "level of all",
        "уровню всех",
        "уровню умений",
        "уровню камней",
    ]);
    let caster_suffixes_bricked =
        slot.is_caster && !slot.is_sceptre && !has_plus_skills && open_s == 0 && score < 65;
    let worth_crafting = has_open
        && ilvl >= 70
        && score >= 48
        && strong_explicit >= 2
        && !caster_suffixes_bricked
        && (!slot.is_two_hand_attack || weapon_dps >= 280.0);

    // 3. Quality projection (Whetstones / Armourer's Scraps)
    // Phase-gated: never recommend spending Quality currency while the item still has open crafting
    // slots (CRAFT phase), and require genuinely strong Body Armour defences before spending Scraps.
    if !worth_crafting && item.quality.unwrap_or(0) < 15 {
        if let Some(ws) = &item.weapon_stats {
            if ws.physical_dps >= 160.0 && score >= 62 {
                let cur_q = item.quality.unwrap_or(0) as f64;
                let mult = 1.20 / (1.0 + cur_q / 100.0);
                let proj = (ws.physical_dps * mult + ws.elemental_dps).round();
                if proj > ws.total_dps + 15.0 {
                    primary.push(mk_step(
                        "whetstone",
                        "Blacksmith's Whetstone",
                        "Whetstone",
                        "Точильный камень",
                        "Q",
                        format!("+20% Quality -> {:.0} -> {:.0} DPS", ws.total_dps, proj),
                        format!("+20% качества -> {:.0} -> {:.0} DPS", ws.total_dps, proj),
                        "Raises weapon quality up to 20%, multiplying base physical damage (do this before Vaal).",
                        "Поднимает качество оружия до 20%, умножая базовый физ. урон (делайте до сферы Ваал).",
                    ));
                }
            }
        } else if slot.is_armour_slot && score >= 74 {
            let has_def = if slot.is_body {
                item.defences.armour.unwrap_or(0) >= 800
                    || item.defences.evasion.unwrap_or(0) >= 800
                    || item.defences.energy_shield.unwrap_or(0) >= 350
            } else {
                item.defences.armour.unwrap_or(0) >= 350
                    || item.defences.evasion.unwrap_or(0) >= 350
                    || item.defences.energy_shield.unwrap_or(0) >= 180
            };
            if has_def {
                primary.push(mk_step(
                    "scrap",
                    "Armourer's Scrap",
                    "Armourer's Scrap",
                    "Деталь доспеха",
                    "Q",
                    "+20% Quality -> +20% base defences".to_string(),
                    "+20% качества -> +20% базовой защиты".to_string(),
                    "Raises armour quality up to 20%, multiplying base AR/EV/ES (do this before Vaal).",
                    "Поднимает качество брони до 20%, увеличивая базовые AR/EV/ES (делайте до сферы Ваал).",
                ));
            }
        }
    }

    // 4. Open Prefix / Suffix targets with Exalted Orb + Omens / Greater-Perfect tiers
    if worth_crafting {
        let has_life_mod = has_mod(&["to maximum life", "к максимуму здоровья"]);
        let has_ms_mod = has_mod(&["movement speed", "скорости передвижения"]);
        let has_spirit_mod = has_mod(&["to spirit", "к духу"]);
        let is_focus = slot.poe2db_slot == Some("focus");
        let (def_en, def_ru) = match (
            item.defences.armour.unwrap_or(0) > 0,
            item.defences.evasion.unwrap_or(0) > 0,
            item.defences.energy_shield.unwrap_or(0) > 0,
        ) {
            (true, true, _) => ("Armour / Evasion", "Броня / Уклонение"),
            (true, false, true) => ("Armour / ES", "Броня / ЭЩ"),
            (false, true, true) => ("Evasion / ES", "Уклонение / ЭЩ"),
            (true, false, false) => ("Armour", "Броня"),
            (false, true, false) => ("Evasion", "Уклонение"),
            (false, false, true) => ("Energy Shield", "Энергощит"),
            _ => ("Defences / ES", "Защита / ЭЩ"),
        };

        let p_targets: (String, String) = if slot.is_attack_weapon {
            ("Flat / % Damage".to_string(), "Плоский / % урон".to_string())
        } else if slot.is_sceptre {
            let mut en = Vec::new();
            let mut rv = Vec::new();
            if !has_spirit_mod {
                en.push("Spirit");
                rv.push("Дух");
            }
            en.push("Allies Dmg");
            rv.push("Урон союзников");
            en.push("Mana");
            rv.push("Мана");
            (en.join(" · "), rv.join(" · "))
        } else if is_focus {
            let mut en = vec!["Energy Shield"];
            let mut rv = vec!["Энергощит"];
            if !has_plus_skills {
                en.push("+Spell Lvls");
                rv.push("+Уровни чар");
            }
            en.push("Spell Dmg");
            rv.push("Урон чар");
            (en.join(" · "), rv.join(" · "))
        } else if slot.is_caster {
            let mut en = Vec::new();
            let mut rv = Vec::new();
            if !has_plus_skills {
                en.push("+Spell Lvls");
                rv.push("+Уровни чар");
            }
            en.push("Spell Dmg");
            rv.push("Урон чар");
            en.push("Extra Dmg");
            rv.push("Доп. урон");
            (en.join(" · "), rv.join(" · "))
        } else if slot.is_quiver {
            (
                "Bow Dmg · Flat Dmg · Life".to_string(),
                "Урон лука · Плоский урон · ХП".to_string(),
            )
        } else if slot.is_amulet {
            let mut en = Vec::new();
            let mut rv = Vec::new();
            if !has_spirit_mod {
                en.push("Spirit");
                rv.push("Дух");
            }
            if !has_life_mod {
                en.push("Max Life");
                rv.push("Макс. ХП");
            }
            en.push("Energy Shield");
            rv.push("Энергощит");
            (en.join(" · "), rv.join(" · "))
        } else if slot.is_ring {
            let mut en = Vec::new();
            let mut rv = Vec::new();
            if !has_life_mod {
                en.push("Max Life");
                rv.push("Макс. ХП");
            }
            en.push("Flat Dmg");
            rv.push("Плоский урон");
            en.push("Mana");
            rv.push("Мана");
            (en.join(" · "), rv.join(" · "))
        } else if slot.is_boots {
            let mut en = Vec::new();
            let mut rv = Vec::new();
            if !has_ms_mod {
                en.push("Movement Speed");
                rv.push("Скорость бега");
            }
            if !has_life_mod {
                en.push("Max Life");
                rv.push("Макс. ХП");
            }
            en.push(def_en);
            rv.push(def_ru);
            (en.join(" · "), rv.join(" · "))
        } else if slot.is_gloves {
            let mut en = Vec::new();
            let mut rv = Vec::new();
            if !has_life_mod {
                en.push("Max Life");
                rv.push("Макс. ХП");
            }
            en.push("Flat Attack Dmg");
            rv.push("Плоский урон атак");
            en.push(def_en);
            rv.push(def_ru);
            (en.join(" · "), rv.join(" · "))
        } else {
            let mut en = Vec::new();
            let mut rv = Vec::new();
            if !has_life_mod {
                en.push("Max Life");
                rv.push("Макс. ХП");
            }
            en.push(def_en);
            rv.push(def_ru);
            if slot.is_body && !has_spirit_mod {
                en.push("Spirit");
                rv.push("Дух");
            }
            (en.join(" · "), rv.join(" · "))
        };

        let s_targets = if slot.is_attack_weapon {
            ("Attack Speed · Crit · +Skills", "Скорость атаки · Крит · +Уровни")
        } else if slot.is_sceptre {
            ("Allies Speed / Crit · +Minion Lvls", "Скор. / Крит союзников · +Приспешники")
        } else if is_focus {
            ("Cast Speed · Spell Crit · Resists", "Скор. каста · Крит чар · Резисты")
        } else if slot.is_caster {
            ("Cast Speed · Spell Crit · Mana Regen", "Скор. каста · Крит чар · Реген маны")
        } else if slot.is_quiver {
            ("+Proj Lvls · Atk Speed · Crit", "+Уровни снарядов · Скор. атаки · Крит")
        } else if slot.is_gloves {
            ("Attack Speed · Resists · Crit", "Скорость атаки · Резисты · Крит")
        } else if slot.is_amulet {
            ("+Skill Lvls · Resists · Crit", "+Уровни умений · Резисты · Крит")
        } else {
            ("Ele / Chaos Res · Rarity (IIR)", "Резисты · Хаос-рез · Редкость")
        };

        let p_odds_targets: &[(&str, f64)] = if slot.is_attack_weapon {
            &[
                ("LocalPhysicalDamagePercent", 100.0),
                ("LocalIncreasedPhysicalDamagePercentAndAccuracyRating", 45.0),
                ("PhysicalDamage", 20.0),
                ("FireDamage", 45.0),
                ("ColdDamage", 40.0),
                ("LightningDamage", 45.0),
                ("IncreasedWeaponElementalDamagePercent", 50.0),
            ]
        } else if is_focus {
            &[
                ("BaseLocalDefences", 40.0),
                ("DefencesPercent", 50.0),
                ("IncreaseSocketedGemLevel", 2.0),
                ("WeaponCasterDamagePrefix", 30.0),
            ]
        } else if slot.is_caster {
            &[
                ("WeaponCasterDamagePrefix", 30.0),
                ("SpellDamageAndMana", 15.0),
                ("IncreaseSocketedGemLevel", 2.0),
                ("FireDamage", 18.0),
                ("ColdDamage", 18.0),
                ("LightningDamage", 18.0),
                ("BaseSpirit", 35.0),
                ("IncreasedMana", 110.0),
            ]
        } else if slot.is_quiver {
            &[
                ("IncreasedBowDamage", 25.0),
                ("PhysicalDamage", 10.0),
                ("FireDamage", 15.0),
                ("ColdDamage", 15.0),
                ("LightningDamage", 15.0),
                ("IncreasedLife", 80.0),
            ]
        } else if slot.is_amulet {
            &[
                ("BaseSpirit", 35.0),
                ("IncreasedLife", 90.0),
                ("DefencesPercent", 30.0),
                ("BaseLocalDefences", 40.0),
            ]
        } else if slot.is_ring {
            &[
                ("IncreasedLife", 90.0),
                ("IncreasedMana", 90.0),
                ("PhysicalDamage", 10.0),
                ("FireDamage", 15.0),
                ("ColdDamage", 15.0),
                ("LightningDamage", 15.0),
            ]
        } else if slot.is_boots {
            &[
                ("MovementVelocity", 25.0),
                ("IncreasedLife", 90.0),
                ("DefencesPercent", 50.0),
                ("BaseLocalDefences", 60.0),
            ]
        } else if slot.is_gloves {
            &[
                ("IncreasedLife", 80.0),
                ("PhysicalDamage", 10.0),
                ("FireDamage", 14.0),
                ("ColdDamage", 14.0),
                ("LightningDamage", 14.0),
                ("DefencesPercent", 50.0),
                ("BaseLocalDefences", 50.0),
            ]
        } else {
            &[
                ("IncreasedLife", 90.0),
                ("DefencesPercent", 50.0),
                ("BaseLocalDefences", 50.0),
                ("BaseSpirit", 40.0),
            ]
        };

        let s_odds_targets: &[(&str, f64)] = if slot.is_attack_weapon {
            &[
                ("IncreasedAttackSpeed", 12.0),
                ("CriticalStrikeChanceIncrease", 25.0),
                ("CriticalStrikeMultiplier", 18.0),
                ("IncreaseSocketedGemLevel", 2.0),
                ("AdditionalArrows", 1.0),
            ]
        } else if is_focus {
            &[
                ("IncreasedCastSpeed", 14.0),
                ("SpellCriticalStrikeChanceIncrease", 30.0),
                ("CriticalStrikeMultiplier", 18.0),
                ("FireResistance", 26.0),
                ("ColdResistance", 26.0),
                ("LightningResistance", 26.0),
                ("ChaosResistance", 14.0),
            ]
        } else if slot.is_caster {
            &[
                ("IncreasedCastSpeed", 16.0),
                ("SpellCriticalStrikeChanceIncrease", 35.0),
                ("CriticalStrikeMultiplier", 20.0),
            ]
        } else if slot.is_quiver {
            &[
                ("IncreaseSocketedGemLevel", 2.0),
                ("IncreasedAttackSpeed", 10.0),
                ("CriticalStrikeChanceIncrease", 25.0),
                ("CriticalStrikeMultiplier", 20.0),
            ]
        } else if slot.is_gloves {
            &[
                ("IncreasedAttackSpeed", 10.0),
                ("FireResistance", 26.0),
                ("ColdResistance", 26.0),
                ("LightningResistance", 26.0),
                ("ChaosResistance", 14.0),
                ("CriticalStrikeMultiplier", 18.0),
            ]
        } else if slot.is_amulet {
            &[
                ("IncreaseSocketedGemLevel", 2.0),
                ("AllResistances", 10.0),
                ("FireResistance", 26.0),
                ("ColdResistance", 26.0),
                ("LightningResistance", 26.0),
                ("ChaosResistance", 14.0),
                ("CriticalStrikeChanceIncrease", 25.0),
                ("CriticalStrikeMultiplier", 20.0),
            ]
        } else {
            &[
                ("FireResistance", 26.0),
                ("ColdResistance", 26.0),
                ("LightningResistance", 26.0),
                ("ChaosResistance", 14.0),
                ("AllResistances", 10.0),
                ("ItemFoundRarityIncrease", 15.0),
            ]
        };

        let ex_price = price_lookup("Exalted Orb").or(Some(1.0));
        if open_p > 0 {
            let odds = crate::parser::poe2db::compute_step_odds(item, true, p_odds_targets, 0, false);
            let (tip_en, tip_ru) = fmt_odds_tip(odds, ex_price);
            let mut step = mk_step(
                "exalt",
                "Exalted Orb",
                "Exalt",
                "Сфера возвышения",
                "P",
                p_targets.0.clone(),
                p_targets.1.clone(),
                &format!("Adds 1 random modifier into an open affix slot.{tip_en}"),
                &format!("Добавляет 1 случайный мод в свободный слот.{tip_ru}"),
            );
            attach_odds(&mut step, odds);
            primary.push(step);
        }
        if open_s > 0 {
            let odds = crate::parser::poe2db::compute_step_odds(item, false, s_odds_targets, 0, false);
            let (tip_en, tip_ru) = fmt_odds_tip(odds, ex_price);
            let mut step = mk_step(
                "exalt",
                "Exalted Orb",
                "Exalt",
                "Сфера возвышения",
                "S",
                s_targets.0.to_string(),
                s_targets.1.to_string(),
                &format!("Adds 1 random modifier into an open affix slot.{tip_en}"),
                &format!("Добавляет 1 случайный мод в свободный слот.{tip_ru}"),
            );
            attach_odds(&mut step, odds);
            primary.push(step);
        }

        // Advanced craft options (only for genuinely strong endgame bases: score >= 65 && ilvl >= 78)
        if score >= 65 && ilvl >= 78 {
            let prefer_prefix = open_p > 0;
            let main_targets = if prefer_prefix { p_odds_targets } else { s_odds_targets };
            let ge_odds = crate::parser::poe2db::compute_step_odds(item, prefer_prefix, main_targets, 55, false);
            let (ge_tip_en, ge_tip_ru) = fmt_odds_tip(ge_odds, price_lookup("Greater Exalted Orb"));
            let mut ge_step = mk_step(
                "greater_exalt",
                "Greater Exalted Orb",
                "Greater Exalt",
                "Великая сфера возв.",
                "O",
                "Higher floor (ilvl 55+): filters out low-tier junk".to_string(),
                "Выше пол тиров (55+): отсекает слабые моды".to_string(),
                &format!("Works like an Exalted Orb but guarantees minimum mod level 55+, avoiding T7-T10 bricks.{ge_tip_en}"),
                &format!("Работает как Экзальт, но гарантирует мин. уровень мода 55+, отсекая мусорные T7-T10.{ge_tip_ru}"),
            );
            attach_odds(&mut ge_step, ge_odds);
            advanced.push(ge_step);

            if score >= 80 && ilvl >= 81 {
                let pe_odds = crate::parser::poe2db::compute_step_odds(item, prefer_prefix, main_targets, 70, false);
                let (pe_tip_en, pe_tip_ru) = fmt_odds_tip(pe_odds, price_lookup("Perfect Exalted Orb"));
                let mut pe_step = mk_step(
                    "perfect_exalt",
                    "Perfect Exalted Orb",
                    "Perfect Exalt",
                    "Безупречная сфера возв.",
                    "O",
                    "Endgame slam: min mod level 70+".to_string(),
                    "Топ-слэм: мин. уровень мода 70+".to_string(),
                    &format!("Premium Exalted Orb guaranteeing high-tier endgame rolls (worth it only on Rank S / multi-div bases).{pe_tip_en}"),
                    &format!("Элитный Экзальт с гарантией высоких тиров (окупается только на S-базах дороже пары дивайнов).{pe_tip_ru}"),
                );
                attach_odds(&mut pe_step, pe_odds);
                advanced.push(pe_step);
            }

            if open_p > 0 && open_s > 0 {
                let sin_odds = crate::parser::poe2db::compute_step_odds(item, true, p_odds_targets, 0, true);
                let (sin_tip_en, sin_tip_ru) = fmt_odds_tip(sin_odds, price_lookup("Omen of Sinistral Exaltation"));
                let mut sin_step = mk_step(
                    "sinistral_exalt",
                    "Omen of Sinistral Exaltation",
                    "Sinistral Exaltation",
                    "Предзнам. левого возв.",
                    "P",
                    "Force next Exalt into Prefix only".to_string(),
                    "Следующий Экзальт строго в Префикс".to_string(),
                    &format!("Keep active in inventory: forces your next Exalted Orb to roll a Prefix (Damage / Life / ES / MS).{sin_tip_en}"),
                    &format!("Активируйте ПКМ в инвентаре: следующий Экзальт гарантированно добавит Префикс.{sin_tip_ru}"),
                );
                attach_odds(&mut sin_step, sin_odds);
                advanced.push(sin_step);

                let dex_odds = crate::parser::poe2db::compute_step_odds(item, false, s_odds_targets, 0, true);
                let (dex_tip_en, dex_tip_ru) = fmt_odds_tip(dex_odds, price_lookup("Omen of Dextral Exaltation"));
                let mut dex_step = mk_step(
                    "dextral_exalt",
                    "Omen of Dextral Exaltation",
                    "Dextral Exaltation",
                    "Предзнам. правого возв.",
                    "S",
                    "Force next Exalt into Suffix only".to_string(),
                    "Следующий Экзальт строго в Суффикс".to_string(),
                    &format!("Keep active in inventory: forces your next Exalted Orb to roll a Suffix (Resists / Speed / Crit / +Skills).{dex_tip_en}"),
                    &format!("Активируйте ПКМ в инвентаре: следующий Экзальт гарантированно добавит Суффикс.{dex_tip_ru}"),
                );
                attach_odds(&mut dex_step, dex_odds);
                advanced.push(dex_step);
            }
        }
    }

    // 5. Omen of Whittling exact lowest-ilvl target detector (safe: never recommends if a good/top mod shares the lowest ilvl)
    if score >= 68 && ilvl >= 78 {
        let mut min_lv: Option<u32> = None;
        let mut lowest_factors: Vec<&ScoreFactor> = Vec::new();
        for f in breakdown {
            if f.affix_kind.as_deref() == Some("implicit")
                || f.affix_kind.as_deref() == Some("fractured")
                || f.tier_bands.is_empty()
            {
                continue;
            }
            let Some(tier_num) = f.tier else { continue };
            let Some(band) = f.tier_bands.iter().find(|b| b.tier == tier_num) else {
                continue;
            };
            match min_lv {
                None => {
                    min_lv = Some(band.ilvl);
                    lowest_factors.push(f);
                }
                Some(cur_min) if band.ilvl < cur_min => {
                    min_lv = Some(band.ilvl);
                    lowest_factors.clear();
                    lowest_factors.push(f);
                }
                Some(cur_min) if band.ilvl == cur_min => {
                    lowest_factors.push(f);
                }
                _ => {}
            }
        }
        let all_lowest_weak = !lowest_factors.is_empty()
            && lowest_factors
                .iter()
                .all(|f| f.points <= 6 && matches!(f.quality, RollQuality::Weak | RollQuality::Mid));
        if all_lowest_weak {
            if let (Some(lv), Some(target_f)) = (min_lv, lowest_factors.first()) {
                let short_lbl: String = target_f.label.chars().take(36).collect();
                advanced.push(mk_step(
                    "whittling",
                    "Omen of Whittling",
                    "Whittling + Chaos",
                    "Отсечение + Хаос",
                    "O",
                    format!("Removes lowest-ilvl mod: \"{short_lbl}\" (req lv {lv})"),
                    format!("Снимет самый слабый мод: \"{short_lbl}\" (ур. {lv})"),
                    "Omen of Whittling makes your next Chaos Orb specifically remove the lowest-level modifier and add a new one. Only profitable on multi-divine items.",
                    "Предзнаменование отсечения заставляет Сферу хаоса удалить именно мод с самым низким уровнем требования. Окупается только на вещах дороже пары дивайнов.",
                ));
            }
        }
    }

    // 6. Fracturing Orb candidate (ilvl 82+, 4 explicit mods, T1 top anchor, not already fractured)
    let is_fractured = item.mods.iter().any(|m| m.kind == ModKind::Fractured);
    if !is_fractured
        && ilvl >= 82
        && score >= 65
        && open_p.saturating_add(open_s) == 2
        && breakdown
            .iter()
            .any(|f| f.tier == Some(1) && f.quality == RollQuality::Top)
    {
        if let Some(t1_mod) = breakdown
            .iter()
            .find(|f| f.tier == Some(1) && f.quality == RollQuality::Top)
        {
            let short_t1: String = t1_mod.label.chars().take(34).collect();
            advanced.push(mk_step(
                "fracturing",
                "Fracturing Orb",
                "Fracturing Orb",
                "Сфера раскола",
                "O",
                format!("25% chance to permanently lock T1 \"{short_t1}\""),
                format!("Шанс 25% навсегда зафиксировать T1 \"{short_t1}\""),
                "Locks 1 of 4 modifiers permanently so Chaos/Annul cannot remove it.",
                "Навсегда фиксирует 1 из 4 модов (Сферы хаоса и отмены его больше не удалят).",
            ));
        }
    }

    // 7. Pre-Vaal finishing checklist: Artificer sockets, Runes, Amulet Anoint, Vaal Orb
    let max_expected_sockets: u32 =
        if slot.is_body || slot.is_two_hand_attack || slot.poe2db_slot == Some("staff") {
            2
        } else if slot.is_armour_slot || slot.is_weapon {
            1
        } else {
            0
        };
    let rune_count = item.mods.iter().filter(|m| m.kind == ModKind::Rune).count() as u32;
    let needs_sockets = !worth_crafting
        && max_expected_sockets > 0
        && item.sockets < max_expected_sockets
        && score >= 74;
    if needs_sockets {
        primary.push(mk_step(
            "artificer",
            "Artificer's Orb",
            "Artificer's Orb",
            "Сфера ремесленника",
            "R",
            format!("Add Rune socket ({}/{max_expected_sockets}) before Vaal", item.sockets),
            format!("Пробить гнездо под руну ({}/{max_expected_sockets}) до Vaal", item.sockets),
            "Adds a Rune/Soul Core socket to weapons or armour. Always do this before Vaal Orb.",
            "Добавляет гнездо под Руну или Ядро души. Всегда делайте это ДО сферы Ваал.",
        ));
    } else if !worth_crafting && item.sockets > rune_count && score >= 68 {
        let empty = item.sockets - rune_count;
        let sock_en = if empty == 1 { "1 empty socket" } else { &format!("{empty} empty sockets") };
        let (hint_en, hint_ru) = if slot.is_weapon {
            (
                format!("{sock_en}: % phys, elem dmg, or crit"),
                format!("Пустых гнёзд: {empty} (% физ. урон, стих. урон или крит)"),
            )
        } else {
            (
                format!("{sock_en}: resists, defences, or life/mana"),
                format!("Пустых гнёзд: {empty} (резисты, защита или ХП/мана)"),
            )
        };
        let mut rune_step = mk_step(
            "rune",
            "Iron Rune",
            "Runes / Soul Cores",
            "Руны / Ядра душ",
            "R",
            hint_en,
            hint_ru,
            "Fill empty sockets with Runes or Soul Cores before Vaal Orb.",
            "Заполните пустые гнёзда Рунами или Ядрами душ до сферы Ваал.",
        );
        // Don't show a single specific rune's price since players choose any Rune/Soul Core.
        rune_step.price_ex = None;
        primary.push(rune_step);
    }

    let has_enchant = item.mods.iter().any(|m| m.kind == ModKind::Enchant);
    let needs_anoint = !worth_crafting && slot.is_amulet && !has_enchant && score >= 72;
    if needs_anoint {
        primary.push(mk_step(
            "anoint",
            "Distilled Ire",
            "Distilled Emotions",
            "Эмоции (помазание)",
            "A",
            "Anoint a notable passive before Vaal Orb".to_string(),
            "Нанести помазание пассивки до сферы Ваал".to_string(),
            "Use 3 Distilled Emotions to anoint a passive skill on this Amulet (cannot be changed after Vaal).",
            "Нанесите пассивку с помощью 3 Эмоций Делириума (после сферы Ваал поменять нельзя).",
        ));
    }

    let can_have_std_quality = slot.is_weapon || slot.is_armour_slot;
    let needs_quality = can_have_std_quality && item.quality.unwrap_or(0) < 15;
    if item.open_prefixes == Some(0) && item.open_suffixes == Some(0) && score >= 80 {
        let pre_vaal_note = if needs_anoint {
            (
                "6/6 full: Anoint with Distilled Emotions before Vaal, or sell as-is",
                "Все 6 модов заняты: нанесите помазание до Ваал, либо продавайте как есть",
            )
        } else if needs_sockets || needs_quality {
            (
                "6/6 full: sell as-is, or finish Quality/Sockets before Vaal",
                "Все 6 модов заняты: продажа или сфера Ваал (после качества/гнёзд)",
            )
        } else if max_expected_sockets == 0 {
            (
                "6/6 full: sell as-is or Vaal for enchant / overroll",
                "Все 6 модов заняты: продажа или Ваал ради зачарования / оверролла",
            )
        } else {
            (
                "6/6 full: sell as-is or Vaal for extra socket / overroll",
                "Все 6 модов заняты: продажа или Ваал ради доп. гнезда / оверролла",
            )
        };
        primary.push(mk_step(
            "vaal",
            "Vaal Orb",
            "Vaal Orb",
            "Сфера Ваал",
            "F",
            pre_vaal_note.0.to_string(),
            pre_vaal_note.1.to_string(),
            "Unpredictable final corruption: can add an extra socket, enchant, or overroll stats, or brick the item.",
            "Финальное осквернение: может добавить доп. гнездо, зачарование или поднять статы сверх макс., либо испортить вещь.",
        ));
    }

    if primary.is_empty() && advanced.is_empty() {
        None
    } else {
        Some(CraftPlan { primary, advanced })
    }
}

/// Generates compact, slot-aware zero-AI crafting, quality, anoint, and rune hints (`TAG|text` micro-rows).
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_smart_craft_advice(
    item: &ParsedItem,
    slot: &SlotContext,
    final_score: u8,
    move_speed: f64,
    max_life: f64,
    total_res: f64,
    plus_skills: f64,
    open_p: u8,
    open_s: u8,
    worth_crafting: bool,
) -> (Option<String>, Option<String>) {
    let mut en_parts: Vec<String> = Vec::new();
    let mut ru_parts: Vec<String> = Vec::new();

    // Never recommend spending Whetstones, Scraps, Exalts, or Runes on TRASH items.
    if final_score < 48 && !worth_crafting {
        return (None, None);
    }

    let has_mod = |patterns: &[&str]| -> bool {
        item.mods.iter().any(|m| {
            let low = m.text.to_lowercase();
            patterns.iter().any(|p| low.contains(p))
        })
    };

    // 1. +20% Quality projection on uncorrupted usable/strong physical weapons or high-defence armour
    if !item.corrupted && item.quality.unwrap_or(0) < 15 {
        if let Some(ws) = &item.weapon_stats {
            if ws.physical_dps >= 120.0 && final_score >= 48 {
                let cur_q = item.quality.unwrap_or(0) as f64;
                let mult = 1.20 / (1.0 + cur_q / 100.0);
                let proj_total = (ws.physical_dps * mult + ws.elemental_dps).round();
                if proj_total > ws.total_dps + 15.0 {
                    en_parts.push(format!(
                        "Q|Apply Whetstones (+20% Quality) → {:.0} → {:.0} DPS",
                        ws.total_dps, proj_total
                    ));
                    ru_parts.push(format!(
                        "Q|Поднять качество точилками (+20%) → {:.0} → {:.0} DPS",
                        ws.total_dps, proj_total
                    ));
                }
            }
        } else if slot.is_armour_slot && final_score >= 55 {
            let has_def = item.defences.armour.unwrap_or(0) >= 200
                || item.defences.evasion.unwrap_or(0) >= 200
                || item.defences.energy_shield.unwrap_or(0) >= 120;
            if has_def {
                en_parts.push("Q|Apply Armourer's Scraps (+20% Quality) → +20% base defences".to_string());
                ru_parts.push("Q|Поднять качество деталями (+20%) → +20% защиты базы".to_string());
            }
        }
    }

    // Detect actual defence type on armour pieces so we never suggest Armour on an ES robe
    let (def_en, def_ru) = match (
        item.defences.armour.unwrap_or(0) > 0,
        item.defences.evasion.unwrap_or(0) > 0,
        item.defences.energy_shield.unwrap_or(0) > 0,
    ) {
        (true, true, _) => ("Armour / Evasion", "Броня / Уклонение"),
        (true, false, true) => ("Armour / ES", "Броня / ЭЩ"),
        (false, true, true) => ("Evasion / ES", "Уклонение / ЭЩ"),
        (true, false, false) => ("% Armour", "% Броня"),
        (false, true, false) => ("% Evasion", "% Уклонение"),
        (false, false, true) => ("Energy Shield", "Энергощит"),
        _ => ("Defences / ES", "Защита / ЭЩ"),
    };

    // 2. Slot-specific open Prefix / Suffix craft targets (only when crafting is economically justified)
    if slot.is_boots && move_speed < 10.0 && open_p >= 1 && !item.corrupted && final_score >= 30 {
        en_parts.push("P|Movement Speed (Exalt)".to_string());
        ru_parts.push("P|Скорость бега (MS, Экзальт)".to_string());
    } else if worth_crafting {
        if open_p > 0 {
            let (p_en, p_ru) = if slot.is_attack_weapon {
                let has_pct_phys =
                    has_mod(&["increased physical damage", "увеличение физического урона"]);
                let has_flat = has_mod(&["adds ", "добавляет "]);
                if has_pct_phys && !has_flat {
                    ("Flat Phys / Elem Damage", "Плоский физ / стих. урон")
                } else if has_flat && !has_pct_phys {
                    ("% Physical Damage", "% Физ. урон")
                } else {
                    ("Flat / % Damage", "Плоский / % урон")
                }
            } else if slot.is_caster {
                (
                    "% Spell Damage · Gain Extra Dmg · Spirit",
                    "% Урон чар · Доп. урон · Дух",
                )
            } else if slot.is_quiver {
                let has_bow = has_mod(&["damage with bow skills", "урона умениями лука"]);
                if !has_bow {
                    ("% Bow Damage · Flat Damage", "% Урон лука · Плоский урон")
                } else {
                    ("Flat Attack Damage · Life", "Плоский урон · ХП")
                }
            } else if slot.is_amulet {
                if item.spirit.is_none() && !has_mod(&["to spirit", "к духу"]) {
                    ("Spirit · Max Life · ES", "Дух · ХП · ЭЩ")
                } else {
                    ("Max Life · ES · % Defences", "ХП · ЭЩ · % Защиты")
                }
            } else if slot.is_ring {
                ("Max Life · Mana · Flat Damage", "ХП · Мана · Плоский урон")
            } else if slot.is_belt {
                if max_life >= 40.0 {
                    ("Armour · Mana", "Броня · Мана")
                } else {
                    ("Max Life · Mana · Armour", "Макс. ХП · Мана · Броня")
                }
            } else if slot.is_jewel {
                ("% Damage · Max ES · Block", "% Урон · Макс. ЭЩ · Блок")
            } else if max_life < 40.0 {
                if slot.has_base_es {
                    ("Max Life · Energy Shield", "Макс. ХП · Энергощит")
                } else {
                    ("Max Life · % Defences", "Макс. ХП · % Защиты")
                }
            } else {
                (def_en, def_ru)
            };
            en_parts.push(format!("P|{p_en}"));
            ru_parts.push(format!("P|{p_ru}"));
        }

        if open_s > 0 {
            let (s_en, s_ru) = if slot.is_attack_weapon {
                (
                    "Attack Speed · Crit · +Skill Lvls",
                    "Скорость атаки · Крит · +Уровни",
                )
            } else if slot.is_caster {
                if plus_skills < 1.0 {
                    (
                        "+Spell Skill Lvls · Cast Speed",
                        "+Уровни чар · Скорость каста",
                    )
                } else {
                    (
                        "Cast Speed · Crit · Mana Regen",
                        "Скорость каста · Крит · Реген маны",
                    )
                }
            } else if slot.is_quiver {
                (
                    "+Projectile Lvls · Atk Speed · Crit",
                    "+Уровни снарядов · Скор. атаки · Крит",
                )
            } else if slot.is_gloves {
                (
                    "Attack Speed · Resists · Crit",
                    "Скорость атаки · Резисты · Крит",
                )
            } else if slot.is_amulet && plus_skills < 1.0 {
                ("+Skill Lvls · Resists · Crit", "+Уровни умений · Резисты · Крит")
            } else if slot.is_jewel {
                (
                    "Crit · Atk/Cast Speed · Mana Regen",
                    "Крит · Скор. атаки/каста · Реген маны",
                )
            } else if total_res < 60.0 {
                ("Ele / Chaos Res · Rarity (IIR)", "Резисты · Хаос-рез · IIR")
            } else {
                ("Chaos Res · Attributes · IIR", "Хаос-рез · Статы · IIR")
            };
            en_parts.push(format!("S|{s_en}"));
            ru_parts.push(format!("S|{s_ru}"));
        }
    } else if !item.corrupted
        && item.open_prefixes == Some(0)
        && item.open_suffixes == Some(0)
        && final_score >= 68
    {
        en_parts.push("F|6/6 full: sell as-is or Vaal".to_string());
        ru_parts.push("F|Все 6 аффиксов заняты: продажа или сфера Ваал".to_string());
    }

    // Reminder to fill empty Rune sockets on strong gear
    let rune_count = item.mods.iter().filter(|m| m.kind == ModKind::Rune).count() as u32;
    if item.sockets > rune_count && final_score >= 55 {
        let empty = item.sockets - rune_count;
        en_parts.push(format!("R|{empty} empty socket(s): Runes / Soul Cores"));
        ru_parts.push(format!("R|Пустых гнёзд: {empty} (Руны / Ядра)"));
    }

    let en = if en_parts.is_empty() {
        None
    } else {
        Some(en_parts.join("\n"))
    };
    let ru = if ru_parts.is_empty() {
        None
    } else {
        Some(ru_parts.join("\n"))
    };
    (en, ru)
}
