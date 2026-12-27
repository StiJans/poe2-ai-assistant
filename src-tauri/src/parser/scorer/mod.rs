mod craft;
mod mods;
mod special;

#[cfg(test)]
mod tests;

pub use craft::{
    build_craft_plan, compute_craft_diff, CraftDiff, CraftPlan, CraftSnapshot, CraftStep,
    CraftValueDelta,
};

use crate::parser::{ItemRarity, ModKind, ParsedItem};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RollQuality {
    Top,
    Good,
    Mid,
    Weak,
    Penalty,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierBand {
    pub tier: u8,
    pub start_pct: u8,
    pub end_pct: u8,
    pub lo: f64,
    pub hi: f64,
    pub ilvl: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreFactor {
    pub label: String,
    pub points: i16,
    pub quality: RollQuality,
    /// Optional tier marker captured from Ctrl+Alt+C (e.g. Some(1) -> "T1")
    pub tier: Option<u8>,
    /// Affix slot/kind for badge rendering: "prefix" | "suffix" | "implicit" | "desecrated" | "fractured"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affix_kind: Option<String>,
    /// True when this factor comes from a multi-line hybrid affix block (used to label hybrid breakdown tooltips).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_hybrid: bool,
    /// Cross-tier roll strength 0..=100 relative to the T1 ceiling for this stat.
    #[serde(default)]
    pub roll_pct: Option<u8>,
    /// Lowest-tier min value for this stat on this slot (e.g. 6.0 for elemental res).
    #[serde(default)]
    pub min_value: Option<f64>,
    /// T1 ceiling value for this stat on this slot (e.g. 45.0 for elemental res), if available.
    #[serde(default)]
    pub max_value: Option<f64>,
    /// Per-tier segments along the global roll bar from `poe2db.tw` (for notches + hover tooltip).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tier_bands: Vec<TierBand>,
    /// True when `min_value` / `max_value` represent average damage bounds for a dual `Adds X to Y` mod.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_avg_bounds: bool,
}

impl ScoreFactor {
    pub(crate) fn plain(label: String, points: i16, quality: RollQuality, tier: Option<u8>) -> Self {
        Self {
            label,
            points,
            quality,
            tier,
            affix_kind: None,
            is_hybrid: false,
            roll_pct: None,
            min_value: None,
            max_value: None,
            tier_bands: Vec::new(),
            is_avg_bounds: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalScoreReport {
    /// 0..=100 heuristic score assembled transparently from `breakdown`.
    pub score: u8,
    /// Letter grade: "S" | "A" | "B" | "C" | "D"
    pub grade: String,
    /// Transparent per-mod & slot breakdown showing how the Score was built.
    pub breakdown: Vec<ScoreFactor>,
    /// Short summary highlight chips (e.g. "320 DPS", "+62% Res", "+2 Skill Lvls").
    pub highlights: Vec<String>,
    /// Top 3 mods sorted by contribution.
    pub key_mods: Vec<String>,
    /// "trash" | "sell" | "craft" | "keep"
    pub suggested_action: &'static str,
    pub summary_en: String,
    pub summary_ru: String,
    pub craft_en: Option<String>,
    pub craft_ru: Option<String>,
}

/// Centralized slot classification shared across mod scoring, craft advice, and economics.
/// Eliminates duplicated string-matching bugs (such as Quarterstaff vs Caster Staff).
#[derive(Debug, Clone, Copy)]
pub(crate) struct SlotContext {
    pub is_boots: bool,
    pub is_gloves: bool,
    pub is_body: bool,
    pub is_armour_slot: bool,
    pub is_amulet: bool,
    pub is_ring: bool,
    pub is_belt: bool,
    pub is_quiver: bool,
    pub is_jewel: bool,
    pub is_caster: bool,
    pub is_sceptre: bool,
    pub is_weapon: bool,
    pub is_attack_weapon: bool,
    pub is_two_hand_attack: bool,
    pub has_base_es: bool,
    pub poe2db_slot: Option<&'static str>,
}

impl SlotContext {
    pub fn from_item(item: &ParsedItem) -> Self {
        let cls = item.item_class.to_lowercase();
        let is_boots = cls.contains("boot") || cls.contains("сапог") || cls.contains("ботин");
        let is_gloves = cls.contains("glove") || cls.contains("перчат");
        let is_body = cls.contains("body") || cls.contains("доспех");
        let is_armour_slot = is_body
            || is_boots
            || is_gloves
            || cls.contains("helmet")
            || cls.contains("шлем")
            || cls.contains("shield")
            || cls.contains("щит")
            || cls.contains("buckler")
            || cls.contains("баклер")
            || cls.contains("тарджет")
            || cls.contains("focus")
            || cls.contains("foci")
            || cls.contains("фокус");
        let is_amulet = cls.contains("amulet") || cls.contains("амулет");
        let is_ring = cls.contains("ring") || cls.contains("кольц");
        let is_belt = cls.contains("belt") || cls.contains("пояс");
        let is_quiver = cls.contains("quiver") || cls.contains("колчан");
        let is_jewel = cls.contains("jewel") || cls.contains("самоцвет");
        let is_quarterstaff = cls.contains("quartersta")
            || cls.contains("боевой посох")
            || cls.contains("боевые посох");
        let is_sceptre = cls.contains("sceptre") || cls.contains("скипетр");
        let is_caster = !is_quarterstaff
            && (cls.contains("wand")
                || cls.contains("жезл")
                || cls.contains("stave")
                || cls.contains("staff")
                || cls.contains("посох")
                || cls.contains("foci")
                || cls.contains("focus")
                || cls.contains("фокус")
                || is_sceptre);
        let is_weapon = item.weapon_stats.is_some();
        let is_attack_weapon = is_weapon && !is_caster;
        let is_two_hand_attack = is_quarterstaff
            || cls.contains("bow")
            || cls.contains("лук")
            || cls.contains("crossbow")
            || cls.contains("арбалет")
            || cls.contains("самострел")
            || cls.contains("talisman")
            || cls.contains("талисман")
            || cls.contains("two hand")
            || cls.contains("двуручн");

        Self {
            is_boots,
            is_gloves,
            is_body,
            is_armour_slot,
            is_amulet,
            is_ring,
            is_belt,
            is_quiver,
            is_jewel,
            is_caster,
            is_sceptre,
            is_weapon,
            is_attack_weapon,
            is_two_hand_attack,
            has_base_es: item.defences.energy_shield.unwrap_or(0) >= 80,
            poe2db_slot: crate::parser::poe2db::item_class_to_slot(&item.item_class),
        }
    }
}

pub(crate) fn mod_affix_kind(m: &crate::parser::ItemMod) -> Option<String> {
    if let Some(at) = m.affix_type {
        return Some(match at {
            crate::parser::AffixType::Prefix => "prefix".to_string(),
            crate::parser::AffixType::Suffix => "suffix".to_string(),
        });
    }
    match m.kind {
        ModKind::Implicit => Some("implicit".to_string()),
        ModKind::Desecrated => Some("desecrated".to_string()),
        ModKind::Fractured => Some("fractured".to_string()),
        _ => None,
    }
}

fn is_notable_base_implicit(low: &str) -> bool {
    low.contains("immune to ")
        || low.contains("иммунитет к ")
        || low.contains("to spirit")
        || low.contains("к духу")
        || low.contains("additional arrow")
        || low.contains("дополнительный снаряд")
        || low.contains("дополнительную стрелу")
        || low.contains("all elemental resistances")
        || low.contains("сопротивлению всем стихиям")
        || (low.contains("chaos") && low.contains("resistance"))
        || (low.contains("хаосу") && low.contains("сопротивлению"))
        || low.contains("charm slot")
        || (low.contains("ячейк") && low.contains("оберег"))
        || low.contains("movement speed")
        || low.contains("скорости передвижения")
}

/// Deterministic local scorer for PoE 2 gear and special items (EN and RU).
pub fn score_rare_item(item: &ParsedItem) -> LocalScoreReport {
    let cls = item.item_class.to_lowercase();
    let base_low = item.base_type.to_lowercase();

    // Dedicated evaluators for non-equipment PoE 2 item archetypes
    if cls.contains("waystone")
        || cls.contains("путев")
        || base_low.contains("waystone")
        || base_low.contains("путев")
    {
        return special::score_waystone(item);
    }
    if cls.contains("flask")
        || cls.contains("флакон")
        || cls.contains("charm")
        || cls.contains("оберег")
    {
        return special::score_flask_or_charm(item);
    }
    if cls.contains("relic") || cls.contains("реликв") {
        return special::score_relic(item);
    }
    if cls.contains("tablet") || cls.contains("скрижал") || cls.contains("плитк") {
        return special::score_tablet(item);
    }

    let slot = SlotContext::from_item(item);
    let mut raw_score: i32 = 0;
    let mut breakdown: Vec<ScoreFactor> = Vec::new();
    let mut highlights: Vec<String> = Vec::new();

    let ilvl = item.item_level.unwrap_or(75);
    // Adaptive scaling: beginners in Acts 1-6 (ilvl 10..65) are judged against what can actually roll
    // at that item level instead of endgame ilvl 82 standards.
    let scale = ((ilvl as f64) / 75.0).clamp(0.35, 1.0);
    let is_leveling = ilvl < 65;

    // 1. Item Level base value (endgame bonus only; leveling items get fair neutral baseline)
    if let Some(lv) = item.item_level {
        let (pts, q) = if lv >= 81 {
            (10, RollQuality::Good)
        } else if lv >= 75 {
            (6, RollQuality::Mid)
        } else {
            (0, RollQuality::Weak)
        };
        if pts > 0 {
            raw_score += pts as i32;
            breakdown.push(ScoreFactor::plain(format!("Base ilvl {lv}"), pts, q, None));
        }
    }

    // Local weapon damage rolls are reflected in tDPS rather than scored separately.
    if let Some(ws) = &item.weapon_stats {
        let (base_top, base_good, base_mid) = if slot.is_two_hand_attack {
            (580.0, 390.0, 275.0)
        } else {
            (460.0, 290.0, 185.0)
        };
        let (pts, q) = if ws.total_dps >= base_top * scale {
            (52, RollQuality::Top)
        } else if ws.total_dps >= base_good * scale {
            (36, RollQuality::Good)
        } else if ws.total_dps >= base_mid * scale {
            (20, RollQuality::Mid)
        } else {
            (-10, RollQuality::Penalty)
        };
        raw_score += pts as i32;
        if pts > 0 {
            highlights.push(format!("{:.0} DPS", ws.total_dps));
        }
        breakdown.push(ScoreFactor::plain(
            format!(
                "Weapon {:.0} tDPS ({:.0} phys / {:.0} elem)",
                ws.total_dps, ws.physical_dps, ws.elemental_dps
            ),
            pts,
            q,
            None,
        ));
    }

    // 3. Base Spirit (Sceptres have 100 base Spirit natively; score only meaningful upgrades above baseline)
    if let Some(sp) = item.spirit {
        let spirit_eval = if slot.is_sceptre {
            if sp >= 175 {
                Some((24, RollQuality::Top))
            } else if sp >= 155 {
                Some((20, RollQuality::Top))
            } else if sp >= 140 {
                Some((15, RollQuality::Good))
            } else if sp >= 130 {
                Some((8, RollQuality::Mid))
            } else {
                None
            }
        } else if sp >= 45 {
            Some((20, RollQuality::Top))
        } else if sp >= 30 {
            Some((13, RollQuality::Good))
        } else {
            Some((5, RollQuality::Mid))
        };
        if let Some((pts, q)) = spirit_eval {
            raw_score += pts as i32;
            highlights.push(format!("Spirit {sp}"));
            breakdown.push(ScoreFactor::plain(format!("Spirit +{sp}"), pts, q, None));
        }
    }

    // 3b. Total Armour / Evasion / Energy Shield on armour pieces (supports single & hybrid bases)
    let mut base_es_scored = false;
    if slot.is_armour_slot {
        let ar = item.defences.armour.unwrap_or(0);
        let ev = item.defences.evasion.unwrap_or(0);
        let es = item.defences.energy_shield.unwrap_or(0);
        let non_zero_count = usize::from(ar > 0) + usize::from(ev > 0) + usize::from(es > 0);
        let (top_t, good_t, mid_t) = if slot.is_body {
            (1300.0, 850.0, 500.0)
        } else {
            (600.0, 400.0, 240.0)
        };
        let (es_top, es_good, es_mid) = if slot.is_body {
            (550.0, 350.0, 200.0)
        } else {
            (280.0, 170.0, 100.0)
        };

        let def_result: Option<(String, i16, RollQuality, bool)> = if non_zero_count >= 2 {
            // Hybrid defence (e.g. AR 895 / EV 817 or EV 387 / ES 120): weight ES at ~2.4x AR/EV
            let combined = (ar as f64) + (ev as f64) + (es as f64) * 2.4;
            let mut parts: Vec<String> = Vec::with_capacity(3);
            if ar > 0 {
                parts.push(format!("AR {ar}"));
            }
            if ev > 0 {
                parts.push(format!("EV {ev}"));
            }
            if es > 0 {
                parts.push(format!("ES {es}"));
            }
            let lbl = parts.join(" / ");
            if combined >= top_t * scale {
                Some((lbl, 15, RollQuality::Top, es > 0))
            } else if combined >= good_t * scale {
                Some((lbl, 10, RollQuality::Good, es > 0))
            } else if combined >= mid_t * scale {
                Some((lbl, 5, RollQuality::Mid, es > 0))
            } else {
                None
            }
        } else if es > 0 {
            let v = es as f64;
            if v >= es_top * scale {
                Some((format!("ES {es}"), 15, RollQuality::Top, true))
            } else if v >= es_good * scale {
                Some((format!("ES {es}"), 10, RollQuality::Good, true))
            } else if v >= es_mid * scale {
                Some((format!("ES {es}"), 5, RollQuality::Mid, true))
            } else {
                None
            }
        } else if ev > 0 {
            let v = ev as f64;
            if v >= top_t * scale {
                Some((format!("Evasion {ev}"), 15, RollQuality::Top, false))
            } else if v >= good_t * scale {
                Some((format!("Evasion {ev}"), 10, RollQuality::Good, false))
            } else if v >= mid_t * scale {
                Some((format!("Evasion {ev}"), 5, RollQuality::Mid, false))
            } else {
                None
            }
        } else if ar > 0 {
            let v = ar as f64;
            if v >= top_t * scale {
                Some((format!("Armour {ar}"), 15, RollQuality::Top, false))
            } else if v >= good_t * scale {
                Some((format!("Armour {ar}"), 10, RollQuality::Good, false))
            } else if v >= mid_t * scale {
                Some((format!("Armour {ar}"), 5, RollQuality::Mid, false))
            } else {
                None
            }
        } else {
            None
        };

        if let Some((lbl, pts, q, is_es)) = def_result {
            base_es_scored = is_es;
            raw_score += pts as i32;
            highlights.push(lbl.clone());
            breakdown.push(ScoreFactor::plain(lbl, pts, q, None));
        }
    }

    // 4. Evaluate EVERY rolled mod individually
    let mut total_res: f64 = 0.0;
    let mut move_speed: f64 = 0.0;
    let mut max_life: f64 = 0.0;
    let mut life_mod_count: u8 = 0;
    let mut life_mod_points: i32 = 0;
    let mut plus_skills: f64 = 0.0;
    let mut top_roll_count: u8 = 0;
    let mut strong_explicit_rolls: usize = 0;
    let mut dead_explicit_mods: usize = 0;

    for m in &item.mods {
        if m.kind == ModKind::Rune {
            continue;
        }
        let low = m.text.to_lowercase();
        let is_belt_charm_slots = m.kind == ModKind::Implicit
            && (low.contains("charm slot")
                || (low.contains("ячейк") && low.contains("оберег")));
        let is_notable_imp = m.kind == ModKind::Implicit && is_notable_base_implicit(&low);
        if m.kind == ModKind::Implicit && !item.corrupted && !is_belt_charm_slots && !is_notable_imp {
            continue;
        }

        let mut eval = mods::evaluate_mod_roll(m, &slot, scale, base_es_scored);
        if m.kind == ModKind::Implicit && !is_belt_charm_slots {
            eval.points = (eval.points / 2).min(10);
        }
        if is_belt_charm_slots && eval.points == 0 {
            continue;
        }
        raw_score += eval.points as i32;

        if eval.quality == RollQuality::Top {
            top_roll_count += 1;
        }
        if m.kind != ModKind::Implicit
            && matches!(eval.quality, RollQuality::Top | RollQuality::Good)
        {
            strong_explicit_rolls += 1;
        }
        // Track zero-value dead affixes (Thorns, Light Radius, reduced Attr Req, Poison/Bleed Duration)
        // excluding local weapon/armour mods that contribute to total DPS or total defences.
        if m.kind != ModKind::Implicit
            && eval.points == 0
            && eval.quality == RollQuality::Weak
            && !m.is_hybrid
            && !(slot.is_weapon
                && (low.contains("physical damage")
                    || low.contains("adds ")
                    || low.contains("добавляет ")
                    || low.contains("физического урона")))
            && !(slot.is_armour_slot
                && (low.contains("armour")
                    || low.contains("evasion")
                    || low.contains("energy shield")
                    || low.contains("брон")
                    || low.contains("уклонен")
                    || low.contains("энергетическ")))
        {
            dead_explicit_mods += 1;
        }
        total_res += eval.res_contrib;
        move_speed = move_speed.max(eval.ms_contrib);
        if eval.life_contrib > 0.0 {
            max_life += eval.life_contrib;
            life_mod_count += 1;
            life_mod_points += eval.points as i32;
        }
        plus_skills = plus_skills.max(eval.skill_contrib);

        let bar = mods::estimate_mod_roll_bar(m, &slot);
        breakdown.push(ScoreFactor {
            label: m.text.clone(),
            points: eval.points,
            quality: eval.quality,
            tier: m.tier,
            affix_kind: mod_affix_kind(m),
            is_hybrid: m.is_hybrid,
            roll_pct: bar.roll_pct,
            min_value: bar.min_value,
            max_value: bar.max_value,
            tier_bands: bar.tier_bands,
            is_avg_bounds: bar.is_avg_bounds,
        });
    }

    // Hybrid Life bonus: when flat + hybrid Life split across 2 mods (e.g. +51 and +26 = +77 Life),
    // restore the missing points compared to evaluating the combined Life pool directly.
    if life_mod_count >= 2 {
        let (top_l, good_l, mid_l) = if slot.is_body && scale >= 0.85 {
            (
                (175.0 * scale).max(60.0),
                (130.0 * scale).max(45.0),
                (85.0 * scale).max(30.0),
            )
        } else {
            (
                (90.0 * scale).max(38.0),
                (65.0 * scale).max(26.0),
                (40.0 * scale).max(16.0),
            )
        };
        let combined_life_pts: i32 = if max_life >= top_l {
            20
        } else if max_life >= good_l {
            14
        } else if max_life >= mid_l {
            7
        } else {
            2
        };
        if combined_life_pts > life_mod_points {
            raw_score += combined_life_pts - life_mod_points;
        }
    }

    // 5. Slot-specific sanity checks & synergies
    let boots_no_ms_bricked = slot.is_boots
        && !is_leveling
        && move_speed < (10.0 * scale).max(5.0)
        && item.open_prefixes == Some(0);
    if slot.is_boots && move_speed < (10.0 * scale).max(5.0) {
        let pen = if is_leveling {
            -12
        } else if boots_no_ms_bricked {
            -30
        } else {
            -20
        };
        raw_score += pen as i32;
        let lbl = if item.locale == crate::parser::GameLocale::Ru {
            "Нет скорости передвижения на сапогах".to_string()
        } else {
            "No Movement Speed on Boots".to_string()
        };
        breakdown.push(ScoreFactor::plain(lbl, pen, RollQuality::Penalty, None));
    }

    // 5a. Jewels (max 4 mods: 2P/2S): scale strong synergistic combos and penalize clashing archetypes
    // (e.g. Minions + Daggers/Bows/Traps, or incompatible weapon classes on one jewel).
    let mut jewel_archetype_clash = false;
    let mut strong_jewel_mods: usize = 0;
    if slot.is_jewel {
        strong_jewel_mods = breakdown
            .iter()
            .filter(|f| f.points >= 10 && !f.label.starts_with("Base ilvl"))
            .count();
        let has_minion = item.mods.iter().any(|m| {
            let l = m.text.to_lowercase();
            l.contains("minion") || l.contains("приспешн") || l.contains("теней")
        });
        let has_attack_specific = item.mods.iter().any(|m| {
            let l = m.text.to_lowercase();
            l.contains("bow")
                || l.contains("лук")
                || l.contains("spear")
                || l.contains("копь")
                || l.contains("dagger")
                || l.contains("кинжал")
                || l.contains("crossbow")
                || l.contains("арбалет")
                || l.contains("attack speed")
                || l.contains("скорости атаки")
        });
        let has_trap_or_spell_only = item.mods.iter().any(|m| {
            let l = m.text.to_lowercase();
            l.contains("trap")
                || l.contains("ловуш")
                || l.contains("cast speed")
                || l.contains("скорости сотворения")
                || l.contains("spell damage")
                || l.contains("урона от чар")
        });
        jewel_archetype_clash =
            (has_minion && (has_attack_specific || has_trap_or_spell_only))
                || (has_attack_specific && has_trap_or_spell_only);
        if jewel_archetype_clash {
            raw_score -= 14;
        } else if strong_jewel_mods >= 4 {
            raw_score += 36;
            highlights.push("4× Jewel Synergy".to_string());
        } else if strong_jewel_mods == 3 {
            raw_score += 24;
            highlights.push("3× Jewel Synergy".to_string());
        } else if strong_jewel_mods == 2 {
            raw_score += 18;
            highlights.push("2× Jewel Combo".to_string());
        }
    }

    let good_or_top = breakdown
        .iter()
        .filter(|f| matches!(f.quality, RollQuality::Top | RollQuality::Good))
        .count();
    if good_or_top >= 4 && top_roll_count >= 1 {
        raw_score += 10;
        highlights.push(format!("{good_or_top}× Strong Rolls"));
    } else if top_roll_count >= 2 {
        highlights.push(format!("{top_roll_count}× Top Rolls"));
    }

    if plus_skills >= 1.0 {
        highlights.push(format!("+{plus_skills:.0} Skill Lvl"));
    }
    if move_speed >= 20.0 {
        highlights.push(format!("{move_speed:.0}% MS"));
    }
    if total_res >= 45.0 {
        highlights.push(format!("+{total_res:.0}% Res"));
    }
    if max_life >= 65.0 {
        highlights.push(format!("+{max_life:.0} Life"));
    }

    // Sort breakdown: Top -> Good -> Mid -> Penalty -> Weak, then points DESC, then better tier ASC
    breakdown.sort_by(|a, b| {
        let rank = |q: RollQuality| match q {
            RollQuality::Top => 0,
            RollQuality::Good => 1,
            RollQuality::Mid => 2,
            RollQuality::Penalty => 3,
            RollQuality::Weak => 4,
        };
        rank(a.quality)
            .cmp(&rank(b.quality))
            .then_with(|| b.points.cmp(&a.points))
            .then_with(|| a.tier.unwrap_or(99).cmp(&b.tier.unwrap_or(99)))
    });

    let key_mods: Vec<String> = breakdown
        .iter()
        .filter(|f| f.points > 0 && !f.label.starts_with("Base ilvl"))
        .take(3)
        .map(|f| f.label.clone())
        .collect();

    let open_p = item.open_prefixes.unwrap_or(0);
    let open_s = item.open_suffixes.unwrap_or(0);
    let has_open = (open_p > 0 || open_s > 0) && !item.corrupted;
    let weapon_dps = item.weapon_stats.as_ref().map(|w| w.total_dps).unwrap_or(0.0);

    // 5b. Body Armour bricked-prefix check (0 open Prefixes + weak total defence + no strong Life)
    // Prevents calling e.g. ES 209 / 0P 2S or AR 352 EV 321 / 0P 2S a "CRAFT / Rank A" chest.
    let ar = item.defences.armour.unwrap_or(0);
    let ev = item.defences.evasion.unwrap_or(0);
    let es = item.defences.energy_shield.unwrap_or(0);
    let body_low_def = slot.is_body
        && es < 300
        && ar < 700
        && ev < 700
        && (ar + ev) < 900
        && (ar + es) < 650
        && (ev + es) < 650;
    let body_prefixes_bricked = slot.is_body
        && !is_leveling
        && item.open_prefixes == Some(0)
        && body_low_def
        && max_life < 120.0;
    if body_prefixes_bricked {
        let pen = -14;
        raw_score += pen as i32;
        let lbl = if item.locale == crate::parser::GameLocale::Ru {
            "Слабая защита и 0 свободных префиксов".to_string()
        } else {
            "Low defence with 0 open Prefixes".to_string()
        };
        breakdown.push(ScoreFactor::plain(lbl, pen, RollQuality::Penalty, None));
    }

    // 5c. Low-defence Shields without +Block or +Skills (e.g. AR 178 / ES 57 with T5/T6 defence prefixes)
    // should not reach Rank S even with Life + triple resist (market prices them at 1-5 ex).
    let has_block_roll = item.mods.iter().any(|m| {
        let l = m.text.to_lowercase();
        l.contains("block chance") || l.contains("шанса блока") || l.contains("шансу блока")
    });
    let shield_low_def = slot.poe2db_slot == Some("shield")
        && !is_leveling
        && plus_skills < 1.0
        && !has_block_roll
        && ar < 350
        && ev < 350
        && es < 150
        && (ar + ev + es) < 350;
    if shield_low_def {
        raw_score -= 12;
    }

    // 5d. Full 6/6 item with >=2 dead explicit mods (Thorns/Light Radius/Attr Req/Duration):
    // bricking open slots into dead rolls must lower the score, never inflate CRAFT -> VALUABLE.
    if !is_leveling
        && item.rarity == ItemRarity::Rare
        && !has_open
        && item.open_prefixes == Some(0)
        && item.open_suffixes == Some(0)
        && dead_explicit_mods >= 2
    {
        raw_score -= 8;
    }

    // Campaign gear (ilvl < 65) caps at Rank B (64/100) unless it carries endgame-liquid rolls
    // (+2/+3 skills or 30%+ MS boots), avoiding misleading Rank A badges on leveling drops.
    let has_liquid_low_ilvl_roll = plus_skills >= 2.0 || (slot.is_boots && move_speed >= 30.0);
    let mut final_score = raw_score.clamp(0, 100) as u8;
    if is_leveling && !has_liquid_low_ilvl_roll {
        final_score = final_score.min(64);
    }
    // Endgame Quivers and Amulets without +Skills (and fewer than 4 true Top rolls) cap at Rank A (82/100)
    // so solid non-chase rolls don't inflate into Rank S (90-100).
    if !is_leveling
        && (slot.is_quiver || slot.is_amulet)
        && plus_skills < 1.0
        && top_roll_count < 4
    {
        final_score = final_score.min(82);
    }
    if shield_low_def {
        final_score = final_score.min(76);
    }
    // Non-chase endgame armour (Life + dual resists without 3rd resist / Spirit / +Skills / massive defence)
    // caps at Rank A (78/100) instead of inflating to Rank S (90+) when 1 ex copies flood Trade.
    let has_spirit_roll = item.spirit.unwrap_or(0) >= 25
        || item.mods.iter().any(|m| {
            let l = m.text.to_lowercase();
            l.contains("to spirit") || l.contains("к духу")
        });
    if !is_leveling
        && slot.is_armour_slot
        && !slot.is_boots
        && !has_spirit_roll
        && plus_skills < 1.0
        && total_res < 95.0
        && top_roll_count < 3
        && ar < 900
        && ev < 900
        && es < 350
    {
        final_score = final_score.min(78);
    }
    // Single-resist endgame armour (<45% total res) without Crit, IIR, Attack Speed, Spirit, +Skills,
    // or high defence caps at Rank B (60/100) so 1-exalt helmets/gloves don't jump into VALUABLE (68).
    let has_armour_chase_suffix = item.mods.iter().any(|m| {
        let l = m.text.to_lowercase();
        l.contains("attack speed")
            || l.contains("скорости атаки")
            || l.contains("critical")
            || l.contains("критическ")
            || l.contains("rarity of items")
            || l.contains("редкости найденных")
            || l.contains("adds ")
            || l.contains("добавляет ")
            || l.contains("chaos resistance")
            || l.contains("сопротивлению хаосу")
    });
    if !is_leveling
        && slot.is_armour_slot
        && !slot.is_boots
        && !has_spirit_roll
        && !has_armour_chase_suffix
        && plus_skills < 1.0
        && total_res < 45.0
        && top_roll_count < 3
        && ar < 750
        && ev < 750
        && es < 280
    {
        final_score = final_score.min(60);
    }
    // Non-ES endgame armour (Armour/Evasion) with 0 Life, 0% Elemental Resists, and 0 open Prefixes
    // is unsellable vendor trash unless it carries elite base defences or Gloves attack carry mods.
    let has_ele_res = item.mods.iter().any(|m| {
        let l = m.text.to_lowercase();
        !l.contains("chaos")
            && !l.contains("хаос")
            && (l.contains("fire resistance")
                || l.contains("cold resistance")
                || l.contains("lightning resistance")
                || l.contains("all elemental resistances")
                || l.contains("сопротивлению огню")
                || l.contains("сопротивлению холоду")
                || l.contains("сопротивлению молнии")
                || l.contains("сопротивлению всем стихиям"))
    });
    let has_gloves_attack_carry = slot.is_gloves
        && item.mods.iter().any(|m| {
            let l = m.text.to_lowercase();
            l.contains("attack speed")
                || l.contains("скорости атаки")
                || l.contains("adds ")
                || l.contains("добавляет ")
        });
    if !is_leveling
        && slot.is_armour_slot
        && !slot.has_base_es
        && !slot.is_boots
        && !has_spirit_roll
        && !has_ele_res
        && !has_gloves_attack_carry
        && plus_skills < 1.0
        && max_life < 10.0
        && ar < 900
        && ev < 900
        && item.open_prefixes == Some(0)
    {
        final_score = final_score.min(42);
    }
    // Endgame Boots with 0% Movement Speed and 0 open Prefixes are permanently bricked (TRASH).
    if boots_no_ms_bricked {
        final_score = final_score.min(42);
    }

    // Economic craft bar: spending Exalts/Omens only makes sense on ilvl 70+ rares
    // with Rank B+ (score >= 48), at least 2 strong explicit rolls, and unbricked core slots,
    // OR on strong compatible 2-mod Magic Jewels (Regal Orb candidates).
    let magic_jewel_regal = slot.is_jewel
        && item.rarity == ItemRarity::Magic
        && !item.corrupted
        && !jewel_archetype_clash
        && strong_jewel_mods >= 2
        && final_score >= 46;
    let boots_ms_gamble = slot.is_boots
        && !item.corrupted
        && item.rarity == ItemRarity::Rare
        && ilvl >= 65
        && move_speed < 10.0
        && open_p >= 1
        && strong_explicit_rolls >= 2
        && final_score >= 28;
    // Caster weapons (Wands/Staves/Foci) without +Spell Skills and 0 open Suffixes cannot slam
    // +Skills, Cast Speed, or Crit, so don't recommend Exalt-crafting weak 1P/0S bases.
    let caster_suffixes_bricked =
        slot.is_caster && !slot.is_sceptre && plus_skills < 1.0 && open_s == 0 && final_score < 65;
    let worth_crafting = magic_jewel_regal
        || (has_open
            && item.rarity == ItemRarity::Rare
            && ilvl >= 70
            && final_score >= 48
            && strong_explicit_rolls >= 2
            && !body_prefixes_bricked
            && !boots_no_ms_bricked
            && !caster_suffixes_bricked
            && !jewel_archetype_clash
            && (!slot.is_two_hand_attack || weapon_dps >= 280.0));

    // Small open-slot potential bump (+4) only when truly worth crafting so bricking into dead mods drops score.
    if worth_crafting && !is_leveling {
        final_score = (final_score.saturating_add(4)).min(100);
    }
    let grade = grade_from_score(final_score);

    let (suggested_action, summary_en, summary_ru) = if final_score >= 68 {
        if is_leveling {
            (
                "keep",
                format!("Rank {grade} ({final_score}/100 for ilvl {ilvl}): strong leveling item, equip without spending Exalts."),
                format!("Ранг {grade} ({final_score}/100 для ур. {ilvl}): сильный предмет на прокачку, можно надеть без траты Экзальтов."),
            )
        } else if worth_crafting {
            (
                "craft",
                format!("Rank {grade} ({final_score}/100): strong foundation with open slots. Exalt/Omen craft is justified."),
                format!("Ранг {grade} ({final_score}/100): сильная основа и свободные слоты. Докрафт Экзальтом оправдан."),
            )
        } else {
            (
                "sell",
                format!("Rank {grade} ({final_score}/100): strong mod combination with solid rolls, worth keeping or selling."),
                format!("Ранг {grade} ({final_score}/100): сильные моды и достойные роллы, ценный предмет."),
            )
        }
    } else if worth_crafting {
        if magic_jewel_regal {
            (
                "craft",
                format!("Rank {grade} ({final_score}/100): strong 2-mod Magic Jewel, worth a cheap Regal Orb to fish for a 3rd synergistic stat."),
                format!("Ранг {grade} ({final_score}/100): сильный синий самоцвет с 2 синергичными модами, стоит кинуть Сферу царей (Regal)."),
            )
        } else {
            (
                "craft",
                format!("Rank {grade} ({final_score}/100): clean ilvl {ilvl} base with strong rolls and open slots, good Exalt candidate."),
                format!("Ранг {grade} ({final_score}/100): чистая база ур. {ilvl} с сильными роллами и открытыми слотами, оправдан Экзальт."),
            )
        }
    } else if boots_ms_gamble {
        (
            "craft",
            format!("Rank {grade} ({final_score}/100): missing Movement Speed, but strong rolls and an open Prefix: worth a 1-Exalt gamble for 25-35% MS."),
            format!("Ранг {grade} ({final_score}/100): нет скорости бега, но сильные моды и свободный префикс: стоит рискнуть 1 Экзальтом ради 25-35% MS."),
        )
    } else if final_score >= 48 {
        if is_leveling {
            (
                "keep",
                format!("Rank {grade} ({final_score}/100 for ilvl {ilvl}): solid leveling upgrade, do not spend currency."),
                format!("Ранг {grade} ({final_score}/100 для ур. {ilvl}): рабочий предмет на прокачку, тратить валюту не стоит."),
            )
        } else if has_open {
            (
                "keep",
                format!("Rank {grade} ({final_score}/100): filler gear for self-use. If not better than equipped, disenchant (not worth Exalts)."),
                format!("Ранг {grade} ({final_score}/100): проходная вещь: если не лучше текущей экипировки, распыляй (Экзальты не окупятся)."),
            )
        } else {
            (
                "keep",
                format!("Rank {grade} ({final_score}/100): mid-tier filler gear. If not better than equipped, disenchant."),
                format!("Ранг {grade} ({final_score}/100): проходная вещь: если не лучше текущей экипировки, можно распылить."),
            )
        }
    } else {
        let (en_msg, ru_msg) = if slot.is_weapon {
            (
                format!("Rank {grade} ({final_score}/100): weak mods or low weapon DPS. Vendor or disenchant."),
                format!("Ранг {grade} ({final_score}/100): слабые моды или низкий DPS. Торговцу или на распыление."),
            )
        } else {
            (
                format!("Rank {grade} ({final_score}/100): weak stats for this item level. Vendor or disenchant."),
                format!("Ранг {grade} ({final_score}/100): слабые статы для этого уровня. Торговцу или на распыление."),
            )
        };
        ("trash", en_msg, ru_msg)
    };

    let (craft_en, craft_ru) = craft::build_smart_craft_advice(
        item,
        &slot,
        final_score,
        move_speed,
        max_life,
        total_res,
        plus_skills,
        open_p,
        open_s,
        worth_crafting,
    );

    LocalScoreReport {
        score: final_score,
        grade,
        breakdown,
        highlights,
        key_mods,
        suggested_action,
        summary_en,
        summary_ru,
        craft_en,
        craft_ru,
    }
}

pub(crate) fn grade_from_score(score: u8) -> String {
    match score {
        85..=100 => "S",
        68..=84 => "A",
        48..=67 => "B",
        28..=47 => "C",
        _ => "D",
    }
    .to_string()
}
