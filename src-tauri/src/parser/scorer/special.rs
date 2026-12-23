use super::{grade_from_score, LocalScoreReport, RollQuality, ScoreFactor};
use crate::parser::ParsedItem;

/// Evaluates Flasks and Charms by utility rolls rather than equipment thresholds.
pub(crate) fn score_flask_or_charm(item: &ParsedItem) -> LocalScoreReport {
    let mut score: i32 = 35;
    let mut breakdown: Vec<ScoreFactor> = Vec::new();

    for m in &item.mods {
        let low = m.text.to_lowercase();
        let val = m.values.first().copied().unwrap_or(0.0);

        let (pts, quality) = if low.contains("instant")
            || low.contains("мгновенно")
            || low.contains("charges gained")
            || low.contains("получаемых зарядов")
            || low.contains("charges per second")
            || low.contains("заряда в секунду")
            || low.contains("reduced charges used")
            || low.contains("снижение расхода зарядов")
            || low.contains("уменьшение количества используемых зарядов")
        {
            (22, RollQuality::Top)
        } else if low.contains("increased amount recovered")
            || low.contains("увеличение объёма восстановления")
            || low.contains("увеличение объема восстановления")
            || low.contains("recovery rate")
            || low.contains("скорости восстановления")
            || low.contains("duration")
            || low.contains("длительности")
            || low.contains("maximum charges")
            || low.contains("максимума зарядов")
        {
            if val >= 35.0 {
                (18, RollQuality::Good)
            } else {
                (11, RollQuality::Mid)
            }
        } else {
            (4, RollQuality::Weak)
        };

        score += pts as i32;
        let (min_value, max_value) = super::mods::parse_roll_range_bounds(m.roll_range.as_deref());
        breakdown.push(ScoreFactor {
            label: m.text.clone(),
            points: pts,
            quality,
            tier: m.tier,
            affix_kind: super::mod_affix_kind(m),
            is_hybrid: m.is_hybrid,
            roll_pct: m.roll_pct,
            min_value,
            max_value,
            tier_bands: Vec::new(),
            is_avg_bounds: false,
        });
    }

    let final_score = score.clamp(0, 100) as u8;
    let grade = match final_score {
        80..=100 => "S",
        65..=79 => "A",
        48..=64 => "B",
        30..=47 => "C",
        _ => "D",
    }
    .to_string();

    let (action, summary_en, summary_ru) = if final_score >= 65 {
        (
            "keep",
            format!("Rank {grade} ({final_score}/100): strong flask/charm utility rolls."),
            format!("Ранг {grade} ({final_score}/100): сильные свойства флакона/оберега."),
        )
    } else if final_score >= 45 {
        (
            "keep",
            format!("Rank {grade} ({final_score}/100): usable utility flask/charm."),
            format!("Ранг {grade} ({final_score}/100): рабочий флакон/оберег."),
        )
    } else {
        (
            "trash",
            format!("Rank {grade} ({final_score}/100): weak flask/charm rolls."),
            format!("Ранг {grade} ({final_score}/100): слабые моды, подходит для замены или переролла."),
        )
    };

    LocalScoreReport {
        score: final_score,
        grade,
        breakdown,
        highlights: vec![],
        key_mods: vec![],
        suggested_action: action,
        summary_en,
        summary_ru,
        craft_en: None,
        craft_ru: None,
    }
}

