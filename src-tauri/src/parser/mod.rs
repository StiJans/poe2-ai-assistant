pub mod locale;
pub mod poe2db;
pub mod scorer;

pub use locale::{GameLocale, ItemRarity};
pub use scorer::{score_rare_item, LocalScoreReport, RollQuality, ScoreFactor};
use locale::{
    detect_locale, parse_rarity, ru_to_en_dynamic_market_name, LocaleSpec,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ParseError {
    #[error("Clipboard does not contain a valid Path of Exile 2 item")]
    NotAnItem,
    #[error("Item header is incomplete")]
    IncompleteHeader,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModKind {
    Implicit,
    Enchant,
    Rune,
    Explicit,
    Fractured,
    Desecrated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AffixType {
    Prefix,
    Suffix,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemMod {
    pub text: String,
    pub kind: ModKind,
    pub affix_type: Option<AffixType>,
    pub tier: Option<u8>,
    pub mod_name: Option<String>,
    pub values: Vec<f64>,
    /// 0..=100 roll perfection within the mod's `(min-max)` range when captured via Ctrl+Alt+C.
    pub roll_pct: Option<u8>,
    /// Original `(min-max)` roll range captured via Ctrl+Alt+C (e.g. `"31-35"` or `"13-19 / 27-32"`).
    #[serde(default)]
    pub roll_range: Option<String>,
    /// True if rolled value exceeds the normal `(min-max)` cap (e.g. Vaal Orb overroll `32(20-30)%`).
    pub is_overroll: bool,
    /// True when this line is part of a multi-line hybrid affix block (e.g. `Visionary's` %AR/ES + flat Life).
    #[serde(default)]
    pub is_hybrid: bool,
    /// True for 2nd+ lines inside a multi-line hybrid affix block so open P/S slot counting does not double-count them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_hybrid_continuation: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemRequirements {
    pub level: Option<u32>,
    pub strength: Option<u32>,
    pub dexterity: Option<u32>,
    pub intelligence: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemDefences {
    pub armour: Option<u32>,
    pub evasion: Option<u32>,
    pub energy_shield: Option<u32>,
    pub block_chance: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WeaponStats {
    pub physical_dps: f64,
    pub elemental_dps: f64,
    pub total_dps: f64,
    pub attacks_per_second: f64,
    pub crit_chance: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParsedItem {
    pub locale: GameLocale,
    pub item_class: String,
    pub rarity: ItemRarity,
    pub name: String,
    pub base_type: String,
    pub canonical_lookup_name: String,
    pub item_level: Option<u32>,
    pub quality: Option<u32>,
    pub spirit: Option<u32>,
    pub sockets: u32,
    pub stack_size: Option<(u32, u32)>,
    pub requirements: ItemRequirements,
    pub defences: ItemDefences,
    pub weapon_stats: Option<WeaponStats>,
    pub mods: Vec<ItemMod>,
    pub open_prefixes: Option<u8>,
    pub open_suffixes: Option<u8>,
    /// Average roll perfection (0..=100) across mods with `(min-max)` ranges (especially useful for Uniques).
    pub avg_roll_pct: Option<u8>,
    /// True if any mod exceeded its normal `(min-max)` range (Vaal Orb corruption overroll).
    pub has_overroll: bool,
    pub corrupted: bool,
    pub mirrored: bool,
    pub unidentified: bool,
    pub split: bool,
    pub raw_text: String,
}

impl ParsedItem {
    /// Returns true if the item is a tradeable fungible/static-priced item
    /// (Currency, Unique, Rune, Soul Core, Essence, Omen, etc.) suitable for direct market feed lookup.
    pub fn is_direct_market_lookup(&self) -> bool {
        if matches!(self.rarity, ItemRarity::Currency | ItemRarity::Unique) {
            return true;
        }
        let cls = self.item_class.to_lowercase();
        cls.contains("currency")
            || cls.contains("валюта")
            || cls.contains("rune")
            || cls.contains("рун")
            || cls.contains("omen")
            || cls.contains("предзнамен")
            || cls.contains("soul core")
            || cls.contains("ядр")
            || cls.contains("essence")
            || cls.contains("сущност")
            || cls.contains("fragment")
            || cls.contains("фрагмент")
    }
}

/// Parses a Path of Exile 2 clipboard item text (EN or RU, standard Ctrl+C or advanced Ctrl+Alt+C).
pub fn parse_item(raw: &str) -> Result<ParsedItem, ParseError> {
    let normalized = raw.replace("\r\n", "\n").trim().to_string();
    if normalized.is_empty() {
        return Err(ParseError::NotAnItem);
    }

    let spec = detect_locale(&normalized).ok_or(ParseError::NotAnItem)?;
    let sections: Vec<Vec<&str>> = normalized
        .split("\n--------\n")
        .map(|sec| {
            sec.lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|sec| !sec.is_empty())
        .collect();

    if sections.is_empty() {
        return Err(ParseError::NotAnItem);
    }

    // Section 0: Header (Item Class, Rarity, Name, Base Type)
    let header = &sections[0];
    let mut item_class = String::new();
    let mut rarity = ItemRarity::Unknown;
    let mut title_lines: Vec<&str> = Vec::new();

    for line in header {
        if let Some(rest) = line.strip_prefix(spec.item_class_prefix) {
            item_class = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix(spec.rarity_prefix) {
            rarity = parse_rarity(rest);
        } else {
            title_lines.push(line);
        }
    }

    if title_lines.is_empty() || (item_class.is_empty() && rarity == ItemRarity::Unknown) {
        return Err(ParseError::IncompleteHeader);
    }

    let (name, base_type) = match title_lines.len() {
        1 => (title_lines[0].to_string(), title_lines[0].to_string()),
        _ => (title_lines[0].to_string(), title_lines[1].to_string()),
    };

    let lookup_source = if rarity == ItemRarity::Unique {
        &name
    } else {
        &base_type
    };
    let canonical_lookup_name = match spec.locale {
        GameLocale::En => lookup_source.clone(),
        GameLocale::Ru => ru_to_en_dynamic_market_name(lookup_source)
            .unwrap_or_else(|| lookup_source.clone()),
    };

    let mut item = ParsedItem {
        locale: spec.locale,
        item_class,
        rarity,
        name,
        base_type,
        canonical_lookup_name,
        item_level: None,
        quality: None,
        spirit: None,
        sockets: 0,
        stack_size: None,
        requirements: ItemRequirements::default(),
        defences: ItemDefences::default(),
        weapon_stats: None,
        mods: Vec::new(),
        open_prefixes: None,
        open_suffixes: None,
        avg_roll_pct: None,
        has_overroll: false,
        corrupted: false,
        mirrored: false,
        unidentified: false,
        split: false,
        raw_text: normalized.clone(),
    };

    let mut phys_range: Option<(f64, f64)> = None;
    let mut elem_ranges: Vec<(f64, f64)> = Vec::new();
    let mut aps: Option<f64> = None;
    let mut crit_chance: Option<f64> = None;

    let mut seen_item_level = false;
    let mut explicit_section_consumed = false;

    for section in sections.iter().skip(1) {
        // Detect Unidentified flag even if grouped with other lines or tiered (`Unidentified (Tier 2)`).
        if section.iter().any(|l| {
            let low = l.to_lowercase();
            low.starts_with("unidentified") || low.starts_with("неопознан")
        }) {
            item.unidentified = true;
            if section.len() == 1 {
                continue;
            }
        }

        // Check single-flag sections
        if section.len() == 1 {
            let line = section[0];
            if line == spec.corrupted_label {
                item.corrupted = true;
                continue;
            }
            if line == spec.mirrored_label {
                item.mirrored = true;
                continue;
            }
            if line.eq_ignore_ascii_case(spec.unidentified_label)
                || line.to_lowercase().starts_with("неопознан")
                || line.to_lowercase().starts_with("unidentified")
            {
                item.unidentified = true;
                continue;
            }
            if line == spec.split_label {
                item.split = true;
                continue;
            }
            if line.eq_ignore_ascii_case("fractured item")
                || line.eq_ignore_ascii_case("расколотый предмет")
                || line.eq_ignore_ascii_case("sanctified")
                || line.eq_ignore_ascii_case("освящено")
            {
                continue;
            }
            if let Some(rest) = line.strip_prefix(spec.item_level_prefix) {
                item.item_level = parse_first_u32(rest);
                seen_item_level = true;
                continue;
            }
            if let Some(rest) = line.strip_prefix(spec.sockets_prefix) {
                item.sockets = count_sockets(rest);
                continue;
            }
            if line.starts_with(spec.note_prefix) {
                continue;
            }
        }

        // Requirements section (multi-line "Requirements:" OR single-line "Требуется: Уровень 48" / "Requires Level 48")
        if section[0].starts_with(spec.requirements_header)
            || section[0].starts_with("Требуется:")
            || section[0].starts_with("Requires")
        {
            parse_requirements(section, spec, &mut item.requirements);
            continue;
        }

        // Properties section (usually before Item Level)
        if !seen_item_level && is_property_section(section, spec) {
            for line in section {
                if let Some(rest) = line.strip_prefix(spec.quality_prefix) {
                    item.quality = parse_first_u32(rest);
                } else if let Some(rest) = line.strip_prefix(spec.spirit_prefix) {
                    item.spirit = parse_first_u32(rest);
                } else if let Some(rest) = line.strip_prefix(spec.stack_size_prefix) {
                    item.stack_size = parse_stack_size(rest);
                } else if let Some(rest) = line.strip_prefix(spec.armour_prefix) {
                    item.defences.armour = parse_first_u32(rest);
                } else if let Some(rest) = line.strip_prefix(spec.evasion_prefix) {
                    item.defences.evasion = parse_first_u32(rest);
                } else if let Some(rest) = line.strip_prefix(spec.energy_shield_prefix) {
                    item.defences.energy_shield = parse_first_u32(rest);
                } else if let Some(rest) = line.strip_prefix(spec.block_chance_prefix) {
                    item.defences.block_chance = parse_first_u32(rest);
                } else if let Some(rest) = line.strip_prefix(spec.phys_damage_prefix) {
                    phys_range = parse_damage_ranges(rest).into_iter().next();
                } else if let Some(rest) = line.strip_prefix(spec.elem_damage_prefix) {
                    elem_ranges.extend(parse_damage_ranges(rest));
                } else if let Some(rest) = strip_individual_elem_damage(line) {
                    elem_ranges.extend(parse_damage_ranges(rest));
                } else if let Some(rest) = line
                    .strip_prefix(spec.crit_chance_prefix)
                    .or_else(|| line.strip_prefix("Шанс крит. попадания:"))
                {
                    crit_chance = parse_first_f64(rest);
                } else if let Some(rest) = line.strip_prefix(spec.aps_prefix) {
                    aps = parse_first_f64(rest);
                } else if let Some(rest) = line.strip_prefix(spec.sockets_prefix) {
                    item.sockets = count_sockets(rest);
                } else if let Some(rest) = line.strip_prefix(spec.item_level_prefix) {
                    item.item_level = parse_first_u32(rest);
                    seen_item_level = true;
                }
            }
            continue;
        }

        // Ignore flavor text / usage hints / built-in skill grants ("Grants Skill:" / "Дарует умение:")
        if is_usage_hint(section, spec) || is_grants_skill_section(section) {
            continue;
        }

        // Tagged non-explicit sections (enchant, rune, implicit).
        // The Russian client emits some tags such as `(rune)` in English.
        if section
            .iter()
            .any(|l| has_non_explicit_mod_tag(l, spec) || is_non_explicit_header(l, spec))
            && !section.iter().any(|l| is_explicit_affix_header(l, spec))
        {
            let default_k = section
                .iter()
                .find_map(|l| non_explicit_header_kind(l, spec));
            parse_mod_section(section, spec, default_k, &mut item.mods);
            continue;
        }

        // Explicit mods appear only on Magic, Rare, Unique, and Gem items.
        if (seen_item_level || section.iter().any(|l| is_explicit_affix_header(l, spec)))
            && !explicit_section_consumed
            && !item.unidentified
            && matches!(
                item.rarity,
                ItemRarity::Magic | ItemRarity::Rare | ItemRarity::Unique | ItemRarity::Gem
            )
            && !is_flavour_text_section(section)
        {
            parse_mod_section(section, spec, Some(ModKind::Explicit), &mut item.mods);
            explicit_section_consumed = true;
            continue;
        }
    }

    // Compute weapon DPS if weapon stats exist
    if let Some(speed) = aps {
        let phys_dps = phys_range
            .map(|(lo, hi)| ((lo + hi) / 2.0) * speed)
            .unwrap_or(0.0);
        let elem_dps: f64 = elem_ranges
            .iter()
            .map(|(lo, hi)| ((lo + hi) / 2.0) * speed)
            .sum();
        let total_dps = phys_dps + elem_dps;
        if total_dps > 0.0 {
            let p = (phys_dps * 10.0).round() / 10.0;
            let e = (elem_dps * 10.0).round() / 10.0;
            let t = (total_dps * 10.0).round() / 10.0;
            item.weapon_stats = Some(WeaponStats {
                physical_dps: if p.abs() < 0.05 { 0.0 } else { p },
                elemental_dps: if e.abs() < 0.05 { 0.0 } else { e },
                total_dps: if t.abs() < 0.05 { 0.0 } else { t },
                attacks_per_second: speed,
                crit_chance,
            });
        }
    }

    // Infer open prefixes/suffixes if advanced affix headers were captured (Ctrl+Alt+C)
    if item.rarity == ItemRarity::Rare {
        let prefixes_known = item
            .mods
            .iter()
            .filter(|m| {
                !m.is_hybrid_continuation
                    && matches!(m.kind, ModKind::Explicit | ModKind::Fractured | ModKind::Desecrated)
            })
            .filter(|m| m.affix_type == Some(AffixType::Prefix))
            .count();
        let suffixes_known = item
            .mods
            .iter()
            .filter(|m| {
                !m.is_hybrid_continuation
                    && matches!(m.kind, ModKind::Explicit | ModKind::Fractured | ModKind::Desecrated)
            })
            .filter(|m| m.affix_type == Some(AffixType::Suffix))
            .count();

        if prefixes_known > 0 || suffixes_known > 0 {
            let max_each: u8 = if item.item_class.to_lowercase().contains("jewel")
                || item.item_class.to_lowercase().contains("самоцвет")
            {
                2
            } else {
                3
            };
            item.open_prefixes = Some(max_each.saturating_sub(prefixes_known as u8));
            item.open_suffixes = Some(max_each.saturating_sub(suffixes_known as u8));
        }
    }

    // Compute average roll perfection across mods that have `(min-max)` range info
    let roll_pcts: Vec<u32> = item
        .mods
        .iter()
        .filter_map(|m| m.roll_pct.map(u32::from))
        .collect();
    if !roll_pcts.is_empty() {
        let avg = roll_pcts.iter().sum::<u32>() / roll_pcts.len() as u32;
        item.avg_roll_pct = Some(avg.min(100) as u8);
    }
    item.has_overroll = item.mods.iter().any(|m| m.is_overroll);

    Ok(item)
}

fn is_property_section(section: &[&str], spec: &LocaleSpec) -> bool {
    section.iter().any(|line| {
        line.starts_with(spec.quality_prefix)
            || line.starts_with(spec.spirit_prefix)
            || line.starts_with(spec.stack_size_prefix)
            || line.starts_with(spec.armour_prefix)
            || line.starts_with(spec.evasion_prefix)
            || line.starts_with(spec.energy_shield_prefix)
            || line.starts_with(spec.block_chance_prefix)
            || line.starts_with(spec.phys_damage_prefix)
            || line.starts_with(spec.elem_damage_prefix)
            || strip_individual_elem_damage(line).is_some()
            || line.starts_with(spec.crit_chance_prefix)
            || line.starts_with("Шанс крит. попадания:")
            || line.starts_with(spec.aps_prefix)
            || line.starts_with(spec.sockets_prefix)
    })
}

fn strip_individual_elem_damage(line: &str) -> Option<&str> {
    for prefix in [
        "Fire Damage:",
        "Cold Damage:",
        "Lightning Damage:",
        "Chaos Damage:",
        "Урон от огня:",
        "Урон от холода:",
        "Урон от молнии:",
        "Урон хаосом:",
        "Урон от хаоса:",
    ] {
        if let Some(rest) = line.strip_prefix(prefix) {
            return Some(rest);
        }
    }
    None
}

fn is_usage_hint(section: &[&str], spec: &LocaleSpec) -> bool {
    section.iter().any(|l| {
        let low = l.to_lowercase();
        l.starts_with(spec.place_into_hint)
            || l.starts_with(spec.note_prefix)
            || low.starts_with("отнесите этот предмет")
            || low.starts_with("take this item")
            || low.starts_with("place into")
            || low.starts_with("поместите")
            || low.starts_with("можно использовать только")
            || low.starts_with("can only be used")
            || low.starts_with("can only be equipped")
    })
}

fn is_explicit_affix_header(line: &str, spec: &LocaleSpec) -> bool {
    let t = line.trim();
    t.starts_with('{')
        && t.ends_with('}')
        && (t.contains(spec.prefix_header_marker)
            || t.contains(spec.suffix_header_marker)
            || t.contains("Prefix")
            || t.contains("Suffix")
            || t.contains("Префикс")
            || t.contains("Суффикс"))
}

fn non_explicit_header_kind(line: &str, spec: &LocaleSpec) -> Option<ModKind> {
    let t = line.trim();
    if !t.starts_with('{') || !t.ends_with('}') {
        return None;
    }
    if t.contains(spec.implicit_header_marker)
        || t.contains("Implicit")
        || t.contains("Собственное свойство")
    {
        Some(ModKind::Implicit)
    } else if t.contains(spec.enchant_header_marker)
        || t.contains("Enchant")
        || t.contains("Зачарование")
        || t.contains("Улучшение")
    {
        Some(ModKind::Enchant)
    } else if t.contains("Rune") || t.contains("Руна") {
        Some(ModKind::Rune)
    } else {
        None
    }
}

fn is_non_explicit_header(line: &str, spec: &LocaleSpec) -> bool {
    non_explicit_header_kind(line, spec).is_some()
}

fn is_grants_skill_section(section: &[&str]) -> bool {
    !section.is_empty()
        && section.iter().all(|l| {
            let low = l.trim().to_lowercase();
            low.starts_with("grants skill:") || low.starts_with("дарует умение:")
        })
}

fn is_flavour_text_section(section: &[&str]) -> bool {
    if section.is_empty() {
        return true;
    }
    let first = section[0].trim();
    if first.starts_with('"') || first.starts_with('«') {
        return true;
    }
    // Pure flavour prose usually has no digits, no '+', no '%', and ends with sentence punctuation
    let has_any_stat_signal = section
        .iter()
        .any(|l| l.chars().any(|c| c.is_ascii_digit()) || l.contains('+') || l.contains('%'));
    !has_any_stat_signal && section.iter().any(|l| l.ends_with('.'))
}

fn has_non_explicit_mod_tag(line: &str, spec: &LocaleSpec) -> bool {
    let low = line.to_lowercase();
    line.contains(spec.tag_implicit)
        || line.contains(spec.tag_enchant)
        || line.contains(spec.tag_rune)
        || low.contains("(implicit)")
        || low.contains("(enchant)")
        || low.contains("(rune)")
        || low.contains("(собственное)")
        || low.contains("(зачарование)")
        || low.contains("(руна)")
}

fn parse_requirements(section: &[&str], spec: &LocaleSpec, req: &mut ItemRequirements) {
    for line in section {
        if let Some(rest) = line.strip_prefix(spec.req_level) {
            req.level = parse_first_u32(rest);
        } else if let Some(rest) = line.strip_prefix("Требуется:") {
            for part in rest.split(',') {
                let p = part.trim();
                let low = p.to_lowercase();
                if low.contains("уров") {
                    req.level = parse_first_u32(p);
                } else if low.contains("сил") {
                    req.strength = parse_first_u32(p);
                } else if low.contains("ловк") {
                    req.dexterity = parse_first_u32(p);
                } else if low.contains("инт") {
                    req.intelligence = parse_first_u32(p);
                }
            }
        } else if let Some(rest) = line.strip_prefix("Requires") {
            for part in rest.split(',') {
                let p = part.trim();
                let low = p.to_lowercase();
                if low.contains("level") {
                    req.level = parse_first_u32(p);
                } else if low.contains("str") {
                    req.strength = parse_first_u32(p);
                } else if low.contains("dex") {
                    req.dexterity = parse_first_u32(p);
                } else if low.contains("int") {
                    req.intelligence = parse_first_u32(p);
                }
            }
        } else if let Some(rest) = line.strip_prefix(spec.req_str) {
            req.strength = parse_first_u32(rest);
        } else if let Some(rest) = line.strip_prefix(spec.req_dex) {
            req.dexterity = parse_first_u32(rest);
        } else if let Some(rest) = line.strip_prefix(spec.req_int) {
            req.intelligence = parse_first_u32(rest);
        }
    }
}

fn strip_unscalable_suffix(s: &str) -> String {
    for marker in [
        " — Unscalable Value",
        " – Unscalable Value",
        " - Unscalable Value",
        " — Неизменяемое значение",
        " – Неизменяемое значение",
        " - Неизменяемое значение",
    ] {
        if let Some(prefix) = s.strip_suffix(marker) {
            return prefix.trim_end().to_string();
        }
    }
    s.to_string()
}

fn parse_mod_section(
    section: &[&str],
    spec: &LocaleSpec,
    default_kind: Option<ModKind>,
    out: &mut Vec<ItemMod>,
) {
    let mut pending_affix: Option<AffixType> = None;
    let mut active_tier: Option<u8> = None;
    let mut pending_name: Option<String> = None;
    let mut active_kind_override: Option<ModKind> = None;
    let mut active_is_unique_hdr = false;
    let mut block_start_idx: Option<usize> = None;

    for raw_line in section {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('(') && line.ends_with(')') {
            // Skip reminder lines in parentheses like "(Chaos Damage ignores Energy Shield)"
            continue;
        }

        // Advanced mod description header from Ctrl+Alt+C:
        // e.g. { Prefix Modifier "Tyrannical" (Tier: 1) ... } or { Расколотое Префикс "Стремительная" ... }
        if line.starts_with('{') && line.ends_with('}') {
            if line.contains(spec.prefix_header_marker)
                || line.contains("Prefix")
                || line.contains("Префикс")
            {
                pending_affix = Some(AffixType::Prefix);
            } else if line.contains(spec.suffix_header_marker)
                || line.contains("Suffix")
                || line.contains("Суффикс")
            {
                pending_affix = Some(AffixType::Suffix);
            } else {
                pending_affix = None;
            }
            let low_hdr = line.to_lowercase();
            active_is_unique_hdr = low_hdr.contains("unique") || low_hdr.contains("уникальн");
            active_kind_override = if low_hdr.contains("fractured") || low_hdr.contains("расколот") {
                Some(ModKind::Fractured)
            } else if low_hdr.contains("desecrated") || low_hdr.contains("очернён") || low_hdr.contains("очернен") {
                Some(ModKind::Desecrated)
            } else {
                None
            };
            active_tier = extract_tier(line, spec.tier_marker);
            pending_name = extract_quoted_name(line);
            block_start_idx = Some(out.len());
            continue;
        }

        let fallback_kind = active_kind_override
            .or(default_kind)
            .unwrap_or(ModKind::Explicit);
        let (kind, tagged_cleaned) = strip_mod_tag(line, spec, fallback_kind);
        let without_unscalable = strip_unscalable_suffix(&tagged_cleaned);
        // Compute roll perfection %, Vaal overroll flag, and range text from Ctrl+Alt+C `112(100-150)` annotations
        let (roll_pct, is_overroll, roll_range) = compute_inline_roll_stats(&without_unscalable);
        // Strip Ctrl+Alt+C inline roll range annotations like `29(20-30)%` -> `29%`, `45(41-47)` -> `45`
        let cleaned = strip_inline_roll_ranges(&without_unscalable);

        // Join wrapped lowercase continuation lines inside `{ Unique Modifier }` (e.g. The Searing Touch).
        if active_is_unique_hdr
            && block_start_idx.is_some_and(|s| out.len() > s)
            && cleaned.chars().next().is_some_and(|c| c.is_lowercase())
        {
            if let Some(prev) = out.last_mut() {
                prev.text.push(' ');
                prev.text.push_str(&cleaned);
                prev.values = extract_numbers(&prev.text);
                if prev.roll_pct.is_none() && roll_pct.is_some() {
                    prev.roll_pct = roll_pct;
                    prev.roll_range = roll_range;
                }
                prev.is_overroll |= is_overroll;
                continue;
            }
        }

        let values = extract_numbers(&cleaned);
        let in_multi_line_affix = !active_is_unique_hdr
            && block_start_idx.is_some_and(|s| out.len() > s);

        out.push(ItemMod {
            text: cleaned,
            kind,
            affix_type: pending_affix,
            tier: active_tier,
            mod_name: pending_name.take(),
            values,
            roll_pct,
            roll_range,
            is_overroll,
            is_hybrid: in_multi_line_affix,
            is_hybrid_continuation: in_multi_line_affix,
        });

        if in_multi_line_affix {
            if let Some(start) = block_start_idx {
                for m in &mut out[start..] {
                    m.is_hybrid = true;
                }
            }
        }
    }
}

fn is_drawback_roll_mod(lower: &str) -> bool {
    lower.contains("reduced maximum ")
        || lower.contains("уменьшение максимума")
        || lower.contains("reduced life recovery")
        || lower.contains("reduced mana recovery")
        || lower.contains("reduced movement speed")
        || lower.contains("уменьшение скорости передвижения")
        || lower.contains("increased damage taken")
        || lower.contains("увеличение получаемого урона")
}

/// Computes `(avg_roll_pct, has_overroll, roll_range_text)` for values immediately followed by `(min-max)` ranges,
/// e.g. `112(100-150)%` -> `(Some(24), false, Some("100-150"))`, `32(20-30)%` -> `(Some(100), true, Some("20-30"))`.
fn compute_inline_roll_stats(s: &str) -> (Option<u8>, bool, Option<String>) {
    let lower = s.to_lowercase();
    let drawback = is_drawback_roll_mod(&lower);
    let chars: Vec<char> = s.chars().collect();
    let mut pcts: Vec<f64> = Vec::new();
    let mut ranges: Vec<String> = Vec::new();
    let mut overroll = false;
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '(' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == ')') {
                let inner: String = chars[i + 1..i + 1 + rel_end].iter().collect();
                let inner_trim = inner.trim();
                // Support signed ranges like `(-15--10)` or `(-20-20)` by skipping a leading sign before locating the separator.
                let sep_idx = inner_trim
                    .char_indices()
                    .skip(1)
                    .find(|&(_, c)| c == '-' || c == '–')
                    .map(|(idx, _)| idx);
                if let Some(sidx) = sep_idx {
                    let lo_s = inner_trim[..sidx].trim();
                    let sep_len = inner_trim[sidx..].chars().next().map_or(1, char::len_utf8);
                    let hi_s = inner_trim[sidx + sep_len..].trim();
                    if let (Ok(lo), Ok(hi)) = (lo_s.parse::<f64>(), hi_s.parse::<f64>()) {
                        let inverted = hi < lo;
                        let (lo_n, hi_n) = if hi >= lo { (lo, hi) } else { (hi, lo) };
                        if hi_n > lo_n {
                            let mut j = i;
                            while j > 0 && (chars[j - 1].is_ascii_digit() || chars[j - 1] == '.') {
                                j -= 1;
                            }
                            if j > 0 && chars[j - 1] == '-' && (lo_n < 0.0 || hi_n < 0.0) {
                                j -= 1;
                            }
                            let val_str: String = chars[j..i].iter().collect();
                            if let Ok(val) = val_str.parse::<f64>() {
                                // Lower is better when PoE 2 writes an inverted range `lo > hi`
                                // (e.g. `19(20--10)% reduced pack size` where 20 is worst and -10 is best)
                                // or on positive-magnitude drawback mods (e.g. `17(15-10)% reduced maximum Mana`).
                                let lower_is_better = inverted || (drawback && lo_n >= 0.0);
                                if lower_is_better {
                                    if val < lo_n - 0.001 {
                                        overroll = true;
                                    }
                                    let pct = ((hi_n - val) / (hi_n - lo_n)).clamp(0.0, 1.0) * 100.0;
                                    pcts.push(pct);
                                } else {
                                    if val > hi_n + 0.001 {
                                        overroll = true;
                                    }
                                    let pct = ((val - lo_n) / (hi_n - lo_n)).clamp(0.0, 1.0) * 100.0;
                                    pcts.push(pct);
                                }
                                ranges.push(format!("{lo_s}-{hi_s}"));
                            }
                        }
                    }
                }
                i = i + 1 + rel_end + 1;
                continue;
            }
        }
        i += 1;
    }

    let range_text = if ranges.is_empty() {
        None
    } else {
        Some(ranges.join(" / "))
    };

    if pcts.is_empty() {
        (None, overroll, range_text)
    } else {
        let avg = pcts.iter().sum::<f64>() / pcts.len() as f64;
        (Some(avg.round().clamp(0.0, 100.0) as u8), overroll, range_text)
    }
}

/// Removes Ctrl+Alt+C roll range parentheses such as `(20-30)`, `(1-2)`, `(41-47)`
/// directly attached to numbers so mod text and numeric values stay clean for scoring & Trade API.
fn strip_inline_roll_ranges(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '(' {
            // Check if contents up to ')' look like a numeric range (digits, '-', '.', '+', '–')
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == ')') {
                let inner = &chars[i + 1..i + 1 + rel_end];
                let looks_like_range = !inner.is_empty()
                    && inner.iter().any(|c| c.is_ascii_digit())
                    && inner.iter().all(|c| {
                        c.is_ascii_digit() || *c == '-' || *c == '.' || *c == '+' || *c == '–'
                    });
                if looks_like_range {
                    i = i + 1 + rel_end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn strip_mod_tag(line: &str, spec: &LocaleSpec, fallback: ModKind) -> (ModKind, String) {
    let trimmed = line.trim();
    for (tag, kind) in [
        (spec.tag_enchant, ModKind::Enchant),
        (spec.tag_rune, ModKind::Rune),
        (spec.tag_implicit, ModKind::Implicit),
        (spec.tag_fractured, ModKind::Fractured),
        (spec.tag_desecrated, ModKind::Desecrated),
        // Match English tags on RU client as well (e.g. `(rune)`).
        ("(enchant)", ModKind::Enchant),
        ("(rune)", ModKind::Rune),
        ("(implicit)", ModKind::Implicit),
        ("(fractured)", ModKind::Fractured),
        ("(desecrated)", ModKind::Desecrated),
        ("(зачарование)", ModKind::Enchant),
        ("(руна)", ModKind::Rune),
        ("(собственное)", ModKind::Implicit),
        ("(расколото)", ModKind::Fractured),
        ("(осквернено)", ModKind::Desecrated),
    ] {
        if trimmed.len() >= tag.len() {
            let low_end = trimmed.to_lowercase();
            if low_end.ends_with(&tag.to_lowercase()) {
                let cut = trimmed.len() - tag.len();
                if trimmed.is_char_boundary(cut) {
                    return (kind, trimmed[..cut].trim().to_string());
                }
            }
        }
    }
    (fallback, trimmed.to_string())
}

fn extract_tier(header: &str, marker: &str) -> Option<u8> {
    let idx = header.find(marker)?;
    let rest = &header[idx + marker.len()..];
    parse_first_u32(rest).and_then(|v| u8::try_from(v).ok())
}

fn extract_quoted_name(header: &str) -> Option<String> {
    let start = header.find('"')? + 1;
    let end = header[start..].find('"')?;
    Some(header[start..start + end].to_string())
}

fn count_sockets(raw: &str) -> u32 {
    raw.chars().filter(|c| *c == 'S' || *c == 'Г').count() as u32
}

fn parse_stack_size(raw: &str) -> Option<(u32, u32)> {
    let mut parts = raw.split('/');
    let cur = parse_first_u32(parts.next()?)?;
    let max = parse_first_u32(parts.next()?)?;
    Some((cur, max))
}

fn parse_first_u32(s: &str) -> Option<u32> {
    let digits: String = s
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == ',')
        .filter(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn parse_first_f64(s: &str) -> Option<f64> {
    let num: String = s
        .chars()
        .skip_while(|c| !c.is_ascii_digit() && *c != '.')
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if num.is_empty() {
        None
    } else {
        num.parse().ok()
    }
}

fn parse_damage_ranges(s: &str) -> Vec<(f64, f64)> {
    let mut ranges = Vec::new();
    for segment in s.split(',') {
        // Strip "(augmented)" / "(увеличено)" or elemental tags
        let cleaned: String = segment
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '-' || *c == '.' || c.is_whitespace())
            .collect();
        if let Some((lo_s, hi_s)) = cleaned.split_once('-') {
            if let (Some(lo), Some(hi)) = (parse_first_f64(lo_s), parse_first_f64(hi_s)) {
                ranges.push((lo, hi));
            }
        }
    }
    ranges
}

fn extract_numbers(s: &str) -> Vec<f64> {
    let mut nums = Vec::new();
    let mut buf = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_digit()
            || (c == '.' && !buf.is_empty())
            || ((c == '-' || c == '+')
                && buf.is_empty()
                && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()))
        {
            buf.push(c);
        } else if !buf.is_empty() {
            if let Ok(v) = buf.parse::<f64>() {
                nums.push(v);
            }
            buf.clear();
        }
    }
    if !buf.is_empty() {
        if let Ok(v) = buf.parse::<f64>() {
            nums.push(v);
        }
    }
    nums
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN_RARE_BOW_ADV: &str = "\
Item Class: Bows
Rarity: Rare
Bramble Volley
Expert Dualstring Bow
--------
Quality: +20% (augmented)
Physical Damage: 124-236 (augmented)
Elemental Damage: 28-54 (augmented)
Critical Hit Chance: 6.50%
Attacks per Second: 1.45 (augmented)
--------
Requirements:
Level: 78
Dex: 212
--------
Sockets: S S
--------
Item Level: 82
--------
Bow Attacks fire an additional Arrow (implicit)
--------
40% increased Physical Damage (rune)
--------
{ Prefix Modifier \"Cruel\" (Tier: 2) — Damage, Physical, Attack }
142% increased Physical Damage
{ Prefix Modifier \"Flaring\" (Tier: 1) — Damage, Physical, Attack }
Adds 24 to 45 Physical Damage
{ Suffix Modifier \"of Celebration\" (Tier: 1) — Attack, Speed }
21% increased Attack Speed
{ Suffix Modifier \"of the Fox\" (Tier: 2) — Critical }
+1.50% to Critical Hit Chance
--------
Corrupted";

    const RU_CURRENCY_EXALT: &str = "\
Класс предмета: Валюта
Редкость: Валюта
Сфера возвышения
--------
Размер стопки: 14/20
--------
Добавляет редкое свойство к редкому предмету
--------
Нажмите правой кнопкой мыши на этот предмет, а затем левой на редкий предмет.";

    const RU_RARE_AMULET: &str = "\
Класс предмета: Амулеты
Редкость: Редкий
Символ бури
Звёздный амулет
--------
Дух: 48
--------
Требования:
Уровень: 64
--------
Уровень предмета: 80
--------
+18 ко всем характеристикам (собственное)
--------
+82 к максимуму здоровья
+34% к сопротивлению молнии
+28% к сопротивлению огню
+12% к шансу критического удара";

    const EN_UNIQUE_BELT: &str = "\
Item Class: Belts
Rarity: Unique
Ingenuity
Utility Belt
--------
Requirements:
Level: 56
--------
Item Level: 82
--------
20% of Flask Recovery applied Instantly (implicit)
--------
74% increased bonuses gained from Equipped Rings
--------
\"Cleverness is the sharpest blade.\"";

    #[test]
    fn parses_en_advanced_rare_bow() {
        let item = parse_item(EN_RARE_BOW_ADV).expect("valid EN bow");
        assert_eq!(item.locale, GameLocale::En);
        assert_eq!(item.rarity, ItemRarity::Rare);
        assert_eq!(item.name, "Bramble Volley");
        assert_eq!(item.base_type, "Expert Dualstring Bow");
        assert_eq!(item.item_level, Some(82));
        assert_eq!(item.quality, Some(20));
        assert_eq!(item.sockets, 2);
        assert!(item.corrupted);
        assert_eq!(item.open_prefixes, Some(1));
        assert_eq!(item.open_suffixes, Some(1));

        let ws = item.weapon_stats.as_ref().expect("weapon stats computed");
        assert!((ws.physical_dps - 261.0).abs() < 0.2);
        assert!((ws.elemental_dps - 59.5).abs() < 0.2);
        assert!((ws.total_dps - 320.5).abs() < 0.3);

        assert!(item.mods.iter().any(|m| m.kind == ModKind::Implicit));
        assert!(item.mods.iter().any(|m| m.kind == ModKind::Rune));
        assert!(item
            .mods
            .iter()
            .any(|m| m.affix_type == Some(AffixType::Prefix) && m.tier == Some(1)));
    }

    #[test]
    fn parses_ru_currency_and_maps_canonical_name() {
        let item = parse_item(RU_CURRENCY_EXALT).expect("valid RU currency");
        assert_eq!(item.locale, GameLocale::Ru);
        assert_eq!(item.rarity, ItemRarity::Currency);
        assert_eq!(item.name, "Сфера возвышения");
        assert_eq!(item.canonical_lookup_name, "Exalted Orb");
        assert_eq!(item.stack_size, Some((14, 20)));
        assert!(item.is_direct_market_lookup());
    }

    #[test]
    fn parses_ru_rare_amulet_with_spirit() {
        let item = parse_item(RU_RARE_AMULET).expect("valid RU rare amulet");
        assert_eq!(item.locale, GameLocale::Ru);
        assert_eq!(item.rarity, ItemRarity::Rare);
        assert_eq!(item.spirit, Some(48));
        assert_eq!(item.item_level, Some(80));
        assert_eq!(item.requirements.level, Some(64));
        assert_eq!(
            item.mods.iter().filter(|m| m.kind == ModKind::Implicit).count(),
            1
        );
        assert_eq!(
            item.mods.iter().filter(|m| m.kind == ModKind::Explicit).count(),
            4
        );
    }

    #[test]
    fn parses_en_unique_belt() {
        let item = parse_item(EN_UNIQUE_BELT).expect("valid EN unique");
        assert_eq!(item.rarity, ItemRarity::Unique);
        assert_eq!(item.name, "Ingenuity");
        assert_eq!(item.canonical_lookup_name, "Ingenuity");
        assert!(item.is_direct_market_lookup());
    }

    #[test]
    fn rejects_non_item_text() {
        assert!(parse_item("Hello world, just random text").is_err());
    }

    #[test]
    fn does_not_parse_ultimatum_flavour_text_as_mods() {
        let raw = "\
Класс предмета: Начертанные Ультиматумы
Редкость: Валюта
Начертанный Ультиматум
--------
Уровень области: 60
Число испытаний: 7
--------
Уровень предмета: 60
--------
Смертные проводят жизнь, гадая,
какая именно судьба их ждёт.
Хаос забавляется, зная ответ: все.
--------
Отнесите этот предмет в Храм Хаоса, чтобы принять участие в Испытании Хаоса.";
        let item = parse_item(raw).expect("valid ultimatum");
        assert_eq!(item.rarity, ItemRarity::Currency);
        assert_eq!(item.canonical_lookup_name, "Inscribed Ultimatum");
        assert!(item.mods.is_empty(), "flavour text must not be parsed as mods: {:?}", item.mods);
    }

    #[test]
    fn computes_unique_roll_perfection_pct_on_ru_ctrl_alt_c() {
        let raw = "\
Класс предмета: Нательные доспехи
Редкость: Уникальный
Желание Тецлапокаля
Обетное одеяние
--------
Энергетический щит: 176 (augmented)
--------
Требуется: Уровень 33, 54 (unmet) Инт
--------
Уровень предмета: 67
--------
{ Уникальное свойство — Энергетический щит }
112(100-150)% увеличение энергетического щита
{ Уникальное свойство — Характеристика }
+23(20-30) к силе
{ Уникальное свойство — Характеристика }
+20(20-30) к интеллекту
{ Уникальное свойство — Хаос, Сопротивление }
+18(17-23)% к сопротивлению хаосу
{ Уникальное свойство }
Здоровье перезаряжается — Неизменяемое значение
--------
Вера, рождённая из плоти.";
        let item = parse_item(raw).expect("valid RU unique");
        assert_eq!(item.rarity, ItemRarity::Unique);
        assert_eq!(item.name, "Желание Тецлапокаля");
        assert_eq!(item.mods.len(), 5);
        // (24 + 30 + 0 + 17) / 4 = ~18%
        let roll = item.avg_roll_pct.expect("roll pct computed");
        assert!((15..=22).contains(&roll), "unexpected avg_roll_pct: {roll}");
    }

    #[test]
    fn parses_ru_quest_book_as_quest_rarity() {
        let raw = "\
Класс предмета: Вещи для заданий
Редкость: Задание
Книга специализации
--------
Даёт два очка пассивных умений для набора оружия
--------
Книга специализации. Щёлкните ПКМ, чтобы получить два очка пассивных умений для набора оружия.";
        let item = parse_item(raw).expect("valid RU quest item");
        assert_eq!(item.rarity, ItemRarity::Quest);
        assert_eq!(item.name, "Книга специализации");
        assert!(item.mods.is_empty());
    }

    #[test]
    fn parses_ru_talisman_with_separate_lightning_damage_line() {
        let raw = "\
Класс предмета: Талисманы
Редкость: Редкий
Потусторонний рык
Злобный талисман
--------
Физический урон: 63-106 (augmented)
Урон от молнии: 4-143 (lightning)
Шанс крит. попадания: 10.24% (augmented)
Атак в секунду: 1.25
--------
Требуется: Уровень 48, 39 (augmented) Сила, 28 (augmented) Инт
--------
Уровень предмета: 65
--------
{ Префикс \"Шоковый\" (Уровень: 4) — Урон, Стихийный, Молния, Атака }
Добавляет от 4(1-8) до 143(117-149) урона от молнии
{ Префикс \"Легионерский\" (Уровень: 4) — Урон, Физический, Атака }
47(45-54)% увеличение физического урона
+116(98-123) к меткости
{ Суффикс \"уместности\" (Уровень: 5) }
15% снижение требований к характеристикам
{ Суффикс \"разрухи\" (Уровень: 4) — Атака, Критический }
28(27-36)% повышение шанса критического удара";
        let item = parse_item(raw).expect("valid RU talisman");
        let ws = item.weapon_stats.as_ref().expect("weapon stats computed");
        assert!((ws.physical_dps - 105.6).abs() < 0.2);
        assert!((ws.elemental_dps - 91.9).abs() < 0.2);
        assert!((ws.total_dps - 197.5).abs() < 0.3);
        assert_eq!(ws.crit_chance, Some(10.24));
        assert_eq!(item.open_prefixes, Some(1));
        assert_eq!(item.open_suffixes, Some(1));

        let score = scorer::score_rare_item(&item);
        assert!(
            score.score <= 30,
            "expected honest D/trash score for 197 tDPS 2H Talisman at ilvl 65, got {}",
            score.score
        );
    }

    #[test]
    fn detects_vaal_overroll_on_polcirkeln() {
        let raw = "\
Класс предмета: Кольца
Редкость: Уникальный
Полярный круг
Кольцо с сапфиром
--------
Уровень предмета: 79
--------
{ Собственное свойство — Стихийный, Холод, Сопротивление }
+30(20-30)% к сопротивлению холоду
--------
{ Уникальное свойство — Урон, Стихийный, Холод }
32(20-30)% увеличение урона от холода
--------
Осквернено";
        let item = parse_item(raw).expect("valid polcirkeln");
        assert!(item.corrupted);
        assert!(item.has_overroll, "32(20-30)% must trigger has_overroll");
    }
}
