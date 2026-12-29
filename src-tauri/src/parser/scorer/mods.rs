use super::{RollQuality, SlotContext};
use crate::parser::ItemMod;

pub(crate) struct ModEval {
    pub points: i16,
    pub quality: RollQuality,
    pub res_contrib: f64,
    pub ms_contrib: f64,
    pub life_contrib: f64,
    pub skill_contrib: f64,
}

/// Evaluates a single rolled modifier in the context of its item slot and ilvl scale.
pub(crate) fn evaluate_mod_roll(
    m: &ItemMod,
    slot: &SlotContext,
    scale: f64,
    base_es_scored: bool,
) -> ModEval {
    let lower = m.text.to_lowercase();
    let val = m.values.first().copied().unwrap_or(0.0);
    let avg_range = if m.values.len() >= 2 {
        (m.values[0] + m.values[1]) / 2.0
    } else {
        val
    };

    let mut out = ModEval {
        points: 0,
        quality: RollQuality::Weak,
        res_contrib: 0.0,
        ms_contrib: 0.0,
        life_contrib: 0.0,
        skill_contrib: 0.0,
    };

    // 1. +Levels to Skills (S-tier stat in PoE 2 across Wands, Staves, Sceptres, Amulets, Focus, Quivers, Melee)
    if (lower.contains("level of all") && lower.contains("skill"))
        || (lower.contains("уровн")
            && (lower.contains("умени") || lower.contains("чар") || lower.contains("навык")))
    {
        out.skill_contrib = val;
        if slot.poe2db_slot == Some("staff") && scale >= 0.85 {
            // 2H Staves roll up to +6/+7 Spell Skills in endgame; +3 is mid-tier (1 ex on Trade), +5+ is Top.
            if val >= 5.0 {
                out.points = 32;
                out.quality = RollQuality::Top;
            } else if val >= 4.0 {
                out.points = 22;
                out.quality = RollQuality::Good;
            } else if val >= 3.0 {
                out.points = 15;
                out.quality = RollQuality::Good;
            } else if val >= 2.0 {
                out.points = 9;
                out.quality = RollQuality::Mid;
            } else {
                out.points = 4;
                out.quality = RollQuality::Mid;
            }
        } else if slot.is_caster {
            // Wands/Staves roll up to +4/+5 skills in endgame; +3+ is Top (+32), while +2 at ilvl 75+ is Good (+18).
            if val >= 3.0 {
                out.points = 32;
                out.quality = RollQuality::Top;
            } else if val >= 2.0 {
                if scale >= 0.95 {
                    out.points = 18;
                    out.quality = RollQuality::Good;
                } else {
                    out.points = 24;
                    out.quality = RollQuality::Top;
                }
            } else {
                out.points = 11;
                out.quality = RollQuality::Mid;
            }
        } else if val >= 3.0 {
            out.points = 32;
            out.quality = RollQuality::Top;
        } else if val >= 2.0 {
            out.points = 28;
            out.quality = RollQuality::Top;
        } else if slot.poe2db_slot == Some("helmet") && scale >= 0.85 {
            // +1 Minion Skills on endgame Helmets is the floor roll (1-2); useful, not chase (+2)
            out.points = 12;
            out.quality = RollQuality::Good;
        } else {
            out.points = 17;
            out.quality = RollQuality::Good;
        }
    }
    // 2. Movement Speed (mandatory on boots; 5% MS implicit on Body Armours like Corsair Coat is a solid bonus)
    else if lower.contains("movement speed") || lower.contains("скорости передвижения") {
        out.ms_contrib = val;
        if !slot.is_boots && val >= 3.0 {
            out.points = 12;
            out.quality = RollQuality::Mid;
        } else if val >= (30.0 * scale).max(15.0) {
            out.points = 28;
            out.quality = RollQuality::Top;
        } else if val >= (25.0 * scale).max(10.0) {
            out.points = 20;
            out.quality = RollQuality::Good;
        } else if val >= 20.0 || (scale < 0.85 && val >= 10.0) {
            out.points = 11;
            out.quality = RollQuality::Mid;
        } else if val >= 15.0 {
            out.points = 5;
            out.quality = RollQuality::Mid;
        } else {
            out.points = 2;
            out.quality = RollQuality::Weak;
        }
    }
    // 3. Spirit (+flat Spirit and % increased Spirit on Sceptres / Body Armours / Amulets)
    else if lower.contains("to spirit") || lower.contains("к духу") {
        if slot.is_body {
            // Body Armour Spirit rolls 30-61 (T5=43-47, T3=51-53, T1=58-61).
            if val >= 55.0 {
                out.points = 22;
                out.quality = RollQuality::Top;
            } else if val >= 48.0 {
                out.points = 16;
                out.quality = RollQuality::Good;
            } else if val >= 38.0 {
                out.points = 11;
                out.quality = RollQuality::Mid;
            } else {
                out.points = 6;
                out.quality = RollQuality::Mid;
            }
        } else if val >= 45.0 {
            out.points = 24;
            out.quality = RollQuality::Top;
        } else if val >= 30.0 {
            out.points = 16;
            out.quality = RollQuality::Good;
        } else {
            out.points = 8;
            out.quality = RollQuality::Mid;
        }
    } else if (lower.contains("increased spirit") || lower.contains("увеличение духа"))
        && val >= 15.0
    {
        // On Sceptres, local `% increased Spirit` is already reflected in total `item.spirit`.
        if slot.is_sceptre {
            out.points = 0;
            out.quality = RollQuality::Mid;
        } else if val >= 45.0 {
            out.points = 22;
            out.quality = RollQuality::Top;
        } else if val >= 28.0 {
            out.points = 15;
            out.quality = RollQuality::Good;
        } else {
            out.points = 8;
            out.quality = RollQuality::Mid;
        }
    }
    // 3b. Sceptre / Presence Ally Aura mods (evaluated as secondary minion/party buffs, NOT player-tier resists/cast speed)
    else if lower.contains("allies in your presence")
        || lower.contains("союзники в вашем присутствии")
        || lower.contains("союзников в вашем присутствии")
    {
        if lower.contains("damage") || lower.contains("урон") {
            if lower.contains("critical") || lower.contains("критическ") {
                if val >= 25.0 {
                    out.points = 12;
                    out.quality = RollQuality::Good;
                } else if val >= 15.0 {
                    out.points = 7;
                    out.quality = RollQuality::Mid;
                }
            } else if lower.contains("added") || lower.contains("добавляют") || lower.contains("добавленн") {
                if avg_range >= 24.0 {
                    out.points = 10;
                    out.quality = RollQuality::Good;
                } else if avg_range >= 9.0 {
                    out.points = 5;
                    out.quality = RollQuality::Mid;
                }
            } else if val >= 65.0 {
                out.points = 14;
                out.quality = RollQuality::Good;
            } else if val >= 40.0 {
                out.points = 10;
                out.quality = RollQuality::Good;
            } else if val >= 20.0 {
                out.points = 5;
                out.quality = RollQuality::Mid;
            }
        } else if lower.contains("attack speed")
            || lower.contains("cast speed")
            || lower.contains("скорости атаки")
            || lower.contains("скорости сотворения")
        {
            if val >= 18.0 {
                out.points = 13;
                out.quality = RollQuality::Good;
            } else if val >= 12.0 {
                out.points = 9;
                out.quality = RollQuality::Good;
            } else if val >= 6.0 {
                out.points = 5;
                out.quality = RollQuality::Mid;
            }
        } else if lower.contains("all elemental resistances")
            || lower.contains("сопротивлению всем стихиям")
            || lower.contains("resistance")
            || lower.contains("сопротивлен")
        {
            if val >= 14.0 {
                out.points = 10;
                out.quality = RollQuality::Good;
            } else if val >= 9.0 {
                out.points = 6;
                out.quality = RollQuality::Mid;
            }
        } else if lower.contains("critical") || lower.contains("критическ") {
            if val >= 30.0 {
                out.points = 10;
                out.quality = RollQuality::Good;
            } else if val >= 18.0 {
                out.points = 6;
                out.quality = RollQuality::Mid;
            }
        } else if lower.contains("regenerate")
            || lower.contains("регенерируют")
            || lower.contains("life")
            || lower.contains("здоров")
        {
            if val >= 22.0 {
                out.points = 9;
                out.quality = RollQuality::Good;
            } else if val >= 10.0 {
                out.points = 5;
                out.quality = RollQuality::Mid;
            }
        }
    }
    // 4. All Elemental Resistances
    else if lower.contains("all elemental resistances")
        || lower.contains("сопротивлению всем стихиям")
    {
        out.res_contrib = val * 3.0;
        if val >= 14.0 {
            out.points = 22;
            out.quality = RollQuality::Top;
        } else if val >= 9.0 {
            out.points = 14;
            out.quality = RollQuality::Good;
        } else {
            out.points = 7;
            out.quality = RollQuality::Mid;
        }
    }
    // 5. Chaos Resistance (premium in PoE 2; even T5 7-14% is useful)
    else if (lower.contains("chaos") || lower.contains("хаосу"))
        && (lower.contains("resistance") || lower.contains("сопротивлению"))
    {
        out.res_contrib = val * 1.4;
        if val >= 23.0 {
            out.points = 20;
            out.quality = RollQuality::Top;
        } else if val >= 15.0 {
            out.points = 13;
            out.quality = RollQuality::Good;
        } else if val >= 7.0 {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    }
    // 5b. Belt Charm Slots (3 slots = rare Top roll; 2 slots = common Mid base)
    else if lower.contains("charm slot")
        || (lower.contains("ячейк") && lower.contains("оберег"))
    {
        if val >= 3.0 {
            out.points = 22;
            out.quality = RollQuality::Top;
        } else if val >= 2.0 {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    }
    // 5c. Immunity base implicits (e.g. Adorned Coat "You are Immune to Bleeding")
    else if lower.contains("immune to ") || lower.contains("иммунитет к ") {
        out.points = 10;
        out.quality = RollQuality::Good;
    }
    // 6. Single Elemental Resistance (scaled by ilvl)
    else if lower.contains("resistance") || lower.contains("сопротивлению") {
        out.res_contrib = val;
        if val >= (35.0 * scale).max(16.0) {
            out.points = 17;
            out.quality = RollQuality::Top;
        } else if val >= (26.0 * scale).max(12.0) {
            out.points = 12;
            out.quality = RollQuality::Good;
        } else if val >= (16.0 * scale).max(8.0) {
            out.points = 6;
            out.quality = RollQuality::Mid;
        } else {
            out.points = 1;
            out.quality = RollQuality::Weak;
        }
    }
    // 7. Maximum Life (scaled by ilvl; endgame Body Armour caps at 250 HP vs 159 on gloves/boots/helmets)
    else if lower.contains("maximum life") || lower.contains("максимуму здоровья") {
        out.life_contrib = val;
        let (top_t, good_t, mid_t) = if slot.is_body && scale >= 0.85 {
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
        if val >= top_t {
            out.points = 20;
            out.quality = RollQuality::Top;
        } else if val >= good_t {
            out.points = 14;
            out.quality = RollQuality::Good;
        } else if val >= mid_t {
            out.points = 7;
            out.quality = RollQuality::Mid;
        } else {
            out.points = 2;
            out.quality = RollQuality::Weak;
        }
    }
    // 7b. Maximum Mana (strong in PoE 2 for Archmage / MoM / Caster gear, Rings, Amulets, ES armour;
    // on pure Armour/Evasion melee gear it is only minor utility; 2H Staves roll up to 328 Mana).
    else if (lower.contains("maximum mana") || lower.contains("максимуму маны"))
        && (slot.is_ring || slot.is_amulet || slot.is_caster || slot.is_armour_slot)
    {
        if (slot.is_armour_slot && !slot.has_base_es) || slot.is_sceptre {
            if val >= (90.0 * scale).max(40.0) {
                out.points = 5;
                out.quality = RollQuality::Mid;
            }
        } else if slot.poe2db_slot == Some("staff") {
            if val >= (240.0 * scale).max(95.0) {
                out.points = 16;
                out.quality = RollQuality::Top;
            } else if val >= (170.0 * scale).max(65.0) {
                out.points = 10;
                out.quality = RollQuality::Good;
            } else if val >= (100.0 * scale).max(40.0) {
                out.points = 5;
                out.quality = RollQuality::Mid;
            }
        } else if val >= (125.0 * scale).max(55.0) {
            out.points = 16;
            out.quality = RollQuality::Top;
        } else if val >= (85.0 * scale).max(40.0) {
            out.points = 10;
            out.quality = RollQuality::Good;
        } else if val >= (55.0 * scale).max(25.0) {
            out.points = 4;
            out.quality = RollQuality::Mid;
        }
    }
    // 8. Item Rarity (IIR — strong PoE 2 endgame stat)
    else if lower.contains("rarity of items found") || lower.contains("редкости найденных предметов")
    {
        if val >= 25.0 {
            out.points = 19;
            out.quality = RollQuality::Top;
        } else if val >= 15.0 {
            out.points = 12;
            out.quality = RollQuality::Good;
        } else if val >= 7.0 {
            out.points = 5;
            out.quality = RollQuality::Mid;
        }
    }
    // 9. Attack / Cast Speed (slot-aware: weapon tDPS, gloves T1/T2, jewels, general)
    else if lower.contains("attack speed")
        || lower.contains("cast speed")
        || lower.contains("скорости атаки")
        || lower.contains("скорости сотворения")
    {
        if slot.is_weapon && (lower.contains("attack speed") || lower.contains("скорости атаки")) {
            if val >= 18.0 {
                out.points = 6;
                out.quality = RollQuality::Good;
            } else if val >= 10.0 {
                out.points = 3;
                out.quality = RollQuality::Mid;
            }
        } else if slot.is_jewel {
            // PoE 2 Jewels roll 2-4% Attack/Cast Speed: 4% is a 100% max roll.
            if val >= 4.0 {
                out.points = 16;
                out.quality = RollQuality::Top;
            } else if val >= 3.0 {
                out.points = 11;
                out.quality = RollQuality::Good;
            } else if val >= 2.0 {
                out.points = 6;
                out.quality = RollQuality::Mid;
            }
        } else if slot.is_caster
            && (lower.contains("cast speed") || lower.contains("скорости сотворения"))
        {
            // 2H Staves roll up to ~52% Cast Speed (30% is T4); 1H Wands/Foci roll 9-34%.
            let (top_cs, good_cs, mid_cs) = if slot.poe2db_slot == Some("staff") {
                (42.0, 32.0, 22.0)
            } else {
                (25.0, 18.0, 12.0)
            };
            if val >= top_cs {
                out.points = 19;
                out.quality = RollQuality::Top;
            } else if val >= good_cs {
                out.points = 13;
                out.quality = RollQuality::Good;
            } else if val >= mid_cs {
                out.points = 6;
                out.quality = RollQuality::Mid;
            } else if val >= 6.0 {
                out.points = 2;
                out.quality = RollQuality::Weak;
            }
        } else if slot.is_gloves {
            if val >= 11.0 {
                out.points = 20;
                out.quality = RollQuality::Top;
            } else if val >= 8.0 {
                out.points = 14;
                out.quality = RollQuality::Good;
            } else if val >= 5.0 {
                out.points = 7;
                out.quality = RollQuality::Mid;
            }
        } else if val >= 14.0 {
            out.points = 18;
            out.quality = RollQuality::Top;
        } else if val >= 9.0 {
            out.points = 12;
            out.quality = RollQuality::Good;
        } else if val >= 5.0 {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    }
    // 10. Critical Chance / Damage Bonus (exclude defensive "reduced extra damage from critical hits")
    else if (lower.contains("critical") || lower.contains("критическ"))
        && !lower.contains("reduced")
        && !lower.contains("уменьшение")
        && !lower.contains("по вам")
        && !lower.contains("taken")
    {
        let is_base_crit = lower.contains('+') && val <= 5.0;
        let is_spell_crit_chance = (lower.contains("for spells") || lower.contains("для чар"))
            && (lower.contains("chance") || lower.contains("шанс"));
        let is_spell_crit_bonus = (lower.contains("for spells") || lower.contains("для чар"))
            && (lower.contains("bonus") || lower.contains("бонус"));
        let (top_t, good_t) = if slot.is_jewel {
            (14.0, 9.0)
        } else if is_spell_crit_chance && slot.poe2db_slot == Some("staff") {
            // 2H Staff Spell Crit Chance rolls up to 109% (T1 90-109, T2 80-89, T3 70-79)
            (80.0, 58.0)
        } else if is_spell_crit_bonus && slot.poe2db_slot == Some("staff") {
            // 2H Staff Spell Crit Damage Bonus rolls up to 68% (T1 55-68, T2 46-54, T3 37-45, T4 30-36)
            (48.0, 34.0)
        } else if is_spell_crit_chance && slot.poe2db_slot == Some("wand") {
            // Wand Spell Crit Chance rolls up to 73% (T1 60-73, T2 54-59, T3 47-53, T4 40-46, T5 34-39)
            (54.0, 40.0)
        } else if is_spell_crit_chance && slot.poe2db_slot == Some("focus") {
            // Focus Spell Crit Chance rolls up to 60% (T1 54-60, T2 47-53, T3 40-46)
            (47.0, 36.0)
        } else {
            (28.0, 15.0)
        };
        if (is_base_crit && val >= 1.5) || val >= top_t {
            out.points = 17;
            out.quality = RollQuality::Top;
        } else if (is_base_crit && val >= 0.8) || val >= good_t {
            out.points = 11;
            out.quality = RollQuality::Good;
        } else {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    }
    // 10b. Bow Additional Arrow / Extra Projectile (high-value Bow suffix & Ulaman Desecrated)
    else if lower.contains("additional arrow")
        || lower.contains("additional projectile")
        || lower.contains("дополнительный снаряд")
        || lower.contains("дополнительных снаряд")
        || lower.contains("дополнительную стрелу")
        || lower.contains("дополнительных стрел")
        || lower.contains("дополнительные стрел")
    {
        let is_chance_mod = lower.contains("chance") || lower.contains("шанс");
        if val >= 100.0
            || (!is_chance_mod
                && (lower.contains("fire an additional")
                    || lower.contains("выпускают дополнительную")
                    || lower.contains("выпускают дополнительных")))
        {
            out.points = 20;
            out.quality = RollQuality::Top;
        } else if val >= 50.0
            || (is_chance_mod
                && val >= 10.0
                && (lower.contains("2 additional") || lower.contains("два дополнительных")))
        {
            out.points = 14;
            out.quality = RollQuality::Good;
        } else {
            out.points = 7;
            out.quality = RollQuality::Mid;
        }
    }
    // 10c. Gain #% of Damage as Extra Fire/Cold/Lightning/Chaos (premier PoE 2 caster & weapon stat;
    // 2H Staves roll up to ~65%, while 1H Wands roll 13-30%).
    else if (lower.contains("gain") && lower.contains("as extra"))
        || lower.contains("в виде дополнительного урона")
    {
        let (top_t, good_t, mid_t) = if slot.is_jewel {
            (8.0, 5.0, 3.0)
        } else if slot.poe2db_slot == Some("staff") {
            (55.0, 42.0, 25.0)
        } else {
            (25.0, 20.0, 12.0)
        };
        if val >= top_t {
            out.points = 20;
            out.quality = RollQuality::Top;
        } else if val >= good_t {
            out.points = 13;
            out.quality = RollQuality::Good;
        } else if val >= mid_t {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    }
    // 10c. Minion & Presence aura damage/life (Sceptres, Minion Helms, Amulets, Jewels)
    else if (lower.contains("minion") || lower.contains("allies in your presence") || lower.contains("приспешник") || lower.contains("союзники в вашем присутствии"))
        && (lower.contains("damage") || lower.contains("урон") || lower.contains("life") || lower.contains("здоров"))
    {
        let (top_t, good_t) = if slot.is_jewel { (14.0, 9.0) } else { (40.0, 22.0) };
        if val >= top_t {
            out.points = 18;
            out.quality = RollQuality::Top;
        } else if val >= good_t {
            out.points = 12;
            out.quality = RollQuality::Good;
        } else if val >= 6.0 {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    }
    // 11. Weapon damage mods (% phys, flat added damage) & Spell/Elemental damage
    // On attack weapons, local % phys and flat added damage are ALREADY counted inside `Weapon tDPS`.
    else if lower.contains("increased physical damage")
        || lower.contains("увеличение физического урона")
    {
        if slot.is_weapon {
            out.points = 0;
            out.quality = if m.tier.is_some_and(|t| t >= 6) || val < 45.0 {
                RollQuality::Weak
            } else {
                RollQuality::Mid
            };
        } else if val >= if slot.is_jewel { 14.0 } else { 30.0 } {
            out.points = 16;
            out.quality = RollQuality::Top;
        } else if val >= if slot.is_jewel { 9.0 } else { 15.0 } {
            out.points = 10;
            out.quality = RollQuality::Good;
        }
    } else if lower.contains("adds ") || lower.contains("добавляет ") {
        if slot.is_weapon {
            out.points = 0;
            out.quality = if m.tier.is_some_and(|t| t >= 6) || avg_range < 18.0 {
                RollQuality::Weak
            } else {
                RollQuality::Mid
            };
        } else if avg_range >= (22.0 * scale).max(8.0) {
            out.points = 17;
            out.quality = RollQuality::Top;
        } else if avg_range >= (14.0 * scale).max(5.0) {
            out.points = 12;
            out.quality = RollQuality::Good;
        } else if avg_range >= (7.0 * scale).max(3.0) {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    } else if lower.contains("spell damage")
        || lower.contains("урона от чар")
        || lower.contains("damage with bow skills")
        || lower.contains("урона умениями лука")
        || lower.contains("projectile damage")
        || lower.contains("урона от снарядов")
        || lower.contains("elemental damage with attack")
        || lower.contains("урона от стихий от атак")
        || lower.contains("урона от стихий от умений атак")
        || (!slot.is_weapon
            && (lower.contains("increased")
                || lower.contains("увеличение")
                || lower.contains("повышение"))
            && (lower.contains("damage") || lower.contains("урон"))
            && !lower.contains("taken")
            && !lower.contains("получаем"))
    {
        let is_niche_jewel_dmg = slot.is_jewel
            && [
                "parry",
                "парирован",
                "warcry",
                "боевыми кличами",
                "banner",
                "знамен",
                "знамён",
                "hazard",
                "помех",
                "fragment",
                "фрагмент",
                "shapeshifted",
                "превращен",
                "sand",
                "песчан",
                "totem",
                "тотем",
                "thorns",
                "шипами",
                "trap",
                "ловуш",
            ]
            .iter()
            .any(|kw| lower.contains(kw));
        if is_niche_jewel_dmg {
            out.points = 4;
            out.quality = RollQuality::Mid;
        } else {
            let (top_t, good_t) = if slot.is_jewel {
                (12.0, 8.0)
            } else if slot.is_two_hand_attack {
                (95.0, 60.0)
            } else if slot.is_weapon {
                (75.0, 48.0)
            } else if slot.is_caster {
                (65.0, 38.0)
            } else {
                (35.0, 20.0)
            };
            if val >= top_t {
                out.points = if slot.is_jewel { 16 } else { 18 };
                out.quality = RollQuality::Top;
            } else if val >= good_t {
                out.points = if slot.is_jewel && val < 10.0 { 10 } else { 13 };
                out.quality = RollQuality::Good;
            } else if val >= (if slot.is_weapon { 30.0 } else { 4.0 }) {
                out.points = 7;
                out.quality = RollQuality::Mid;
            } else if slot.is_weapon {
                out.points = 0;
                out.quality = RollQuality::Weak;
            }
        }
    }
    // 11b. Block chance / Mana Regeneration / Armour applies to Elemental Damage / Deflection / Cooldown / Projectile Speed
    else if (lower.contains("projectile speed") || lower.contains("скорости снарядов"))
        && (slot.is_quiver || slot.is_weapon)
    {
        if val >= 32.0 {
            out.points = 16;
            out.quality = RollQuality::Top;
        } else if val >= 22.0 {
            out.points = 12;
            out.quality = RollQuality::Good;
        } else if val >= 12.0 {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    } else if lower.contains("deflection rating") || lower.contains("рейтинг отражения") {
        if val >= 18.0 {
            out.points = 10;
            out.quality = RollQuality::Good;
        } else if val >= 10.0 {
            out.points = 5;
            out.quality = RollQuality::Mid;
        }
    } else if lower.contains("cooldown recovery") || lower.contains("восстановления перезарядки") {
        if val >= 20.0 {
            out.points = 12;
            out.quality = RollQuality::Good;
        } else if val >= 12.0 {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    } else if (lower.contains("armour") && lower.contains("elemental damage"))
        || (lower.contains("брони") && lower.contains("урону от стихий"))
    {
        if val >= 28.0 {
            out.points = 7;
            out.quality = RollQuality::Mid;
        } else if val >= 15.0 {
            out.points = 4;
            out.quality = RollQuality::Mid;
        }
    } else if lower.contains("block chance")
        || lower.contains("шанса блока")
        || lower.contains("шансу блока")
    {
        if val >= if slot.is_jewel { 12.0 } else { 35.0 } {
            out.points = 14;
            out.quality = RollQuality::Good;
        } else if val >= 5.0 {
            out.points = 8;
            out.quality = RollQuality::Mid;
        }
    } else if lower.contains("mana regeneration") || lower.contains("регенерации маны") {
        // Hybrid Mana Regen + Light Radius caps around 22%; on Sceptres Mana Regen is secondary to Minion/Spirit/Allies.
        // On Amulets/Rings/Caster gear, Mana Regen is a utility suffix (max +10 Good, not a +16 chase driver).
        if m.is_hybrid || slot.is_sceptre {
            if val >= 10.0 {
                out.points = 6;
                out.quality = RollQuality::Mid;
            }
        } else if val >= if slot.is_jewel { 12.0 } else { 45.0 } {
            out.points = 10;
            out.quality = RollQuality::Good;
        } else if val >= if slot.is_jewel { 6.0 } else { 20.0 } {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    }
    // Physical Attack Life / Mana Leech (valuable sustain on Gloves, Rings, Attack Weapons)
    else if (lower.contains("leech") && (lower.contains("as life") || lower.contains("as mana")))
        || lower.contains("похищается")
    {
        if val >= 7.0 {
            out.points = 10;
            out.quality = RollQuality::Good;
        } else if val >= 4.0 {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    }
    // Life / Mana gained on Kill (useful sustain on Quivers, minor utility filler on other slots)
    else if (lower.contains("life on kill")
        || lower.contains("mana on kill")
        || lower.contains("per enemy killed")
        || lower.contains("за каждого убитого"))
        && (lower.contains("life")
            || lower.contains("mana")
            || lower.contains("здоровья")
            || lower.contains("маны"))
    {
        if slot.is_quiver && (val >= 40.0 || (val >= 18.0 && (lower.contains("mana") || lower.contains("маны")))) {
            out.points = 8;
            out.quality = RollQuality::Mid;
        } else if val >= 15.0 {
            out.points = 4;
            out.quality = RollQuality::Mid;
        }
    }
    // 11c. Global Defences / Global Armour, Evasion and Energy Shield (Essence / Crafted prefix)
    else if (lower.contains("global") || lower.contains("глобальн"))
        && (lower.contains("defences")
            || lower.contains("защит")
            || (lower.contains("armour") && lower.contains("energy shield"))
            || (lower.contains("брони") && lower.contains("энергетического щита")))
    {
        if val >= 20.0 {
            out.points = 12;
            out.quality = RollQuality::Good;
        } else if val >= 10.0 {
            out.points = 7;
            out.quality = RollQuality::Mid;
        }
    }
    // 12. Energy Shield (on armour pieces local ES rolls are already reflected in total ES)
    else if lower.contains("energy shield") || lower.contains("энергетического щита") {
        let _ = base_es_scored;
        if slot.is_armour_slot {
            out.points = 0;
            out.quality = RollQuality::Mid;
        } else {
            let (top_t, good_t, mid_t) = if slot.is_jewel {
                (15.0, 10.0, 6.0)
            } else {
                (65.0, 35.0, 18.0)
            };
            if val >= top_t {
                out.points = 16;
                out.quality = RollQuality::Top;
            } else if val >= good_t {
                out.points = 10;
                out.quality = RollQuality::Good;
            } else if val >= mid_t {
                out.points = 5;
                out.quality = RollQuality::Mid;
            }
        }
    }
    // 12b. Local Armour / Evasion rolls on armour pieces (already reflected in total AR/EV chip;
    // mark T1-T3 as neutral Mid instead of Weak so Craft Diff never calls T2 "+260 Armour" a dead mod)
    // and global % Armour / % Evasion rolls on Jewels (e.g. 17% increased Evasion Rating on Emerald).
    else if (slot.is_armour_slot || slot.is_jewel)
        && (lower.contains("armour")
            || lower.contains("evasion")
            || lower.contains("брон")
            || lower.contains("уклонен"))
        && !lower.contains("reduced")
        && !lower.contains("уменьш")
    {
        if slot.is_jewel {
            if val >= 15.0 {
                out.points = 12;
                out.quality = RollQuality::Good;
            } else if val >= 9.0 {
                out.points = 7;
                out.quality = RollQuality::Mid;
            }
        } else {
            out.points = 0;
            out.quality = if m.tier.is_some_and(|t| t <= 3) {
                RollQuality::Mid
            } else {
                RollQuality::Weak
            };
        }
    }
    // 12c. Jewel offensive Ailment scaling (Shock magnitude/chance, Freeze/Electrocute buildup)
    else if slot.is_jewel
        && (lower.contains("magnitude of shock")
            || lower.contains("силы накладываемого вами шока")
            || lower.contains("силы шока"))
    {
        if val >= 12.0 {
            out.points = 11;
            out.quality = RollQuality::Good;
        } else if val >= 8.0 {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    } else if slot.is_jewel
        && (lower.contains("chance to shock")
            || lower.contains("шанса наложения шока")
            || lower.contains("freeze buildup")
            || lower.contains("накопления заморозки")
            || lower.contains("electrocute buildup")
            || lower.contains("накопления электризации"))
    {
        if val >= 12.0 {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    }
    // 13. All Attributes / Single High Attribute
    else if lower.contains("all attributes") || lower.contains("всем характеристикам") {
        if val >= 21.0 {
            out.points = 16;
            out.quality = RollQuality::Top;
        } else if val >= 14.0 {
            out.points = 11;
            out.quality = RollQuality::Good;
        } else {
            out.points = 5;
            out.quality = RollQuality::Mid;
        }
    } else if lower.contains("to strength")
        || lower.contains("to dexterity")
        || lower.contains("to intelligence")
        || lower.contains("к силе")
        || lower.contains("к ловкости")
        || lower.contains("к интеллекту")
    {
        if slot.is_sceptre {
            if val >= 25.0 {
                out.points = 5;
                out.quality = RollQuality::Mid;
            }
        } else if val >= 30.0 {
            out.points = 12;
            out.quality = RollQuality::Good;
        } else if val >= 18.0 {
            out.points = 6;
            out.quality = RollQuality::Mid;
        }
    }
    // 14. Additional arrow / projectile / curse (rare high-impact mods)
    else if lower.contains("additional arrow")
        || lower.contains("дополнительную стрелу")
        || lower.contains("additional curse")
        || lower.contains("дополнительное проклятие")
    {
        out.points = 16;
        out.quality = RollQuality::Top;
    }

    // Small tier boost when Ctrl+Alt+C confirms T1/T2 roll on a meaningful mod
    // (Skip on Jewels because every Jewel affix is single-tier "T1" in PoE 2.
    // Skip Mid -> Good promotion on hybrid lines like T1 +44 Life / 20% Mana Regen so small hybrid caps aren't inflated.)
    if out.points > 0 && !slot.is_jewel {
        if m.tier == Some(1) {
            if out.points >= 11 {
                out.points += 3;
                out.quality = RollQuality::Top;
            } else if out.points >= 6 && !m.is_hybrid {
                out.points += 2;
                if out.quality == RollQuality::Mid {
                    out.quality = RollQuality::Good;
                }
            }
        } else if m.tier == Some(2)
            && !m.is_hybrid
            && matches!(out.quality, RollQuality::Mid | RollQuality::Good)
        {
            out.points += 2;
            if out.quality == RollQuality::Mid && out.points >= 10 {
                out.quality = RollQuality::Good;
            }
        }
    }

    out
}

/// Parses `(lo, hi)` numeric bounds from a captured `Ctrl+Alt+C` range string like `"10-20"`.
pub(crate) fn parse_roll_range_bounds(range: Option<&str>) -> (Option<f64>, Option<f64>) {
    let Some(r) = range else {
        return (None, None);
    };
    let first = r.split('/').next().unwrap_or(r).trim();
    let Some((lo_s, hi_s)) = first.split_once('-') else {
        return (None, None);
    };
    match (lo_s.trim().parse::<f64>(), hi_s.trim().parse::<f64>()) {
        (Ok(lo), Ok(hi)) => {
            if hi >= lo {
                (Some(lo), Some(hi))
            } else {
                (Some(hi), Some(lo))
            }
        }
        _ => (None, None),
    }
}

#[derive(Debug, Default)]
pub(crate) struct RollBarMeta {
    pub roll_pct: Option<u8>,
    pub min_value: Option<f64>,
    pub max_value: Option<f64>,
    pub tier_bands: Vec<super::TierBand>,
    pub is_avg_bounds: bool,
}

fn build_tier_bands(
    raw: &[crate::parser::poe2db::Poe2DbTier],
    eff_min: f64,
    eff_cap: f64,
) -> Vec<super::TierBand> {
    if raw.len() < 2 || eff_cap <= eff_min {
        return Vec::new();
    }
    let span = (eff_cap - eff_min).max(1.0);
    let n = raw.len();
    let mut boundaries = Vec::with_capacity(n + 1);
    boundaries.push(0u8);
    for i in 1..n {
        let prev = raw[i - 1];
        let cur = raw[i];
        let mid = if cur.lo >= prev.hi {
            (prev.hi + cur.lo) / 2.0
        } else {
            cur.lo
        };
        let pct = (((mid - eff_min) / span) * 100.0).round().clamp(1.0, 99.0) as u8;
        let clamped = pct.max(*boundaries.last().unwrap_or(&0));
        boundaries.push(clamped);
    }
    boundaries.push(100u8);

    raw.iter()
        .enumerate()
        .map(|(i, t)| super::TierBand {
            tier: (n - i).min(255) as u8,
            start_pct: boundaries[i],
            end_pct: boundaries[i + 1],
            lo: t.lo,
            hi: t.hi,
            ilvl: t.ilvl,
        })
        .collect()
}

/// Computes roll-bar position, global min/max bounds, and subtle `poe2db` tier cuts for a mod row.
/// Shows where the rolled value sits across the full game range (lowest tier -> T1 ceiling)
/// on this slot, e.g. +32% Cold Res in `6–45` -> `roll_pct: 67, min: 6, max: 45`.
/// For dual-value flat damage (`Adds X to Y`), computes average damage against `poe2db` average bounds.
/// On Jewels (all mods are single-tier T1), uses the exact `(min-max)` roll range directly.
pub(crate) fn estimate_mod_roll_bar(m: &ItemMod, slot: &SlotContext) -> RollBarMeta {
    // Jewels and base Implicits have a single fixed roll range: the Ctrl+Alt+C `(min-max)` range IS the full range.
    if slot.is_jewel || m.kind == crate::parser::ModKind::Implicit {
        let (lo, hi) = parse_roll_range_bounds(m.roll_range.as_deref());
        if m.roll_pct.is_some() || (lo.is_some() && hi.is_some()) {
            return RollBarMeta {
                roll_pct: m.roll_pct,
                min_value: lo,
                max_value: hi,
                ..Default::default()
            };
        }
        return RollBarMeta::default();
    }
    let lower = m.text.to_lowercase();
    let is_thorns = lower.contains("thorns") || lower.contains("шипами");
    let single_val = if is_thorns && m.values.len() >= 2 {
        (m.values[0] + m.values[1]) / 2.0
    } else {
        m.values.first().copied().unwrap_or(0.0)
    };

    // Prefer embedded poe2db.tw per-slot bounds; fall back to hand-tuned ranges below.
    if let Some(slot_key) = slot.poe2db_slot {
        if let Some(info) = crate::parser::poe2db::lookup_mod(slot_key, &m.text, m.is_hybrid) {
            let val = if info.is_dual && m.values.len() >= 2 {
                (m.values[0] + m.values[1]) / 2.0
            } else {
                single_val
            };
            if let (Some(min_v), Some(cap)) = (info.min, info.max) {
                if val > 0.0 && cap > min_v {
                    let eff_min = min_v.min(val);
                    let eff_cap = cap.max(val);
                    let span = (eff_cap - eff_min).max(1.0);
                    let mut pct =
                        (((val - eff_min) / span) * 100.0).round().clamp(5.0, 100.0) as u8;
                    if m.tier == Some(1) && info.tiers > 1 && eff_cap > 5.0 {
                        let within = m.roll_pct.unwrap_or(50) as u16;
                        let t1_floor = (88 + (within * 12) / 100).min(100) as u8;
                        pct = pct.max(t1_floor);
                    }
                    return RollBarMeta {
                        roll_pct: Some(pct),
                        min_value: Some(eff_min),
                        max_value: Some(eff_cap),
                        tier_bands: build_tier_bands(info.tier_bands, eff_min, eff_cap),
                        is_avg_bounds: info.is_dual,
                    };
                }
            } else if info.tiers >= 1 && m.tier.is_some() {
                let t = m.tier.unwrap_or(1) as u32;
                let total = info.tiers.max(t);
                let within = m.roll_pct.unwrap_or(50) as f64 / 100.0;
                let band_hi = 100.0 * (total - t + 1) as f64 / total as f64;
                let band_lo = 100.0 * (total - t) as f64 / total as f64;
                let pct = (band_lo + (band_hi - band_lo) * within)
                    .round()
                    .clamp(4.0, 100.0) as u8;
                return RollBarMeta {
                    roll_pct: Some(pct),
                    ..Default::default()
                };
            }
        }
    }

    let val = single_val;

    let known_bounds: Option<(f64, f64)> = if (lower.contains("level of all") && lower.contains("skill"))
        || (lower.contains("уровн")
            && (lower.contains("умени") || lower.contains("чар") || lower.contains("навык")))
    {
        let hi = if slot.is_two_hand_attack
            || (slot.is_caster && (lower.contains("staff") || (!slot.is_armour_slot && val >= 5.0)))
        {
            7.0
        } else if slot.is_weapon || slot.is_caster {
            5.0
        } else if slot.is_amulet || slot.is_quiver {
            3.0
        } else {
            2.0
        };
        Some((1.0, hi))
    } else if lower.contains("movement speed") || lower.contains("скорости передвижения") {
        Some((10.0, 35.0))
    } else if lower.contains("to spirit") || lower.contains("к духу") {
        Some((15.0, if slot.is_amulet { 50.0 } else { 60.0 }))
    } else if lower.contains("increased spirit") || lower.contains("увеличение духа") {
        Some((15.0, 60.0))
    } else if lower.contains("all elemental resistances")
        || lower.contains("сопротивлению всем стихиям")
    {
        Some((4.0, if slot.is_ring { 16.0 } else { 20.0 }))
    } else if (lower.contains("chaos") || lower.contains("хаосу"))
        && (lower.contains("resistance") || lower.contains("сопротивлению"))
    {
        Some((7.0, 27.0))
    } else if lower.contains("charm slot")
        || (lower.contains("ячейк") && lower.contains("оберег"))
    {
        Some((1.0, 3.0))
    } else if lower.contains("resistance") || lower.contains("сопротивлению") {
        Some((6.0, 45.0))
    } else if lower.contains("maximum life") || lower.contains("максимуму здоровья") {
        let hi = if slot.is_body || (slot.is_armour_slot && !slot.is_boots && !slot.is_gloves) {
            199.0
        } else if slot.is_belt {
            179.0
        } else {
            159.0
        };
        Some((10.0, hi))
    } else if lower.contains("maximum mana") || lower.contains("максимуму маны") {
        Some((15.0, if slot.is_caster || slot.is_body { 180.0 } else { 160.0 }))
    } else if lower.contains("rarity of items found") || lower.contains("редкости найденных предметов")
    {
        Some((6.0, 32.0))
    } else if lower.contains("attack speed")
        || lower.contains("cast speed")
        || lower.contains("скорости атаки")
        || lower.contains("скорости сотворения")
    {
        Some(if slot.is_jewel {
            (2.0, 7.0)
        } else if slot.is_weapon {
            (5.0, 25.0)
        } else if slot.is_caster {
            (5.0, 22.0)
        } else if slot.is_gloves || slot.is_quiver {
            (5.0, 16.0)
        } else {
            (5.0, 13.0)
        })
    } else if (lower.contains("armour") && lower.contains("elemental damage"))
        || (lower.contains("брони") && lower.contains("урону от стихий"))
    {
        Some((10.0, 40.0))
    } else if lower.contains("all attributes") || lower.contains("всем характеристикам") {
        Some((4.0, 25.0))
    } else if lower.contains("to strength")
        || lower.contains("to dexterity")
        || lower.contains("to intelligence")
        || lower.contains("к силе")
        || lower.contains("к ловкости")
        || lower.contains("к интеллекту")
    {
        Some((5.0, 33.0))
    } else if (lower.contains("increased")
        || lower.contains("увеличение")
        || lower.contains("повышение"))
        && (lower.contains("armour")
            || lower.contains("evasion")
            || lower.contains("energy shield")
            || lower.contains("брон")
            || lower.contains("уклонен")
            || lower.contains("энергетического щита"))
    {
        Some((10.0, if slot.is_jewel { 20.0 } else { 110.0 }))
    } else if lower.contains("to armour")
        || lower.contains("to evasion")
        || lower.contains("к броне")
        || lower.contains("к уклонению")
    {
        Some((10.0, if slot.is_body { 400.0 } else { 200.0 }))
    } else if lower.contains("maximum energy shield")
        || lower.contains("максимуму энергетического щита")
    {
        Some((8.0, if slot.is_body { 140.0 } else { 90.0 }))
    } else if lower.contains("increased physical damage")
        || lower.contains("увеличение физического урона")
    {
        Some(if slot.is_weapon {
            (20.0, 179.0)
        } else if slot.is_jewel {
            (5.0, 20.0)
        } else {
            (10.0, 40.0)
        })
    } else if (lower.contains("gain") && lower.contains("as extra"))
        || lower.contains("в виде дополнительного урона")
    {
        Some((5.0, if slot.is_two_hand_attack || (slot.is_caster && val > 32.0) { 55.0 } else { 30.0 }))
    } else if (lower.contains("critical") || lower.contains("критическ"))
        && !lower.contains("reduced")
        && !lower.contains("уменьшение")
        && !lower.contains("по вам")
        && !lower.contains("taken")
    {
        let is_base_crit = lower.contains('+') && val <= 5.0;
        Some(if is_base_crit {
            (0.5, 5.0)
        } else if slot.is_jewel {
            (5.0, 20.0)
        } else {
            (10.0, 45.0)
        })
    } else if lower.contains("spell damage")
        || lower.contains("урона от чар")
        || lower.contains("damage with bow skills")
        || lower.contains("урона умениями лука")
        || lower.contains("projectile damage")
        || lower.contains("урона от снарядов")
        || lower.contains("elemental damage with attack")
        || lower.contains("урона от стихий от атак")
        || lower.contains("урона от стихий от умений атак")
    {
        Some(if slot.is_jewel {
            (5.0, 20.0)
        } else if slot.is_caster {
            (15.0, 110.0)
        } else {
            (10.0, 45.0)
        })
    } else if lower.contains("accuracy") || lower.contains("меткости") {
        // Hybrid Light Radius + Accuracy rolls have low values at T1-T3; avoid comparing them against the 600 pure-suffix cap.
        if m.tier.is_some_and(|t| t <= 3) && val < 100.0 {
            None
        } else {
            Some((20.0, if slot.is_weapon { 600.0 } else { 350.0 }))
        }
    } else if lower.contains("stun threshold") || lower.contains("порогу оглушения") {
        Some((7.0, 240.0))
    } else if lower.contains("thorns") || lower.contains("шипами") {
        Some((4.0, 92.0))
    } else if lower.contains("mana regeneration") || lower.contains("регенерации маны") {
        Some((10.0, 70.0))
    } else if (lower.contains("regenerat") && lower.contains("life"))
        || (lower.contains("регенерация") && lower.contains("здоровья"))
    {
        Some((2.0, 45.0))
    } else if lower.contains("projectile speed") || lower.contains("скорости снарядов") {
        Some((10.0, 45.0))
    } else if lower.contains("deflection rating") || lower.contains("рейтинг отражения") {
        Some((6.0, 25.0))
    } else if lower.contains("cooldown recovery") || lower.contains("восстановления перезарядки") {
        Some((10.0, 35.0))
    } else if lower.contains("leech") || lower.contains("похищается") {
        Some((3.0, 9.9))
    } else if lower.contains("life on kill")
        || (lower.contains("life") && lower.contains("per enemy killed"))
        || (lower.contains("здоровья") && lower.contains("убитого"))
    {
        Some((5.0, 70.0))
    } else if lower.contains("mana on kill")
        || (lower.contains("mana") && lower.contains("per enemy killed"))
        || (lower.contains("маны") && lower.contains("убитого"))
    {
        Some((3.0, 35.0))
    } else if lower.contains("block chance")
        || lower.contains("шанса блока")
        || lower.contains("шансу блока")
    {
        Some((5.0, 30.0))
    } else if lower.contains("attribute requirements") || lower.contains("требований к характеристикам")
    {
        Some((15.0, 35.0))
    } else if (lower.contains("critical") || lower.contains("критическ"))
        && (lower.contains("reduced") || lower.contains("уменьшение") || lower.contains("по вам"))
    {
        Some((15.0, 50.0))
    } else if (lower.contains("flask") || lower.contains("флакон"))
        && (lower.contains("recovery") || lower.contains("восстановл"))
    {
        Some((10.0, 40.0))
    } else if (lower.contains("flask") || lower.contains("флакон") || lower.contains("оберег") || lower.contains("charm"))
        && (lower.contains("charge") || lower.contains("заряд"))
    {
        Some((10.0, 35.0))
    } else if (lower.contains("recharge") || lower.contains("перезарядк"))
        && (lower.contains("energy shield") || lower.contains("энергетического щита"))
    {
        Some((10.0, 40.0))
    } else if (lower.contains("duration") && lower.contains("on you"))
        || (lower.contains("длительности") && lower.contains("на вас"))
    {
        Some((15.0, 55.0))
    } else if lower.contains("chance to")
        && (lower.contains("ignite")
            || lower.contains("shock")
            || lower.contains("freeze")
            || lower.contains("bleed")
            || lower.contains("poison"))
        || lower.contains("шанса наложения")
    {
        Some((15.0, 100.0))
    } else {
        None
    };

    if let Some((min_v, cap)) = known_bounds {
        if val > 0.0 && cap > min_v {
            let tier_hi = m
                .roll_range
                .as_deref()
                .and_then(|r| r.split('/').next())
                .and_then(|seg| seg.split('-').nth(1))
                .and_then(|s| s.trim().parse::<f64>().ok())
                .unwrap_or(0.0);
            let min_cap_from_tier = if tier_hi > 0.0 && m.tier.is_some_and(|t| t >= 2) {
                (tier_hi * 1.12).ceil()
            } else {
                tier_hi
            };
            let eff_min = min_v.min(val);
            let eff_cap = cap.max(val).max(min_cap_from_tier);
            let span = (eff_cap - eff_min).max(1.0);
            let mut pct = (((val - eff_min) / span) * 100.0).round().clamp(5.0, 100.0) as u8;
            if m.tier == Some(1) && eff_cap > 5.0 {
                let within = m.roll_pct.unwrap_or(50) as u16;
                let t1_floor = (88 + (within * 12) / 100).min(100) as u8;
                pct = pct.max(t1_floor);
            }
            return RollBarMeta {
                roll_pct: Some(pct),
                min_value: Some(eff_min),
                max_value: Some(eff_cap),
                ..Default::default()
            };
        }
    }

    // Desecrated (Abyss), Enchant, and single-tier Crafted/Essence mods outside `poe2db.normal`:
    // use their exact Ctrl+Alt+C `(lo-hi)` bounds and real roll_pct instead of an unlabeled bar.
    let (range_lo, range_hi) = parse_roll_range_bounds(m.roll_range.as_deref());
    if (m.kind == crate::parser::ModKind::Desecrated
        || m.kind == crate::parser::ModKind::Enchant
        || m.tier == Some(1))
        && (m.roll_pct.is_some() || (range_lo.is_some() && range_hi.is_some()))
    {
        return RollBarMeta {
            roll_pct: m.roll_pct,
            min_value: range_lo,
            max_value: range_hi,
            ..Default::default()
        };
    }

    // Fallback for any other mod when Ctrl+Alt+C provided its tier number (T1..T10+)
    if let Some(t) = m.tier {
        let (lo, hi): (u16, u16) = match t {
            1 => (88, 100),
            2 => (74, 87),
            3 => (60, 73),
            4 => (46, 59),
            5 => (34, 45),
            6 => (24, 33),
            7 => (15, 23),
            8 => (8, 14),
            _ => (4, 7),
        };
        let within = m.roll_pct.unwrap_or(50) as u16;
        let pct = (lo + ((hi - lo) * within) / 100).clamp(4, 100) as u8;
        return RollBarMeta {
            roll_pct: Some(pct),
            min_value: range_lo,
            max_value: range_hi,
            ..Default::default()
        };
    }

    RollBarMeta::default()
}
