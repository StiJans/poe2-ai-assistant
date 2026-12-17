use super::{BuildContext, BuildFitNote, BuildFitReport, FitKind};
use crate::parser::ParsedItem;

/// Evaluates how a parsed item fits the active character build.
pub fn evaluate_build_fit(
    item: &ParsedItem,
    build: &BuildContext,
    lang: &str,
) -> BuildFitReport {
    let ru = lang == "ru";
    let mut notes: Vec<BuildFitNote> = Vec::new();
    let mut has_upgrade_signal = false;

    // Waystone danger warnings relative to the active build's resistances.
    let cls_low = item.item_class.to_lowercase();
    let base_low = item.base_type.to_lowercase();
    if cls_low.contains("waystone")
        || cls_low.contains("путев")
        || base_low.contains("waystone")
        || base_low.contains("путев")
    {
        evaluate_waystone_against_build(item, build, ru, &mut notes);
        return BuildFitReport {
            build_name: build.name.clone(),
            notes,
            has_upgrade_signal: false,
        };
    }

    // 1. Check attribute & level requirements
    if let Some(req_lv) = item.requirements.level {
        if build.level > 0 && req_lv > build.level {
            let diff = req_lv - build.level;
            notes.push(BuildFitNote {
                kind: FitKind::Warning,
                text: if ru {
                    format!("Требуется {req_lv} ур. (не хватает {diff})")
                } else {
                    format!("Requires Lv {req_lv} (+{diff} above yours)")
                },
            });
        }
    }
    if let Some(req_str) = item.requirements.strength {
        if build.strength > 0 && req_str > build.strength {
            let diff = req_str - build.strength;
            notes.push(BuildFitNote {
                kind: FitKind::Warning,
                text: if ru {
                    format!("Не хватает +{diff} Силы")
                } else {
                    format!("Missing +{diff} Str")
                },
            });
        }
    }
    if let Some(req_dex) = item.requirements.dexterity {
        if build.dexterity > 0 && req_dex > build.dexterity {
            let diff = req_dex - build.dexterity;
            notes.push(BuildFitNote {
                kind: FitKind::Warning,
                text: if ru {
                    format!("Не хватает +{diff} Ловкости")
                } else {
                    format!("Missing +{diff} Dex")
                },
            });
        }
    }
    if let Some(req_int) = item.requirements.intelligence {
        if build.intelligence > 0 && req_int > build.intelligence {
            let diff = req_int - build.intelligence;
            notes.push(BuildFitNote {
                kind: FitKind::Warning,
                text: if ru {
                    format!("Не хватает +{diff} Интеллекта")
                } else {
                    format!("Missing +{diff} Int")
                },
            });
        }
    }

    // 2. Compare Weapon DPS against currently equipped Weapon 1
    if let Some(ws) = &item.weapon_stats {
        if let Some(eq) = build
            .equipped
            .get("Weapon 1")
            .or_else(|| build.equipped.get("Weapon"))
        {
            if let Some(eq_dps) = eq.weapon_dps {
                if eq_dps > 0.0 {
                    let delta = ws.total_dps - eq_dps;
                    let pct = (delta / eq_dps) * 100.0;
                    if delta >= 15.0 {
                        has_upgrade_signal = true;
                        notes.push(BuildFitNote {
                            kind: FitKind::Positive,
                            text: if ru {
                                format!("+{delta:.0} tDPS ({pct:+.0}%) к текущему ({})", eq.name)
                            } else {
                                format!("+{delta:.0} tDPS ({pct:+.0}%) vs equipped ({})", eq.name)
                            },
                        });
                    } else if delta <= -15.0 {
                        notes.push(BuildFitNote {
                            kind: FitKind::Warning,
                            text: if ru {
                                format!("{delta:.0} tDPS ({pct:.0}%) слабее текущего")
                            } else {
                                format!("{delta:.0} tDPS ({pct:.0}%) below equipped weapon")
                            },
                        });
                    }
                }
            }
        }
    }

    // 3. Check uncapped resistances (cap = 75% elemental, target >= 50% chaos)
    let mut item_fire = 0i32;
    let mut item_cold = 0i32;
    let mut item_light = 0i32;
    let mut item_chaos = 0i32;

    for m in &item.mods {
        let low = m.text.to_lowercase();
        let val = m.values.first().copied().unwrap_or(0.0).round() as i32;
        if val <= 0 {
            continue;
        }
        if low.contains("all elemental resistances") || low.contains("сопротивлению всем стихиям") {
            item_fire += val;
            item_cold += val;
            item_light += val;
        } else if (low.contains("fire") || low.contains("огн"))
            && (low.contains("resistance") || low.contains("сопротивлению"))
        {
            item_fire += val;
        } else if (low.contains("cold") || low.contains("холод"))
            && (low.contains("resistance") || low.contains("сопротивлению"))
        {
            item_cold += val;
        } else if (low.contains("lightning") || low.contains("молни"))
            && (low.contains("resistance") || low.contains("сопротивлению"))
        {
            item_light += val;
        } else if (low.contains("chaos") || low.contains("хаос"))
            && (low.contains("resistance") || low.contains("сопротивлению"))
        {
            item_chaos += val;
        }
    }

    let check_res = |cur: i32, cap: i32, add: i32, en_name: &str, ru_name: &str, notes: &mut Vec<BuildFitNote>, upgrade: &mut bool| {
        if cur > 0 && cur < cap && add >= 12 {
            let gap = cap - cur;
            *upgrade = true;
            notes.push(BuildFitNote {
                kind: FitKind::Positive,
                text: if ru {
                    format!("Закроет недокап {ru_name} (-{gap}% → +{add}%)")
                } else {
                    format!("Fixes {en_name} Res gap (-{gap}% with +{add}%)")
                },
            });
        }
    };

    check_res(build.fire_res, 75, item_fire, "Fire", "огня", &mut notes, &mut has_upgrade_signal);
    check_res(build.cold_res, 75, item_cold, "Cold", "холода", &mut notes, &mut has_upgrade_signal);
    check_res(
        build.lightning_res,
        75,
        item_light,
        "Lightning",
        "молнии",
        &mut notes,
        &mut has_upgrade_signal,
    );
    check_res(build.chaos_res, 50, item_chaos, "Chaos", "хаоса", &mut notes, &mut has_upgrade_signal);

    // 4. Spirit highlight if build uses Spirit
    if let Some(sp) = item.spirit {
        if sp >= 30 && build.spirit.unwrap_or(0) > 0 {
            notes.push(BuildFitNote {
                kind: FitKind::Positive,
                text: if ru {
                    format!("+{sp} Духа для аур/резервации")
                } else {
                    format!("+{sp} Spirit for aura reservations")
                },
            });
        }
    }

    BuildFitReport {
        build_name: build.name.clone(),
        notes,
        has_upgrade_signal,
    }
}