/// Evaluates Trial of the Sekhemas Relics (Honour Resistance, Max Honour, Boss Damage, Merchant Choices, Speed).
pub(crate) fn score_relic(item: &ParsedItem) -> LocalScoreReport {
    let mut score: i32 = 25;
    let mut breakdown: Vec<ScoreFactor> = Vec::new();
    let mut highlights: Vec<String> = Vec::new();

    for m in &item.mods {
        let low = m.text.to_lowercase();
        let val = m.values.first().copied().unwrap_or(0.0);

        let (pts, quality) = if low.contains("honour resistance")
            || (low.contains("сопротивлен") && low.contains("чести"))
        {
            highlights.push(format!("+{val:.0}% Honour Res"));
            if val >= 25.0 {
                (30, RollQuality::Top)
            } else {
                (20, RollQuality::Good)
            }
        } else if low.contains("maximum honour")
            || (low.contains("максимум") && low.contains("чести"))
        {
            if val >= 25.0 {
                (24, RollQuality::Top)
            } else {
                (16, RollQuality::Good)
            }
        } else if low.contains("merchant") && (low.contains("choice") || low.contains("additional"))
            || low.contains("торговц") && low.contains("выбор")
            || low.contains("bosses take")
            || (low.contains("босс") && low.contains("урон"))
            || low.contains("movement speed")
            || low.contains("скорости передвижения")
        {
            (22, RollQuality::Top)
        } else if low.contains("defences")
            || low.contains("защит")
            || low.contains("sacred water")
            || low.contains("священной воды")
            || low.contains("restore") && low.contains("honour")
            || low.contains("восстанавлива") && low.contains("чест")
            || low.contains("trap") && low.contains("damage")
            || low.contains("ловуш") && low.contains("урон")
        {
            (14, RollQuality::Good)
        } else {
            (4, RollQuality::Weak)
        };

        score += pts as i32;
        let (min_value, max_value) = super::mods::parse_roll_range_bounds(m.roll_range.as_deref());
        breakdown.push(ScoreFactor {
            label: m.text.clone(),
            points: pts,
            quality,
            tier: m.tier,
            affix_kind: super::mod_affix_kind(m),
            is_hybrid: m.is_hybrid,
            roll_pct: m.roll_pct,
            min_value,
            max_value,
            tier_bands: Vec::new(),
            is_avg_bounds: false,
        });
    }

    breakdown.sort_by_key(|a| std::cmp::Reverse(a.points));
    let final_score = score.clamp(0, 100) as u8;
    let grade = grade_from_score(final_score);

    let (action, summary_en, summary_ru) = if final_score >= 68 {
        (
            "sell",
            format!("Rank {grade} ({final_score}/100): high-demand Sekhema Relic (Honour/Boss/Merchant rolls)."),
            format!("Ранг {grade} ({final_score}/100): сильная реликвия Испытания Сехем, стоит оставить или продать."),
        )
    } else if final_score >= 48 {
        (
            "keep",
            format!("Rank {grade} ({final_score}/100): useful Trial of the Sekhemas Relic."),
            format!("Ранг {grade} ({final_score}/100): рабочая реликвия для прохождения Испытания Сехем."),
        )
    } else {
        (
            "trash",
            format!("Rank {grade} ({final_score}/100): low-impact Relic rolls, reforge 3-to-1."),
            format!("Ранг {grade} ({final_score}/100): слабые моды реликвии, подходит для перековки 3-в-1."),
        )
    };

    LocalScoreReport {
        score: final_score,
        grade,
        breakdown,
        highlights,
        key_mods: vec![],
        suggested_action: action,
        summary_en,
        summary_ru,
        craft_en: None,
        craft_ru: None,
    }
}

