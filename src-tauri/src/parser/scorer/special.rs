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
            roll_pct: m.roll_pct,
            min_value,
            max_value,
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
            format!("Grade {grade} ({final_score}/100): strong flask/charm utility rolls."),
            format!("Грейд {grade} ({final_score}/100): сильные утилити-моды флакона/оберега."),
        )
    } else if final_score >= 45 {
        (
            "keep",
            format!("Grade {grade} ({final_score}/100): usable utility flask/charm."),
            format!("Грейд {grade} ({final_score}/100): рабочий флакон/оберег."),
        )
    } else {
        (
            "trash",
            format!("Grade {grade} ({final_score}/100): weak flask/charm rolls."),
            format!("Грейд {grade} ({final_score}/100): слабые моды — подходит для замены/переролла."),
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
            roll_pct: m.roll_pct,
            min_value,
            max_value,
        });
    }

    breakdown.sort_by_key(|a| std::cmp::Reverse(a.points));
    let final_score = score.clamp(0, 100) as u8;
    let grade = grade_from_score(final_score);

    let (action, summary_en, summary_ru) = if final_score >= 68 {
        (
            "sell",
            format!("Grade {grade} ({final_score}/100): high-demand Sekhema Relic (Honour/Boss/Merchant rolls)."),
            format!("Грейд {grade} ({final_score}/100): сильная реликвия Испытания Сехем — стоит оставить или продать."),
        )
    } else if final_score >= 48 {
        (
            "keep",
            format!("Grade {grade} ({final_score}/100): useful Trial of the Sekhemas Relic."),
            format!("Грейд {grade} ({final_score}/100): рабочая реликвия для прохождения Испытания Сехем."),
        )
    } else {
        (
            "trash",
            format!("Grade {grade} ({final_score}/100): low-impact Relic rolls — reforge 3-to-1."),
            format!("Грейд {grade} ({final_score}/100): слабые моды реликвии — подходит для перековки 3-в-1."),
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

/// Evaluates Precursor Tablets (Quantity, Rarity, Pack Size, Experience, Extra Mechanics).
pub(crate) fn score_tablet(item: &ParsedItem) -> LocalScoreReport {
    let mut score: i32 = 30;
    let mut breakdown: Vec<ScoreFactor> = Vec::new();
    let mut highlights: Vec<String> = Vec::new();

    for m in &item.mods {
        let low = m.text.to_lowercase();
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
            roll_pct: m.roll_pct,
            min_value,
            max_value,
        });
    }

    breakdown.sort_by_key(|a| std::cmp::Reverse(a.points));
    let final_score = score.clamp(0, 100) as u8;
    let grade = grade_from_score(final_score);

    let (action, summary_en, summary_ru) = if final_score >= 68 {
        (
            "sell",
            format!("Grade {grade} ({final_score}/100): strong Precursor Tablet (Quant/Rarity/Pack Size)."),
            format!("Грейд {grade} ({final_score}/100): сильная скрижаль предтеч — выгодна для сочного фарма или продажи."),
        )
    } else if final_score >= 48 {
        (
            "keep",
            format!("Grade {grade} ({final_score}/100): usable Precursor Tablet for Tower juicing."),
            format!("Грейд {grade} ({final_score}/100): рабочая скрижаль для усиления башен Атласа."),
        )
    } else {
        (
            "trash",
            format!("Grade {grade} ({final_score}/100): low-value Tablet rolls — reforge 3-to-1."),
            format!("Грейд {grade} ({final_score}/100): слабые моды скрижали — подходит для перековки 3-в-1."),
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

/// Evaluates Waystones by balancing drop bonuses against dangerous modifiers.
pub(crate) fn score_waystone(item: &ParsedItem) -> LocalScoreReport {
    let mut raw_score: i32 = 62;
    let mut breakdown: Vec<ScoreFactor> = Vec::new();
    let mut highlights: Vec<String> = Vec::new();
    let mut danger_count: u8 = 0;

    for m in &item.mods {
        let low = m.text.to_lowercase();
        let val = m.values.first().copied().unwrap_or(0.0);

        let (pts, quality) = if (low.contains("maximum") && low.contains("resistance"))
            || (low.contains("максим") && low.contains("сопротивлен"))
        {
            danger_count += 1;
            (-26, RollQuality::Penalty)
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
            (-20, RollQuality::Penalty)
        } else if (low.contains("extra") && (low.contains("damage") || low.contains("chaos")))
            || (low.contains("дополнительного") && low.contains("урон"))
        {
            danger_count += 1;
            (-16, RollQuality::Penalty)
        } else if (low.contains("critical") && (low.contains("monster") || low.contains("монстр")))
            || low.contains("temporal chains")
            || low.contains("путы времени")
        {
            danger_count += 1;
            (-14, RollQuality::Penalty)
        } else if low.contains("waystone drop") || low.contains("выпадения путевых") {
            let p = if val >= 150.0 { 18 } else { 11 };
            highlights.push(format!("+{val:.0}% Waystones"));
            (p, if p >= 16 { RollQuality::Top } else { RollQuality::Good })
        } else if low.contains("rarity of items") || low.contains("редкости найденных") {
            let p = if val >= 50.0 { 16 } else { 10 };
            highlights.push(format!("+{val:.0}% Rarity"));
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
        breakdown.push(ScoreFactor::plain(m.text.clone(), pts, quality, m.tier));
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
            format!("Rippy Waystone ({danger_count} dangerous mods) — high death risk, skip or reroll."),
            format!("Опасный путевой камень (опасных модов: {danger_count}) — высокий риск, рекомендуется пропустить."),
        )
    } else if final_score >= 70 {
        (
            "keep",
            "Safe & juicy Waystone — great reward mods with manageable danger.".to_string(),
            "Безопасный путевой камень с хорошими бонусами добычи.".to_string(),
        )
    } else {
        (
            "keep",
            format!("Runnable Waystone ({danger_count} warning mod) — check red lines before running."),
            format!("Умеренный риск (опасных модов: {danger_count}) — обратите внимание на выделенные моды."),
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