fn evaluate_waystone_against_build(
    item: &ParsedItem,
    build: &BuildContext,
    ru: bool,
    notes: &mut Vec<BuildFitNote>,
) {
    let mut warned_chaos = false;
    let mut warned_ele = false;
    let mut warned_rec = false;

    for m in &item.mods {
        let low = m.text.to_lowercase();

        if !warned_chaos
            && (low.contains("extra") || low.contains("дополнительного"))
            && (low.contains("chaos") || low.contains("хаос"))
            && build.chaos_res < 35
        {
            warned_chaos = true;
            notes.push(BuildFitNote {
                kind: FitKind::Warning,
                text: if ru {
                    format!(
                        "Доп. урон хаосом при {}% сопротивления хаосу — высокий риск.",
                        build.chaos_res
                    )
                } else {
                    format!(
                        "Extra Chaos damage with only {}% Chaos Res — high one-shot risk!",
                        build.chaos_res
                    )
                },
            });
        }

        if !warned_ele
            && (low.contains("maximum") && low.contains("resistance")
                || low.contains("максим") && low.contains("сопротивлен")
                || low.contains("elemental weakness")
                || low.contains("уязвимость к стихиям")
                || low.contains("penetrate")
                || low.contains("пробивают"))
            && (build.fire_res < 75 || build.cold_res < 75 || build.lightning_res < 75)
        {
            warned_ele = true;
            notes.push(BuildFitNote {
                kind: FitKind::Warning,
                text: if ru {
                    format!(
                        "Срез/пробитие резистов при недокапе (Ог/Хол/Мол: {}/{}/{}%)",
                        build.fire_res, build.cold_res, build.lightning_res
                    )
                } else {
                    format!(
                        "Resist penalty/penetration while uncapped (F/C/L: {}/{}/{}%)",
                        build.fire_res, build.cold_res, build.lightning_res
                    )
                },
            });
        }

        if !warned_rec
            && (low.contains("less recovery")
                || low.contains("no regeneration")
                || low.contains("меньше восстановления"))
            && build.energy_shield.unwrap_or(0) >= 800
        {
            warned_rec = true;
            notes.push(BuildFitNote {
                kind: FitKind::Warning,
                text: if ru {
                    "Снижение восстановления критично для ES-билда.".to_string()
                } else {
                    "Reduced recovery/regen is dangerous for your ES build!".to_string()
                },
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::pob2::parse_pob_xml;
    use crate::parser::parse_item;

    #[test]
    fn detects_resist_gap_fix_and_weapon_upgrade() {
        let xml = r#"<PathOfBuilding2>
          <Build level="80" className="Ranger" ascendClassName="Deadeye">
            <PlayerStat stat="FireResist" value="75"/>
            <PlayerStat stat="ColdResist" value="75"/>
            <PlayerStat stat="LightningResist" value="60"/>
            <PlayerStat stat="ChaosResist" value="20"/>
            <PlayerStat stat="Dex" value="200"/>
          </Build>
          <Items>
            <Item id="1">
Rarity: RARE
Old Bow
Expert Bow
Physical Damage: 80-120
Attacks per Second: 1.40
            </Item>
            <Slot name="Weapon 1" itemId="1"/>
          </Items>
        </PathOfBuilding2>"#;
        let build = parse_pob_xml(xml).unwrap();

        let amulet = parse_item(
            "Item Class: Amulets\nRarity: Rare\nStorm Charm\nAmber Amulet\n--------\nItem Level: 80\n--------\n+34% to Lightning Resistance",
        )
        .unwrap();
        let fit = evaluate_build_fit(&amulet, &build, "en");
        assert!(fit.has_upgrade_signal);
        assert!(fit.notes.iter().any(|n| n.text.contains("Lightning")));

        let bow = parse_item(
            "Item Class: Bows\nRarity: Rare\nNew Bow\nExpert Bow\n--------\nPhysical Damage: 120-220\nAttacks per Second: 1.50\n--------\nRequirements:\nLevel: 78\nDex: 215\n--------\nItem Level: 82\n--------\n120% increased Physical Damage",
        )
        .unwrap();
        let bow_fit = evaluate_build_fit(&bow, &build, "en");
        assert!(bow_fit.has_upgrade_signal);
        assert!(bow_fit.notes.iter().any(|n| n.text.contains("tDPS")));
        assert!(bow_fit.notes.iter().any(|n| n.kind == FitKind::Warning && n.text.contains("Dex")));
    }

    #[test]
    fn warns_on_waystone_extra_chaos_for_low_chaos_res_build() {
        let xml = r#"<PathOfBuilding2>
          <Build level="85" className="Ranger" ascendClassName="Deadeye">
            <PlayerStat stat="FireResist" value="75"/>
            <PlayerStat stat="ColdResist" value="75"/>
            <PlayerStat stat="LightningResist" value="62"/>
            <PlayerStat stat="ChaosResist" value="12"/>
          </Build>
        </PathOfBuilding2>"#;
        let build = parse_pob_xml(xml).unwrap();
        let ws = parse_item(
            "Item Class: Waystones\nRarity: Rare\nDoom\nWaystone (Tier 15)\n--------\nItem Level: 80\n--------\nMonsters deal 28% extra Damage as Chaos\n-10% maximum Player Resistances",
        )
        .unwrap();
        let fit = evaluate_build_fit(&ws, &build, "en");
        assert!(fit.notes.iter().any(|n| n.text.contains("Chaos Res")));
        assert!(fit.notes.iter().any(|n| n.text.contains("uncapped")));
    }
}