/// Evaluates Precursor Tablets (Quantity, Rarity, Pack Size, Experience, Extra Mechanics),
/// including Normal (white) bases and `N uses remaining` header chips.
pub(crate) fn score_tablet(item: &ParsedItem) -> LocalScoreReport {
    let mut score: i32 = 30;
    let mut breakdown: Vec<ScoreFactor> = Vec::new();
    let mut highlights: Vec<String> = Vec::new();
    let mut explicit_mod_count: usize = 0;

    // Detect "N uses remaining" / "Осталось использований: N" from raw text or mods
    for line in item.raw_text.lines() {
        let low = line.to_lowercase();
        if low.contains("uses remaining") || low.contains("осталось использован") {
            let num: Option<u32> = line
                .split_whitespace()
                .find_map(|tok| tok.trim_matches(|c: char| !c.is_ascii_digit()).parse().ok());
            if let Some(n) = num {
                highlights.push(format!("Uses {n}"));
                break;
            }
        }
    }

    if item.rarity == crate::parser::ItemRarity::Normal {
        let name_low = item.name.to_lowercase();
        let is_premium_tablet = name_low.contains("ritual")
            || name_low.contains("ритуал")
            || name_low.contains("breach")
            || name_low.contains("разлом")
            || name_low.contains("delirium")
            || name_low.contains("делириум")
            || name_low.contains("overseer")
            || name_low.contains("надзирател");
        let (final_score, action, summary_en, summary_ru) = if is_premium_tablet {
            (
                52u8,
                "craft",
                "Normal high-demand Tablet base: roll with Transmute + Augment (or Alchemy) before running, or sell base on Trade.".to_string(),
                "Белая востребованная скрижаль: прокиньте Сферу превращения + усиления (или Алхимию) перед запуском, либо проверьте цену базы на Trade.".to_string(),
            )
        } else {
            (
                36u8,
                "keep",
                "Normal Tablet base: roll with Transmute + Augment (or Alchemy) before slotting into maps.".to_string(),
                "Белая скрижаль: добавьте моды Сферой превращения + усиления (или Алхимией) перед запуском карт.".to_string(),
            )
        };
        let grade = grade_from_score(final_score);
        return LocalScoreReport {
            score: final_score,
            grade,
            breakdown,
            highlights,
            key_mods: vec![],
            suggested_action: action,
            summary_en,
            summary_ru,
            craft_en: Some("A|Transmute + Augment (or Alchemy) to roll Quant/Rarity/Rare Monsters".to_string()),
            craft_ru: Some("A|Превращение + Усиление (или Алхимия), чтобы поймать Редкость/Количество/Редких монстров".to_string()),
        };
    }

    for m in &item.mods {
        let low = m.text.to_lowercase();
        if low.contains("uses remaining") || low.contains("осталось использован") {
            continue;
        }
        let is_fixed_tablet_line = m.kind == crate::parser::ModKind::Implicit
            || low.starts_with("adds ")
            || low.starts_with("добавляет ")
            || low.contains("maps in range")
            || low.contains("карт в радиусе");
        if is_fixed_tablet_line {
            breakdown.push(ScoreFactor {
                label: m.text.clone(),
                points: 0,
                quality: RollQuality::Weak,
                tier: None,
                affix_kind: Some("implicit".to_string()),
                is_hybrid: false,
                roll_pct: None,
                min_value: None,
                max_value: None,
                tier_bands: Vec::new(),
                is_avg_bounds: false,
            });
            continue;
        }
        explicit_mod_count += 1;
        let val = m.values.first().copied().unwrap_or(0.0);

        let (pts, quality) = if low.contains("quantity of items")
            || low.contains("количества найденных")
            || low.contains("количество предметов")
        {
            highlights.push(format!("+{val:.0}% Quant"));
            (28, RollQuality::Top)
        } else if low.contains("rarity of items") || low.contains("редкости найденных") {
            highlights.push(format!("+{val:.0}% Rarity"));
            (20, RollQuality::Top)
        } else if low.contains("rare monsters")
            || low.contains("редких монстров")
            || low.contains("pack size")
            || low.contains("размер групп")
            || low.contains("additional breach")
            || low.contains("дополнительный разлом")
            || low.contains("experience")
            || low.contains("опыта")
        {
            (18, RollQuality::Good)
        } else if low.contains("magic monsters")
            || low.contains("волшебных монстров")
            || low.contains("shrine")
            || low.contains("алтар")
            || low.contains("strongbox")
            || low.contains("ларц")
            || low.contains("waystone")
            || low.contains("путевых")
        {
            (12, RollQuality::Mid)
        } else {
            (4, RollQuality::Weak)
        };

        score += pts as i32;
        let (min_value, max_value) = super::mods::parse_roll_range_bounds(m.roll_range.as_deref());
        breakdown.push(ScoreFactor {
            label: m.text.clone(),
            points: pts,
            quality,
            tier: m.tier,
            affix_kind: super::mod_affix_kind(m),
            is_hybrid: m.is_hybrid,
            roll_pct: m.roll_pct,
            min_value,
            max_value,
            tier_bands: Vec::new(),
            is_avg_bounds: false,
        });
    }

    breakdown.sort_by_key(|a| std::cmp::Reverse(a.points));
    let final_score = score.clamp(0, 100) as u8;
    let grade = grade_from_score(final_score);

    let (craft_en, craft_ru) = if item.rarity == crate::parser::ItemRarity::Magic && explicit_mod_count < 2 {
        (
            Some("A|Use Orb of Augmentation to add a 2nd mod (free upgrade)".to_string()),
            Some("A|Киньте Сферу усиления (Augmentation), чтобы добавить 2-й мод".to_string()),
        )
    } else {
        (None, None)
    };

    let (action, summary_en, summary_ru) = if final_score >= 68 {
        (
            "sell",
            format!("Rank {grade} ({final_score}/100): strong Precursor Tablet (Quant/Rarity/Pack Size)."),
            format!("Ранг {grade} ({final_score}/100): сильная скрижаль, выгодна для фарма или продажи."),
        )
    } else if final_score >= 48 {
        (
            "keep",
            format!("Rank {grade} ({final_score}/100): usable Precursor Tablet for endgame map juicing."),
            format!("Ранг {grade} ({final_score}/100): рабочая скрижаль для усиления эндгейм-карт."),
        )
    } else {
        (
            "trash",
            format!("Rank {grade} ({final_score}/100): low-value Tablet rolls, reforge 3-to-1."),
            format!("Ранг {grade} ({final_score}/100): слабые моды скрижали, подходит для перековки 3-в-1."),
        )
    };

    LocalScoreReport {
        score: final_score,
        grade,
        breakdown,
        highlights,
        key_mods: vec![],
        suggested_action: action,
        summary_en,
        summary_ru,
        craft_en,
        craft_ru,
    }
}

