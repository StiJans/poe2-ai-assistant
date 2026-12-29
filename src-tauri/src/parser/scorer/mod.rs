mod craft;
mod mods;
mod special;

#[cfg(test)]
mod tests;

pub use craft::{
    build_craft_plan, compute_craft_diff, lookup_craft_session_steps, record_craft_session_step,
    CraftDiff, CraftLogStep, CraftPlan, CraftSessionLog, CraftSnapshot, CraftStep, CraftValueDelta,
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

    let explicitly_full_slots =
        item.open_prefixes == Some(0) && item.open_suffixes == Some(0);

    // 1. Item Level base value (endgame craft potential bonus; capped at +6 on finished 0P/0S items)
    if let Some(lv) = item.item_level {
        let (pts, q) = if lv >= 81 && !explicitly_full_slots {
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
    // Bows have lower base DPS than 2H Maces/Crossbows: 480+ tDPS (or 400+ pure pDPS) is Top-tier.
    let mut weapon_dps_bricked = false;
    if let Some(ws) = &item.weapon_stats {
        let is_bow = slot.poe2db_slot == Some("bow");
        let (base_top, base_good, base_mid) = if is_bow {
            (480.0, 340.0, 230.0)
        } else if slot.is_two_hand_attack {
            (580.0, 390.0, 275.0)
        } else {
            (460.0, 290.0, 185.0)
        };
        let is_top_bow_phys = is_bow && ws.physical_dps >= 400.0 * scale;
        let is_high_2h_dps = slot.is_two_hand_attack && !is_bow && ws.total_dps >= 470.0 * scale;
        let (pts, q) = if ws.total_dps >= base_top * scale || is_top_bow_phys {
            (52, RollQuality::Top)
        } else if is_high_2h_dps {
            (44, RollQuality::Good)
        } else if ws.total_dps >= base_good * scale {
            (36, RollQuality::Good)
        } else if ws.total_dps >= base_mid * scale {
            (20, RollQuality::Mid)
        } else {
            weapon_dps_bricked = true;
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
    let mut armour_def_strong = false;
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
            if pts >= 15 {
                armour_def_strong = true;
            }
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
        let is_high_weapon_accuracy = slot.is_attack_weapon
            && (low.contains("accuracy") || low.contains("к меткости"))
            && m.values.first().copied().unwrap_or(0.0) >= 300.0;
        if m.kind != ModKind::Implicit
            && eval.points == 0
            && eval.quality == RollQuality::Weak
            && !m.is_hybrid
            && !is_high_weapon_accuracy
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
    // Only count mods that actually scored points (>= 8) toward archetype clash so a 0-point dead 4th mod
    // (e.g. "11% increased Minion/Shadow Life") never nukes a synergistic 2-3 mod Spell+Ele Sapphire.
    let mut jewel_archetype_clash = false;
    let mut strong_jewel_mods: usize = 0;
    if slot.is_jewel {
        strong_jewel_mods = breakdown
            .iter()
            .filter(|f| f.points >= 10 && !f.label.starts_with("Base ilvl"))
            .count();
        let has_minion = breakdown.iter().any(|f| {
            if f.points < 8 {
                return false;
            }
            let l = f.label.to_lowercase();
            l.contains("minion") || l.contains("приспешн") || l.contains("теней")
        });
        let has_attack_specific = breakdown.iter().any(|f| {
            if f.points < 8 {
                return false;
            }
            let l = f.label.to_lowercase();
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
        let has_trap_or_spell_only = breakdown.iter().any(|f| {
            if f.points < 8 {
                return false;
            }
            let l = f.label.to_lowercase();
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

    // 5a2. Rings & Amulets:
    // (a) Conflicting single-element `% increased Fire / Cold / Lightning Damage`: a build only scales
    //     one element, so subtract the weaker conflicting element(s) instead of double-counting.
    // (b) Caster vs Attack archetype conflict (e.g. Cast Speed + Flat Attack Damage): no build benefits
    //     from both, so penalize by the weaker side instead of inflating to 100/100 Rank S.
    let mut jewellery_archetype_clash = false;
    let mut best_archetype_strong: usize = 0;
    if !is_leveling && item.rarity == ItemRarity::Rare && (slot.is_ring || slot.is_amulet) {
        // (a) Single-element % damage conflict
        let mut ele_pct_factors: Vec<(&'static str, i16)> = Vec::new();
        for f in &breakdown {
            let l = f.label.to_lowercase();
            let is_pct_dmg = (l.contains("increased") || l.contains("увеличение"))
                && (l.contains("damage") || l.contains("урона"))
                && !l.contains("elemental")
                && !l.contains("стихий")
                && !l.contains("adds ")
                && !l.contains("добавляет ")
                && !l.contains("resistance")
                && !l.contains("сопротивлению")
                && f.points > 0;
            if is_pct_dmg {
                if l.contains("fire") || l.contains("огн") {
                    ele_pct_factors.push(("fire", f.points));
                } else if l.contains("cold") || l.contains("холод") {
                    ele_pct_factors.push(("cold", f.points));
                } else if l.contains("lightning") || l.contains("молн") {
                    ele_pct_factors.push(("lightning", f.points));
                }
            }
        }
        if ele_pct_factors.len() >= 2 {
            let mut distinct: Vec<&str> = ele_pct_factors.iter().map(|(e, _)| *e).collect();
            distinct.sort_unstable();
            distinct.dedup();
            if distinct.len() >= 2 {
                let max_pts = ele_pct_factors.iter().map(|(_, p)| *p).max().unwrap_or(0);
                let total_pts: i16 = ele_pct_factors.iter().map(|(_, p)| *p).sum();
                let redundant = total_pts - max_pts;
                if redundant > 0 {
                    raw_score -= redundant as i32;
                }
            }
        }

        // (b) Caster vs Attack archetype clash: only trigger when BOTH sides actually scored points (>= 8)
        // so a single 0-point dead attack/cast mod never penalizes an otherwise clean ring/amulet.
        let is_cast_txt = |l: &str| {
            l.contains("cast speed")
                || l.contains("скорости сотворения")
                || l.contains("spell damage")
                || l.contains("урона от чар")
        };
        let is_attack_txt = |l: &str| {
            ((l.contains("adds ") || l.contains("добавляет "))
                && (l.contains("to attacks") || l.contains("к атакам")))
                || l.contains("attack speed")
                || l.contains("скорости атаки")
                || ((l.contains("leech") || l.contains("похищается"))
                    && (l.contains("attack") || l.contains("атак")))
        };
        let mut cast_pts: i16 = 0;
        let mut atk_pts: i16 = 0;
        let mut cast_strong: usize = 0;
        let mut atk_strong: usize = 0;
        let mut shared_strong: usize = 0;
        let mut ele_pct_strong_seen = false;
        for f in &breakdown {
            if f.label.starts_with("Base ilvl") {
                continue;
            }
            let l = f.label.to_lowercase();
            let is_strong = matches!(f.quality, RollQuality::Top | RollQuality::Good);
            if is_cast_txt(&l) {
                cast_pts += f.points.max(0);
                if is_strong {
                    cast_strong += 1;
                }
            } else if is_attack_txt(&l) {
                atk_pts += f.points.max(0);
                if is_strong {
                    atk_strong += 1;
                }
            } else if is_strong {
                let is_ele_pct = (l.contains("increased") || l.contains("увеличение"))
                    && (l.contains("damage") || l.contains("урона"))
                    && (l.contains("fire")
                        || l.contains("cold")
                        || l.contains("lightning")
                        || l.contains("огн")
                        || l.contains("холод")
                        || l.contains("молн"))
                    && !l.contains("elemental")
                    && !l.contains("стихий");
                if is_ele_pct {
                    if !ele_pct_strong_seen {
                        ele_pct_strong_seen = true;
                        shared_strong += 1;
                    }
                } else {
                    shared_strong += 1;
                }
            }
        }
        // Also recognize Pearl Ring Cast Speed implicit even if scored below 8 points
        let has_pearl_cast_implicit = item.mods.iter().any(|m| {
            m.kind == ModKind::Implicit && is_cast_txt(&m.text.to_lowercase())
        });
        if (cast_pts >= 8 || has_pearl_cast_implicit) && atk_pts >= 8 {
            jewellery_archetype_clash = true;
            best_archetype_strong = shared_strong + cast_strong.max(atk_strong);
            let weaker_side = cast_pts.min(atk_pts);
            let pen = -(weaker_side.clamp(10, 16));
            raw_score += pen as i32;
            let lbl = if item.locale == crate::parser::GameLocale::Ru {
                "Смешанные моды (атаки и чары)".to_string()
            } else {
                "Mixed Attack & Caster mods".to_string()
            };
            breakdown.push(ScoreFactor::plain(lbl, pen, RollQuality::Penalty, None));
        }
    }

    let good_or_top = breakdown
        .iter()
        .filter(|f| {
            !f.label.starts_with("Base ilvl")
                && matches!(f.quality, RollQuality::Top | RollQuality::Good)
        })
        .count();
    if good_or_top >= 4 && top_roll_count >= 1 && !jewellery_archetype_clash {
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
    // Endgame Quivers without +Skills rarely sell for >1-2 ex unless they stack 4+ strong rolls
    // including at least 2 true Top rolls (e.g. T1/T2 Bow Dmg + Dual Flat + Attack Speed).
    if !is_leveling && slot.is_quiver && plus_skills < 1.0 {
        if good_or_top < 4 || top_roll_count < 2 {
            final_score = final_score.min(62);
        } else if top_roll_count < 4 {
            final_score = final_score.min(82);
        }
    }
    // Endgame Amulets without +Skills (and fewer than 4 true Top rolls) cap at Rank A (82/100)
    // so solid non-chase rolls don't inflate into Rank S (90-100).
    if !is_leveling && slot.is_amulet && plus_skills < 1.0 && top_roll_count < 4 {
        final_score = final_score.min(82);
    }
    // Endgame Sceptres without +Minion Skills and without high Spirit (>=165) cap at Rank B (62).
    if !is_leveling
        && slot.is_sceptre
        && plus_skills < 1.0
        && item.spirit.unwrap_or(100) < 165
    {
        final_score = final_score.min(62);
    }
    // Endgame Caster Staves & Wands without +Spell Skills rarely sell above 1 ex even with Extra Dmg + Cast Speed.
    if !is_leveling
        && matches!(slot.poe2db_slot, Some("staff") | Some("wand"))
        && plus_skills < 1.0
    {
        final_score = final_score.min(60);
    }
    // Finished (0P/0S) endgame Focuses without +Spell Skills and with low ES (<240) rarely sell above 1 ex.
    if !is_leveling
        && slot.poe2db_slot == Some("focus")
        && explicitly_full_slots
        && plus_skills < 1.0
        && es < 240
    {
        let focus_offense_carry = item
            .mods
            .iter()
            .filter(|m| {
                let l = m.text.to_lowercase();
                l.contains("spell damage")
                    || l.contains("урона от чар")
                    || l.contains("cast speed")
                    || l.contains("скорости сотворения")
                    || ((l.contains("critical") || l.contains("критическ"))
                        && (l.contains("spell") || l.contains("чар")))
            })
            .count();
        if es < 200 && focus_offense_carry < 2 {
            final_score = final_score.min(46);
        } else {
            final_score = final_score.min(56);
        }
    }
    // Attack weapons whose base DPS fell into the Penalty bucket and have 0 open Prefixes cannot be salvaged -> TRASH.
    if !is_leveling && weapon_dps_bricked && item.open_prefixes == Some(0) {
        final_score = final_score.min(44);
    }
    // Non-ES Helmet with 0 Life, 0 open Prefixes, and <50% total resists (e.g. AR/EV +2 Minion Helmet)
    // is a 1-2 ex budget base, not Rank A VALUABLE; cap at Rank B (62).
    if !is_leveling
        && slot.poe2db_slot == Some("helmet")
        && !slot.has_base_es
        && max_life < 10.0
        && total_res < 50.0
        && item.open_prefixes == Some(0)
    {
        final_score = final_score.min(62);
    }
    if shield_low_def {
        final_score = final_score.min(if item.open_prefixes == Some(0) { 62 } else { 74 });
    }
    // Endgame Boots with low Movement Speed (<20%, e.g. T5 15% MS) and 0 open Prefixes
    // are 1-exalt filler even with T1 Life + Resists; cap at Rank B (56).
    if !is_leveling
        && slot.is_boots
        && (10.0..20.0).contains(&move_speed)
        && item.open_prefixes == Some(0)
    {
        final_score = final_score.min(56);
    }
    // Non-chase endgame armour (Life + dual resists without 3rd resist / Spirit / +Skills / massive defence)
    // caps at Rank A (78/100) instead of inflating to Rank S (90+) when 1 ex copies flood Trade.
    let max_spirit_roll: f64 = item
        .mods
        .iter()
        .filter(|m| {
            let l = m.text.to_lowercase();
            (l.contains("to spirit") || l.contains("к духу")) && !l.contains('%')
        })
        .filter_map(|m| m.values.first().copied())
        .fold(item.spirit.unwrap_or(0) as f64, f64::max);
    // Require >= 25 Spirit so a Solar Amulet's +10..15 implicit never counts as a rolled Spirit prefix.
    let has_spirit_roll = max_spirit_roll >= 25.0;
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
    // Even with a Spirit prefix, a Body Armour with low base defences (<1100 AR/EV, <400 ES)
    // and <75% total resists should not reach golden Rank S (85+); cap at Rank A (80).
    // If defences are very low (<750 AR/EV, <350 ES), 0 open Prefixes, <65% resists, and Spirit <45
    // (e.g. 211 ES robe with T6 +39 Spirit), cap at Rank B (60) since Trade floods at 1 ex.
    if !is_leveling
        && slot.is_body
        && item.open_prefixes == Some(0)
        && total_res < 65.0
        && max_spirit_roll < 45.0
        && ar < 750
        && ev < 750
        && es < 350
    {
        final_score = final_score.min(60);
    } else if !is_leveling
        && slot.is_body
        && has_spirit_roll
        && total_res < 75.0
        && ar < 1100
        && ev < 1100
        && es < 400
    {
        final_score = final_score.min(80);
    }
    // Rings with mixed Cast + Attack mods and modest resistances (<65%):
    // - Finished (0P/0S) 0-Life mixed rings where neither archetype alone has >= 3 strong mods -> TRASH (<= 46).
    // - Otherwise cap at Rank A (78) so mismatched hybrid rings don't hit 100/100 Rank S.
    if jewellery_archetype_clash && slot.is_ring && total_res < 65.0 {
        if explicitly_full_slots && max_life < 10.0 && best_archetype_strong < 3 {
            final_score = final_score.min(46);
        } else {
            final_score = final_score.min(78);
        }
    }
    // Endgame 0-Life / 0-ES / 0-Mana Rings without multi-Top flat damage stacking cap at Rank A (82)
    // so solid ~15-20 ex resist/rarity rings don't show golden Rank S (89-93).
    // Require T3+ Mana (>=125) or strong ES (>=40) so a T7 +67 Mana roll never bypasses this cap.
    let has_ring_mana_or_es = item.mods.iter().any(|m| {
        let l = m.text.to_lowercase();
        let v = m.values.first().copied().unwrap_or(0.0);
        ((l.contains("maximum mana") || l.contains("максимуму маны")) && v >= 125.0)
            || ((l.contains("energy shield") || l.contains("энергетического щита")) && v >= 40.0)
    });
    let ring_chaos_res: f64 = item
        .mods
        .iter()
        .filter(|m| {
            let l = m.text.to_lowercase();
            (l.contains("chaos") || l.contains("хаосу"))
                && (l.contains("resistance") || l.contains("сопротивлению"))
        })
        .filter_map(|m| m.values.first().copied())
        .sum();
    let ring_flat_atk_mods: usize = item
        .mods
        .iter()
        .filter(|m| {
            let l = m.text.to_lowercase();
            (l.contains("adds ") || l.contains("добавляет "))
                && (l.contains("to attacks") || l.contains("к атакам"))
        })
        .count();
    if !is_leveling
        && slot.is_ring
        && explicitly_full_slots
        && max_life < 40.0
        && total_res < 50.0
        && ring_chaos_res < 15.0
        && ring_flat_atk_mods < 2
    {
        // Finished 0P/0S Rings with <40 HP, single/low resist (<50%), no Chaos Res, and <2 flat attack dmg
        // flood Trade at 1-2 ex (3,800-10,000 lots) even with Dex/Str/Mana/Rarity/Cast Speed -> Rank B (62).
        final_score = final_score.min(62);
    } else if !is_leveling
        && slot.is_ring
        && max_life < 10.0
        && !has_ring_mana_or_es
        && top_roll_count < 3
    {
        final_score = final_score.min(82);
    }
    // Finished (0P/0S) endgame Amulets with 0 +Skills, 0 Spirit, 0 Life, and <15% Resists
    // rarely sell above 1 ex even with Cast Speed + Mana Regen + %ES; cap at Rank B (58).
    // Even WITH Spirit, a 0-Skill / <40 HP / <20% Res finished Amulet trades around 2-5 ex -> cap at 68.
    if !is_leveling && slot.is_amulet && explicitly_full_slots && plus_skills < 1.0 {
        if !has_spirit_roll && max_life < 10.0 && total_res < 15.0 {
            final_score = final_score.min(58);
        } else if max_life < 40.0 && total_res < 20.0 {
            final_score = final_score.min(68);
        }
    }
    // Finished (0P/0S) non-ES Helmets with <110 HP, <80% total resists, and no chase suffix
    // (Chaos Res, Crit, Rarity, +Skills, or Armour-to-Elemental) flood Trade at 1 ex -> cap at Rank B (64).
    let has_helmet_chase = item.mods.iter().any(|m| {
        let l = m.text.to_lowercase();
        l.contains("chaos resistance")
            || l.contains("сопротивлению хаосу")
            || l.contains("critical")
            || l.contains("критическ")
            || l.contains("rarity of items")
            || l.contains("редкости найденных")
            || l.contains("applies to elemental")
            || l.contains("применяется к получаемому урону от стихий")
    });
    if !is_leveling
        && slot.poe2db_slot == Some("helmet")
        && !slot.has_base_es
        && explicitly_full_slots
        && plus_skills < 1.0
        && !has_helmet_chase
        && max_life < 110.0
        && total_res < 80.0
    {
        final_score = final_score.min(64);
    }
    // Single-resist endgame armour (<45% total res) without a genuine chase roll (Attack Speed,
    // high Crit >=22%, high IIR >=22%, Chaos Res >=18%, flat Gloves dmg, Spirit, +Skills, or high defence)
    // caps at Rank B (60/100) so 1-exalt helmets/gloves don't jump into VALUABLE (68).
    let total_iir: f64 = item
        .mods
        .iter()
        .filter(|m| {
            let l = m.text.to_lowercase();
            l.contains("rarity of items") || l.contains("редкости найденных")
        })
        .filter_map(|m| m.values.first().copied())
        .sum();
    let has_armour_chase_suffix = total_iir >= 22.0
        || item.mods.iter().any(|m| {
            let l = m.text.to_lowercase();
            let v = m.values.first().copied().unwrap_or(0.0);
            l.contains("attack speed")
                || l.contains("скорости атаки")
                || ((l.contains("critical") || l.contains("критическ")) && v >= 22.0)
                || (slot.is_gloves && (l.contains("adds ") || l.contains("добавляет ")))
                || ((l.contains("chaos resistance") || l.contains("сопротивлению хаосу")) && v >= 18.0)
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
    // OR on strong compatible 2-mod Magic Jewels (Regal Orb candidates),
    // OR on genuinely elite ilvl 78+ Magic crafting bases (Tier-S anchor or clean T1/T2 synergy).
    let magic_jewel_regal = slot.is_jewel
        && item.rarity == ItemRarity::Magic
        && !item.corrupted
        && !jewel_archetype_clash
        && strong_jewel_mods >= 2
        && final_score >= 46;
    let magic_craft_base = is_elite_magic_craft_base(item, slot, &breakdown);
    let magic_has_open_slot = item.rarity == ItemRarity::Magic && magic_item_has_open_slot(item);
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
    let eff_strong_rolls =
        strong_explicit_rolls + usize::from(armour_def_strong && dead_explicit_mods == 0 && open_p + open_s >= 2);
    let early_clean_rare_bar: u8 = if open_p + open_s >= 3 && dead_explicit_mods == 0 && ilvl >= 75 {
        40
    } else {
        48
    };
    let worth_crafting = magic_jewel_regal
        || magic_craft_base
        || (has_open
            && item.rarity == ItemRarity::Rare
            && ilvl >= 70
            && final_score >= early_clean_rare_bar
            && eff_strong_rolls >= 2
            && !body_prefixes_bricked
            && !boots_no_ms_bricked
            && !caster_suffixes_bricked
            && !jewel_archetype_clash
            && (!slot.is_two_hand_attack || weapon_dps >= 280.0));

    // Small open-slot potential bump (+4) only when truly worth crafting so bricking into dead mods drops score.
    if worth_crafting && !is_leveling {
        final_score = (final_score.saturating_add(4)).min(100);
    }
    // Elite 1-2 mod Magic crafting bases have fewer mods by nature, so anchor them at Rank B (50) minimum
    // rather than showing "CRAFT | Rank D (32/100)".
    if magic_craft_base {
        final_score = final_score.max(50);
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
        } else if magic_craft_base {
            if magic_has_open_slot {
                (
                    "craft",
                    format!("Rank {grade} ({final_score}/100): elite ilvl {ilvl} Magic crafting base with a T1/T2 anchor mod. Use Orb of Augmentation, then Greater Essence or Regal."),
                    format!("Ранг {grade} ({final_score}/100): сильная синяя крафт-база ур. {ilvl} с якорным модом. Кинь Сферу усиления (Augment), затем Большую сущность или Сферу царей."),
                )
            } else {
                (
                    "craft",
                    format!("Rank {grade} ({final_score}/100): elite ilvl {ilvl} Magic crafting base with strong anchor roll(s). Upgrade with Greater Essence or Regal Orb."),
                    format!("Ранг {grade} ({final_score}/100): сильная синяя крафт-база ур. {ilvl} с якорным модом. Стоит улучшить Большой сущностью или Сферой царей."),
                )
            }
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

/// Returns `true` if a Magic item still has an open Prefix or Suffix slot for Orb of Augmentation.
pub(crate) fn magic_item_has_open_slot(item: &ParsedItem) -> bool {
    let mut has_prefix = false;
    let mut has_suffix = false;
    let mut explicit_count = 0usize;
    for m in &item.mods {
        if matches!(
            m.kind,
            ModKind::Explicit | ModKind::Fractured | ModKind::Desecrated
        ) {
            explicit_count += 1;
            match m.affix_type {
                Some(crate::parser::AffixType::Prefix) => has_prefix = true,
                Some(crate::parser::AffixType::Suffix) => has_suffix = true,
                None => {}
            }
        }
    }
    if has_prefix || has_suffix {
        !(has_prefix && has_suffix)
    } else {
        explicit_count == 1
    }
}

/// Returns `true` ONLY when a non-Jewel Magic item is a genuinely strong endgame
/// crafting base (ilvl 78+) worth spending Orb of Augmentation / Greater Essence / Regal on.
/// Prevents false-positive craft recommendations on ordinary blue drops.
pub(crate) fn is_elite_magic_craft_base(
    item: &ParsedItem,
    slot: SlotContext,
    breakdown: &[ScoreFactor],
) -> bool {
    if item.rarity != ItemRarity::Magic || item.corrupted || slot.is_jewel {
        return false;
    }
    let ilvl = item.item_level.unwrap_or(0);
    if ilvl < 78 {
        return false;
    }

    let explicit_mod_texts: Vec<&str> = item
        .mods
        .iter()
        .filter(|m| {
            matches!(
                m.kind,
                ModKind::Explicit | ModKind::Fractured | ModKind::Desecrated
            )
        })
        .map(|m| m.text.as_str())
        .collect();
    let explicit_mod_count = explicit_mod_texts.len();
    if explicit_mod_count == 0 {
        return false;
    }
    // Match explicit factors even on plain Ctrl+C copies where `affix_kind` is None.
    let explicit_factors: Vec<&ScoreFactor> = breakdown
        .iter()
        .filter(|f| {
            f.affix_kind.as_deref() != Some("implicit")
                && !f.label.starts_with("Base ilvl")
                && explicit_mod_texts.contains(&f.label.as_str())
        })
        .collect();

    // Tier 1 (Chase Anchor): high-demand anchor mods that make an ilvl 78+ blue base worth crafting
    // even if the 2nd mod is mediocre.
    for m in &item.mods {
        if !matches!(
            m.kind,
            ModKind::Explicit | ModKind::Fractured | ModKind::Desecrated
        ) {
            continue;
        }
        let low = m.text.to_lowercase();
        let val = m.values.first().copied().unwrap_or(0.0);

        // Boots: T1/T2 30%+ Movement Speed
        if slot.is_boots
            && (low.contains("movement speed") || low.contains("скорости передвижения"))
            && val >= 30.0
        {
            return true;
        }
        // High +Level to Skills (slot-aware breakpoints)
        let is_plus_skill = low.contains("to level of all")
            || low.contains("к уровню всех")
            || low.contains("к уровню умений");
        if is_plus_skill {
            let needed = if slot.poe2db_slot == Some("staff") || slot.is_two_hand_attack {
                5.0
            } else if slot.poe2db_slot == Some("focus") {
                2.0
            } else if slot.is_caster || slot.is_weapon {
                4.0
            } else {
                2.0
            };
            if val >= needed && m.tier.is_none_or(|t| t <= 2) {
                return true;
            }
        }
        // T1 Spirit on Amulet/Body Armour (>= 45) or T1/T2 % Spirit on Sceptre (>= 50%)
        if (slot.is_amulet || slot.is_body)
            && (low.contains("to spirit") || low.contains("к духу"))
            && !low.contains('%')
            && val >= 45.0
        {
            return true;
        }
        if slot.is_sceptre
            && (low.contains("increased spirit") || low.contains("увеличение духа"))
            && val >= 50.0
            && m.tier.is_none_or(|t| t <= 2)
        {
            return true;
        }
        // Attack Weapons: T1 % Physical Damage (>= 140%) or +2 Additional Arrows
        if slot.is_attack_weapon
            && (low.contains("increased physical damage")
                || low.contains("увеличение физического урона"))
            && val >= 140.0
            && m.tier.is_none_or(|t| t == 1)
        {
            return true;
        }
        if (slot.is_attack_weapon || slot.is_quiver)
            && (low.contains("additional arrow")
                || low.contains("дополнительных стрел")
                || low.contains("дополнительные стрел"))
            && val >= 2.0
        {
            return true;
        }
        // T1 Chaos Resistance (>= 24%) on ilvl 81+ Armour/Jewellery: worth a cheap Greater Essence craft
        if ilvl >= 81
            && (slot.is_armour_slot || slot.is_ring || slot.is_amulet || slot.is_belt)
            && (low.contains("chaos resistance") || low.contains("сопротивлению хаосу"))
            && val >= 24.0
            && m.tier.is_none_or(|t| t == 1)
        {
            return true;
        }
    }

    let is_local_armour_def_mod = |label: &str| -> bool {
        let low = label.to_lowercase();
        slot.is_armour_slot
            && (low.contains("armour")
                || low.contains("evasion")
                || low.contains("energy shield")
                || low.contains("брон")
                || low.contains("уклонен")
                || low.contains("энергетическ"))
    };

    // Tier 2 (Clean 2-mod Synergy): both explicit mods are Good/Top (or T1/T2 local armour defence prefix
    // paired with a T1/T2 Good/Top suffix on ilvl 80+ armour), zero weak/dead mods, and >= 1 is T1/T2 Top/Good.
    let strong_count = explicit_factors
        .iter()
        .filter(|f| matches!(f.quality, RollQuality::Top | RollQuality::Good) && f.points >= 10)
        .count();
    let has_t1_t2_top = explicit_factors
        .iter()
        .any(|f| f.quality == RollQuality::Top && f.points >= 14 && f.tier.is_none_or(|t| t <= 2));
    let has_t1_t2_local_def = slot.is_armour_slot
        && !slot.is_boots
        && explicit_factors
            .iter()
            .any(|f| is_local_armour_def_mod(&f.label) && f.tier.is_some_and(|t| t <= 2));
    let has_dead_mod = explicit_factors.iter().any(|f| {
        if !matches!(f.quality, RollQuality::Weak | RollQuality::Penalty) {
            return false;
        }
        // Do not penalize T1-T3 hybrid Defence+Life or T1-T2 pure local Defence prefixes on Magic armour
        // (they score 0/2 individually because total AR/EV/ES is scored separately).
        let is_good_hybrid_def = f.is_hybrid && f.tier.is_some_and(|t| t <= 3);
        let is_good_local_def = is_local_armour_def_mod(&f.label) && f.tier.is_some_and(|t| t <= 2);
        !(is_good_hybrid_def || is_good_local_def)
    });
    if explicit_mod_count >= 2 && strong_count >= 2 && has_t1_t2_top && !has_dead_mod {
        return true;
    }
    if ilvl >= 80
        && explicit_mod_count >= 2
        && has_t1_t2_local_def
        && strong_count >= 1
        && !has_dead_mod
        && explicit_factors
            .iter()
            .any(|f| matches!(f.quality, RollQuality::Top | RollQuality::Good) && f.tier.is_some_and(|t| t <= 2))
    {
        return true;
    }

    // Tier 3 (Clean 1-mod T1 Top ilvl 80+): open 2nd magic slot for a cheap Orb of Augmentation.
    let has_t1_top = explicit_factors
        .iter()
        .any(|f| f.quality == RollQuality::Top && f.points >= 14 && f.tier == Some(1));
    ilvl >= 80 && magic_item_has_open_slot(item) && has_t1_top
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
