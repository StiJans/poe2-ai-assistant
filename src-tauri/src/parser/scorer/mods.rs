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
        if val >= 3.0 {
            out.points = 32;
            out.quality = RollQuality::Top;
        } else if val >= 2.0 {
            out.points = 28;
            out.quality = RollQuality::Top;
        } else {
            out.points = 17;
            out.quality = RollQuality::Good;
        }
    }
    // 2. Movement Speed (mandatory on boots; 15% MS is already great in early acts)
    else if lower.contains("movement speed") || lower.contains("скорости передвижения") {
        out.ms_contrib = val;
        if val >= (30.0 * scale).max(15.0) {
            out.points = 28;
            out.quality = RollQuality::Top;
        } else if val >= (25.0 * scale).max(10.0) {
            out.points = 20;
            out.quality = RollQuality::Good;
        } else if val >= 10.0 {
            out.points = 11;
            out.quality = RollQuality::Mid;
        } else {
            out.points = 3;
            out.quality = RollQuality::Weak;
        }
    }
    // 3. Spirit (+flat Spirit and % increased Spirit on Sceptres / Body Armours)
    else if lower.contains("to spirit") || lower.contains("к духу") {
        if val >= 45.0 {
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
        if val >= 45.0 {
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
    // 7. Maximum Life (scaled by ilvl)
    else if lower.contains("maximum life") || lower.contains("максимуму здоровья") {
        out.life_contrib = val;
        if val >= (90.0 * scale).max(38.0) {
            out.points = 20;
            out.quality = RollQuality::Top;
        } else if val >= (65.0 * scale).max(26.0) {
            out.points = 14;
            out.quality = RollQuality::Good;
        } else if val >= (40.0 * scale).max(16.0) {
            out.points = 7;
            out.quality = RollQuality::Mid;
        } else {
            out.points = 2;
            out.quality = RollQuality::Weak;
        }
    }
    // 7b. Maximum Mana (strong in PoE 2 for Archmage / MoM / Caster gear, Rings, Amulets, Wands, Focus)
    else if (lower.contains("maximum mana") || lower.contains("максимуму маны"))
        && (slot.is_ring || slot.is_amulet || slot.is_caster || slot.is_armour_slot)
    {
        if val >= (125.0 * scale).max(55.0) {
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
        } else if val >= 9.0 {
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
            if val >= 5.0 {
                out.points = 16;
                out.quality = RollQuality::Top;
            } else if val >= 3.0 {
                out.points = 10;
                out.quality = RollQuality::Good;
            } else if val >= 2.0 {
                out.points = 5;
                out.quality = RollQuality::Mid;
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
    // 10. Critical Chance / Damage Bonus
    else if lower.contains("critical") || lower.contains("критического") {
        let is_base_crit = lower.contains('+') && val <= 5.0;
        let (top_t, good_t) = if slot.is_jewel {
            (14.0, 9.0)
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
    // 10b. Gain #% of Damage as Extra Fire/Cold/Lightning/Chaos (premier PoE 2 caster & weapon stat)
    else if (lower.contains("gain") && lower.contains("as extra"))
        || lower.contains("в виде дополнительного урона")
    {
        if val >= 22.0 {
            out.points = 22;
            out.quality = RollQuality::Top;
        } else if val >= 14.0 {
            out.points = 15;
            out.quality = RollQuality::Good;
        } else if val >= 7.0 {
            out.points = 8;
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
            out.quality = RollQuality::Mid;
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
            out.quality = RollQuality::Mid;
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
        || lower.contains("elemental damage with attacks")
        || lower.contains("урона от стихий от атак")
        || (!slot.is_weapon
            && (lower.contains("increased")
                || lower.contains("увеличение")
                || lower.contains("повышение"))
            && (lower.contains("damage") || lower.contains("урон"))
            && !lower.contains("taken")
            && !lower.contains("получаем"))
    {
        let (top_t, good_t) = if slot.is_jewel {
            (14.0, 9.0)
        } else if slot.is_caster {
            (65.0, 38.0)
        } else {
            (35.0, 20.0)
        };
        if val >= top_t {
            out.points = 18;
            out.quality = RollQuality::Top;
        } else if val >= good_t {
            out.points = 13;
            out.quality = RollQuality::Good;
        } else if val >= 4.0 {
            out.points = 7;
            out.quality = RollQuality::Mid;
        }
    }
    // 11b. Block chance / Mana Regeneration / Armour applies to Elemental Damage (PoE 2 defence stat)
    else if (lower.contains("armour") && lower.contains("elemental damage"))
        || (lower.contains("брони") && lower.contains("урону от стихий"))
    {
        if val >= 28.0 {
            out.points = 11;
            out.quality = RollQuality::Good;
        } else if val >= 15.0 {
            out.points = 5;
            out.quality = RollQuality::Mid;
        }
    } else if lower.contains("block chance")
        || lower.contains("шанса блока")
        || lower.contains("шансу блока")
        || lower.contains("mana regeneration")
        || lower.contains("регенерации маны")
    {
        if val >= if slot.is_jewel { 12.0 } else { 35.0 } {
            out.points = 14;
            out.quality = RollQuality::Good;
        } else if val >= 5.0 {
            out.points = 8;
            out.quality = RollQuality::Mid;
        }
    }
    // Life / Mana gained on Kill (sustain on PoE 2 quivers/rings)
    else if (lower.contains("life on kill")
        || lower.contains("mana on kill")
        || lower.contains("за каждого убитого"))
        && (lower.contains("life")
            || lower.contains("mana")
            || lower.contains("здоровья")
            || lower.contains("маны"))
    {
        if val >= 40.0 || (val >= 18.0 && (lower.contains("mana") || lower.contains("маны"))) {
            out.points = 10;
            out.quality = RollQuality::Good;
        } else if val >= 10.0 {
            out.points = 5;
            out.quality = RollQuality::Mid;
        }
    }
    // 12. Energy Shield (avoid double-counting local ES rolls if total ES was already scored on armour)
    else if lower.contains("energy shield") || lower.contains("энергетического щита") {
        if base_es_scored && slot.is_armour_slot {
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
    // 13. All Attributes / Single High Attribute
    else if lower.contains("all attributes") || lower.contains("всем характеристикам") {
        if val >= 18.0 {
            out.points = 16;
            out.quality = RollQuality::Top;
        } else if val >= 11.0 {
            out.points = 10;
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
        if val >= 30.0 {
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
    if out.points > 0 {
        if m.tier == Some(1) {
            out.points += 3;
            out.quality = RollQuality::Top;
        } else if m.tier == Some(2) && matches!(out.quality, RollQuality::Mid | RollQuality::Good) {
            out.points += 2;
            if out.quality == RollQuality::Mid && out.points >= 10 {
                out.quality = RollQuality::Good;
            }
        }
    }

    out
}
