use super::SlotContext;
use crate::parser::{ModKind, ParsedItem};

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

    let has_mod = |patterns: &[&str]| -> bool {
        item.mods.iter().any(|m| {
            let low = m.text.to_lowercase();
            patterns.iter().any(|p| low.contains(p))
        })
    };

    // 1. +20% Quality projection on uncorrupted physical weapons or high-defence armour
    if !item.corrupted && item.quality.unwrap_or(0) < 15 {
        if let Some(ws) = &item.weapon_stats {
            if ws.physical_dps >= 160.0 || (ws.physical_dps >= 120.0 && final_score >= 48) {
                let cur_q = item.quality.unwrap_or(0) as f64;
                let mult = 1.20 / (1.0 + cur_q / 100.0);
                let proj_total = (ws.physical_dps * mult + ws.elemental_dps).round();
                if proj_total > ws.total_dps + 15.0 {
                    en_parts.push(format!(
                        "Q|+20% Quality: {:.0} → {:.0} DPS",
                        ws.total_dps, proj_total
                    ));
                    ru_parts.push(format!(
                        "Q|+20% качества: {:.0} → {:.0} DPS",
                        ws.total_dps, proj_total
                    ));
                }
            }
        } else if slot.is_armour_slot && final_score >= 55 {
            let has_def = item.defences.armour.unwrap_or(0) >= 200
                || item.defences.evasion.unwrap_or(0) >= 200
                || item.defences.energy_shield.unwrap_or(0) >= 120;
            if has_def {
                en_parts.push("Q|+20% base defences (Armourer's Scraps)".to_string());
                ru_parts.push("Q|+20% защиты базы (Детали доспеха)".to_string());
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
        ru_parts.push("P|Скорость бега (MS) — Экзальт".to_string());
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
                ("Max Life · Mana · Armour", "Макс. ХП · Мана · Броня")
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
        en_parts.push("F|6/6 full — sell as-is or Vaal".to_string());
        ru_parts.push("F|Все 6 аффиксов заняты — продажа или сфера Ваал".to_string());
    }

    // 3. Reminder to Anoint good Amulets (Distilled Emotions)
    if slot.is_amulet
        && !item.corrupted
        && final_score >= 42
        && !item.mods.iter().any(|m| m.kind == ModKind::Enchant)
    {
        en_parts.push("A|Add Anoint (Distilled Emotions)".to_string());
        ru_parts.push("A|Добавить пассивку (Дист. эмоции)".to_string());
    }

    // 4. Reminder to fill empty Rune sockets on strong gear
    let rune_count = item.mods.iter().filter(|m| m.kind == ModKind::Rune).count() as u32;
    if item.sockets > rune_count && final_score >= 55 {
        let empty = item.sockets - rune_count;
        en_parts.push(format!("R|{empty} empty socket(s) — Runes / Soul Cores"));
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