/// Extracts a signed/unsigned integer from a Waystone header line like `Item Rarity: +25% (augmented)`.
fn extract_header_number(line: &str) -> Option<i32> {
    let after_colon = line.split(':').nth(1)?;
    let mut digits = String::new();
    for ch in after_colon.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            break;
        }
    }
    digits.parse::<i32>().ok()
}

/// Evaluates Waystones by balancing header loot bonuses (Rarity/Pack/Maps/Revives) against rippy mods.
pub(crate) fn score_waystone(item: &ParsedItem) -> LocalScoreReport {
    let mut raw_score: i32 = 60;
    let mut breakdown: Vec<ScoreFactor> = Vec::new();
    let mut highlights: Vec<String> = Vec::new();
    let mut danger_count: u8 = 0;
    let mut counted_monster_crit = false;

    if item.rarity == crate::parser::ItemRarity::Normal {
        return LocalScoreReport {
            score: 50,
            grade: "B".to_string(),
            breakdown,
            highlights,
            key_mods: vec![],
            suggested_action: "craft",
            summary_en: "Normal Waystone: upgrade with Orb of Alchemy (or Transmute + Augment + Regal) for loot and sustain.".to_string(),
            summary_ru: "Белый путевой камень: улучшите Сферой алхимии (или Превращение + Усиление + Царей) для бонуса к луту и выпадению камней.".to_string(),
            craft_en: Some("A|Use Orb of Alchemy (or Transmute + Augment + Regal) before running".to_string()),
            craft_ru: Some("A|Улучшите Сферой алхимии (или Превращение + Усиление + Царей) перед запуском".to_string()),
        };
    }

    // 1. Parse header juice metrics from raw clipboard text (PoE 2 puts Rarity/Pack/Maps/Revives above mods)
    for line in item.raw_text.lines() {
        let low = line.to_lowercase();
        if low.starts_with("item rarity:") || low.starts_with("редкость предметов:") {
            if let Some(v) = extract_header_number(line) {
                if v > 0 {
                    highlights.push(format!("Rarity +{v}%"));
                    raw_score += if v >= 80 { 14 } else if v >= 35 { 8 } else { 4 };
                }
            }
        } else if low.starts_with("pack size:")
            || low.starts_with("monster pack size:")
            || low.starts_with("размер групп")
        {
            if let Some(v) = extract_header_number(line) {
                if v > 0 {
                    highlights.push(format!("Pack +{v}%"));
                    raw_score += if v >= 20 { 10 } else if v >= 7 { 5 } else { 2 };
                }
            }
        } else if low.starts_with("waystone drop chance:")
            || low.starts_with("шанс выпадения путев")
        {
            if let Some(v) = extract_header_number(line) {
                if v > 0 {
                    highlights.push(format!("Waystones +{v}%"));
                    raw_score += if v >= 150 { 12 } else if v >= 60 { 6 } else { 3 };
                }
            }
        } else if low.starts_with("monster rarity:") || low.starts_with("редкость монстров:") {
            if let Some(v) = extract_header_number(line) {
                if v >= 15 {
                    raw_score += if v >= 40 { 6 } else { 3 };
                }
            }
        } else if low.starts_with("revives available:") || low.starts_with("доступно возрождений:")
        {
            if let Some(v) = extract_header_number(line) {
                highlights.push(format!("Revives {v}"));
                if v == 0 {
                    raw_score -= 10;
                }
            }
        }
    }

    for m in &item.mods {
        let low = m.text.to_lowercase();
        let val = m.values.first().copied().unwrap_or(0.0);

        let abs_val = val.abs();
        let (pts, quality) = if (low.contains("maximum") && low.contains("resistance"))
            || (low.contains("максим") && low.contains("сопротивлен"))
        {
            if abs_val >= 8.0 {
                danger_count += 1;
                (-24, RollQuality::Penalty)
            } else if abs_val >= 5.0 {
                danger_count += 1;
                (-18, RollQuality::Penalty)
            } else {
                // Mild -3%..-4% max res on low-tier maps is caution, not instant-skip danger
                (-12, RollQuality::Mid)
            }
        } else if low.contains("penetrate")
            || low.contains("пробивают")
            || low.contains("elemental weakness")
            || low.contains("уязвимость к стихиям")
        {
            danger_count += 1;
            (-22, RollQuality::Penalty)
        } else if low.contains("less recovery")
            || low.contains("cannot leech")
            || low.contains("no regeneration")
            || low.contains("меньше восстановления")
            || low.contains("не могут похищать")
        {
            danger_count += 1;
            if abs_val >= 40.0 || abs_val == 0.0 {
                (-20, RollQuality::Penalty)
            } else {
                (-14, RollQuality::Penalty)
            }
        } else if low.contains("reduced extra damage from critical")
            || low.contains("уменьшение дополнительного критического урона")
        {
            // Defensive monster mod (annoying for crit builds, not lethal)
            (-6, RollQuality::Mid)
        } else if (low.contains("extra") && (low.contains("damage") || low.contains("chaos")))
            || (low.contains("дополнительного") && low.contains("урон"))
        {
            let is_chaos = low.contains("chaos") || low.contains("хаос");
            if abs_val >= 25.0 || (is_chaos && abs_val >= 15.0) {
                danger_count += 1;
                (-16, RollQuality::Penalty)
            } else if abs_val >= 15.0 || is_chaos {
                if abs_val >= 20.0 || is_chaos {
                    danger_count += 1;
                }
                (-10, RollQuality::Penalty)
            } else {
                // Small 5-14% extra elemental damage on low/mid tier Waystones
                (-5, RollQuality::Mid)
            }
        } else if low.contains("critical") && (low.contains("monster") || low.contains("монстр")) {
            // PoE 2 spawns Monster Crit Chance + Crit Damage Bonus as a single hybrid suffix (2 lines).
            // Count it as ONE dangerous mod instead of double-penalizing -28.
            if !counted_monster_crit {
                counted_monster_crit = true;
                danger_count += 1;
                (-16, RollQuality::Penalty)
            } else {
                (0, RollQuality::Mid)
            }
        } else if low.contains("temporal chains")
            || low.contains("путы времени")
            || low.contains("burning ground")
            || low.contains("ignited ground")
            || low.contains("горящая земля")
            || low.contains("подожжённ")
            || low.contains("подожженн")
            || low.contains("chilled ground")
            || low.contains("охлаждённая земля")
            || low.contains("shocked ground")
            || low.contains("наэлектризованная земля")
            || low.contains("заряженной земли")
        {
            danger_count += 1;
            (-14, RollQuality::Penalty)
        } else if low.contains("reduced flask charges")
            || low.contains("less cooldown recovery")
            || low.contains("меньше скорости восстановления перезарядки")
            || low.contains("уменьшение получаемых зарядов флаконов")
            || (low.contains("extra maximum energy shield") && low.contains("monster"))
        {
            (-3, RollQuality::Mid)
        } else if low.contains("waystone drop") || low.contains("выпадения путевых") {
            let p = if val >= 150.0 { 18 } else { 11 };
            highlights.push(format!("Waystones +{val:.0}%"));
            (p, if p >= 16 { RollQuality::Top } else { RollQuality::Good })
        } else if low.contains("rarity of items") || low.contains("редкости найденных") {
            let p = if val >= 50.0 { 16 } else { 10 };
            highlights.push(format!("Rarity +{val:.0}%"));
            (p, if p >= 15 { RollQuality::Top } else { RollQuality::Good })
        } else if low.contains("quantity of items")
            || low.contains("количества найденных")
            || low.contains("rare monsters")
            || low.contains("редких монстров")
            || low.contains("pack size")
            || low.contains("размер групп")
        {
            (12, RollQuality::Good)
        } else {
            (0, RollQuality::Weak)
        };

        raw_score += pts as i32;
        // Every Waystone mod is always Tier 1 in PoE 2 — omit noisy `T1` badges.
        breakdown.push(ScoreFactor::plain(m.text.clone(), pts, quality, None));
    }

    breakdown.sort_by(|a, b| {
        let rank = |q: RollQuality| match q {
            RollQuality::Penalty => 0,
            RollQuality::Top => 1,
            RollQuality::Good => 2,
            RollQuality::Mid => 3,
            RollQuality::Weak => 4,
        };
        rank(a.quality)
            .cmp(&rank(b.quality))
            .then_with(|| b.points.abs().cmp(&a.points.abs()))
    });

    let final_score = raw_score.clamp(0, 100) as u8;
    let grade = grade_from_score(final_score);

    let (action, summary_en, summary_ru) = if danger_count >= 2 || final_score < 42 {
        (
            "trash",
            format!("Rippy Waystone ({danger_count} dangerous mods): high death risk, skip or reforge."),
            format!("Опасная карта (опасных модов: {danger_count}): высокий риск смерти, лучше пропустить."),
        )
    } else if danger_count == 1 {
        (
            "keep",
            "Runnable with caution (1 dangerous mod): check the red mod before entering.".to_string(),
            "Осторожно (1 опасный мод): проверь красную строку перед запуском.".to_string(),
        )
    } else if final_score >= 72 {
        (
            "sell",
            "Safe & juicy Waystone: no rippy mods, great loot bonuses.".to_string(),
            "Безопасная и сочная карта: опасных модов нет, хорошие бонусы лута.".to_string(),
        )
    } else {
        (
            "keep",
            "Safe Waystone: no rippy mods, good to run.".to_string(),
            "Безопасная карта: опасных модов нет, можно спокойно бежать.".to_string(),
        )
    };

    LocalScoreReport {
        score: final_score,
        grade,
        breakdown,
        highlights,
        key_mods: vec![],
        suggested_action: action,
        summary_en,
        summary_ru,
        craft_en: None,
        craft_ru: None,
    }
}
