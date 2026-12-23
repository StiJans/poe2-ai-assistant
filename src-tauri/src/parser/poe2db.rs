use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

const POE2DB_MODS_JSON: &str = include_str!("../../data/poe2db_mods.json");

#[derive(Debug, Deserialize)]
struct RawPoe2Db {
    families: Vec<String>,
    templates: HashMap<String, usize>,
    slots: HashMap<String, HashMap<String, Vec<serde_json::Value>>>,
    #[serde(default)]
    pool_families: Vec<String>,
    #[serde(default)]
    pools: HashMap<String, Vec<serde_json::Value>>,
}

#[derive(Debug, Clone, Copy)]
pub struct Poe2DbTier {
    pub lo: f64,
    pub hi: f64,
    pub ilvl: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct PoolTier {
    pub ilvl: u32,
    pub weight: u32,
    pub hi: f64,
}

#[derive(Debug, Clone)]
struct PoolFamilyEntry {
    family_idx: usize,
    is_prefix: bool,
    tiers: Vec<PoolTier>,
}

#[derive(Debug, Clone, Copy)]
pub struct RollOdds {
    /// Probability in percent (0.0..=100.0)
    pub hit_pct: f64,
    /// True if one or more tiers in the pool used fallback median weight
    pub approx: bool,
}

#[derive(Debug, Clone)]
pub struct Poe2DbModInfo {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub tiers: u32,
    pub is_dual: bool,
    pub tier_bands: &'static [Poe2DbTier],
}

struct CompiledDb {
    families: Vec<String>,
    templates: HashMap<String, usize>,
    slots: HashMap<String, HashMap<usize, SlotModEntry>>,
    pool_families: Vec<String>,
    pools: HashMap<String, Vec<PoolFamilyEntry>>,
}

#[derive(Debug, Clone)]
struct SlotModEntry {
    min: Option<f64>,
    max: Option<f64>,
    t1_ilvl: u32,
    tiers: u32,
    is_prefix: bool,
    is_dual: bool,
    tier_bands: Vec<Poe2DbTier>,
}

static DB: OnceLock<CompiledDb> = OnceLock::new();

fn db() -> &'static CompiledDb {
    DB.get_or_init(|| {
        let raw: RawPoe2Db = serde_json::from_str(POE2DB_MODS_JSON)
            .expect("embedded poe2db_mods.json must be valid");
        let mut slots = HashMap::with_capacity(raw.slots.len());
        for (slot_name, map) in raw.slots {
            let mut inner = HashMap::with_capacity(map.len());
            for (id_str, row) in map {
                if row.len() < 5 {
                    continue;
                }
                if let Ok(id) = id_str.parse::<usize>() {
                    let min = row[0].as_f64();
                    let max = row[1].as_f64();
                    let t1_ilvl = row[2].as_u64().unwrap_or(1) as u32;
                    let tiers = row[3].as_u64().unwrap_or(1) as u32;
                    let is_prefix = row[4].as_str() == Some("P");
                    let is_dual = row.get(5).and_then(|v| v.as_u64()).unwrap_or(0) == 1;
                    let tier_bands = row
                        .get(6)
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|item| {
                                    let tuple = item.as_array()?;
                                    if tuple.len() < 3 {
                                        return None;
                                    }
                                    Some(Poe2DbTier {
                                        lo: tuple[0].as_f64()?,
                                        hi: tuple[1].as_f64()?,
                                        ilvl: tuple[2].as_u64()? as u32,
                                    })
                                })
                                .collect::<Vec<Poe2DbTier>>()
                        })
                        .unwrap_or_default();
                    inner.insert(
                        id,
                        SlotModEntry {
                            min,
                            max,
                            t1_ilvl,
                            tiers,
                            is_prefix,
                            is_dual,
                            tier_bands,
                        },
                    );
                }
            }
            slots.insert(slot_name, inner);
        }
        let mut pools = HashMap::with_capacity(raw.pools.len());
        for (slug, list) in raw.pools {
            let mut entries = Vec::with_capacity(list.len());
            for row in list {
                let Some(arr) = row.as_array() else { continue };
                if arr.len() < 3 {
                    continue;
                }
                let Some(fam_idx) = arr[0].as_u64().map(|v| v as usize) else {
                    continue;
                };
                let is_prefix = arr[1].as_str() == Some("P");
                let tiers: Vec<PoolTier> = arr[2]
                    .as_array()
                    .map(|t_arr| {
                        t_arr
                            .iter()
                            .filter_map(|t| {
                                let tup = t.as_array()?;
                                if tup.len() < 3 {
                                    return None;
                                }
                                Some(PoolTier {
                                    ilvl: tup[0].as_u64()? as u32,
                                    weight: tup[1].as_u64()? as u32,
                                    hi: tup[2].as_f64().unwrap_or(0.0),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if !tiers.is_empty() {
                    entries.push(PoolFamilyEntry {
                        family_idx: fam_idx,
                        is_prefix,
                        tiers,
                    });
                }
            }
            pools.insert(slug, entries);
        }
        CompiledDb {
            families: raw.families,
            templates: raw.templates,
            slots,
            pool_families: raw.pool_families,
            pools,
        }
    })
}

/// Normalizes a cleaned item mod text into the exact template format stored in `poe2db_mods.json`.
pub fn normalize_template(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_ascii_digit() {
            // Skip entire numeric literal (e.g. `20.5`, `162`)
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            // Strip immediately preceding `+` so `+#` normalizes to `#`
            if out.ends_with('+') {
                out.pop();
            }
            if !out.ends_with('#') {
                out.push('#');
            }
            continue;
        }
        if ch.is_whitespace() {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
            i += 1;
            continue;
        }
        for lc in ch.to_lowercase() {
            out.push(lc);
        }
        i += 1;
    }

    out.trim().to_string()
}

/// Looks up a mod in the embedded `poe2db.tw` database for the given logical item slot.
/// Separates hybrid affix lines (`is_hybrid = true`) from pure single-line affixes so hybrid
/// Life/Accuracy rolls use their true hybrid bounds rather than the full pure-affix ceiling.
pub fn lookup_mod(slot: &str, mod_text: &str, is_hybrid: bool) -> Option<Poe2DbModInfo> {
    let data = db();
    let slot_map = data.slots.get(slot)?;
    let norm = normalize_template(mod_text);
    if norm.is_empty() {
        return None;
    }

    let hybrid_key = format!("h:{norm}");
    let candidates = if is_hybrid {
        [hybrid_key.as_str(), norm.as_str()]
    } else {
        [norm.as_str(), hybrid_key.as_str()]
    };

    for key in candidates {
        if let Some(&stat_id) = data.templates.get(key) {
            if let Some(entry) = slot_map.get(&stat_id) {
                return Some(Poe2DbModInfo {
                    min: entry.min,
                    max: entry.max,
                    tiers: entry.tiers,
                    is_dual: entry.is_dual,
                    tier_bands: entry.tier_bands.as_slice(),
                });
            }
        }
    }

    None
}

/// Looks up the canonical `ModFamily` name for a parsed mod text on a slot.
pub fn lookup_mod_family(slot: &str, mod_text: &str, is_hybrid: bool) -> Option<&'static str> {
    let data = db();
    let slot_map = data.slots.get(slot)?;
    let norm = normalize_template(mod_text);
    if norm.is_empty() {
        return None;
    }
    let hybrid_key = format!("h:{norm}");
    let candidates = if is_hybrid {
        [hybrid_key.as_str(), norm.as_str()]
    } else {
        [norm.as_str(), hybrid_key.as_str()]
    };
    for key in candidates {
        if let Some(&stat_id) = data.templates.get(key) {
            if slot_map.contains_key(&stat_id) {
                return data.families.get(stat_id).map(String::as_str);
            }
        }
    }
    None
}

/// Maps a parsed item to its exact per-defence/weapon `poe2db` weight pool slug
/// (e.g. `boots_str` vs `boots_dex` vs `boots_int` so Armour/Evasion/ES pools don't inflate odds).
pub fn item_to_pool_slug(item: &crate::parser::ParsedItem) -> Option<&'static str> {
    let c = item.item_class.to_lowercase();
    let has_ar = item.defences.armour.unwrap_or(0) > 0;
    let has_ev = item.defences.evasion.unwrap_or(0) > 0;
    let has_es = item.defences.energy_shield.unwrap_or(0) > 0;

    if c.contains("body") || c.contains("доспех") {
        return Some(match (has_ar, has_ev, has_es) {
            (true, true, true) => "body_armours_str_dex_int",
            (true, true, false) => "body_armours_str_dex",
            (true, false, true) => "body_armours_str_int",
            (false, true, true) => "body_armours_dex_int",
            (false, true, false) => "body_armours_dex",
            (false, false, true) => "body_armours_int",
            _ => "body_armours_str",
        });
    }
    if c.contains("helmet") || c.contains("шлем") {
        return Some(match (has_ar, has_ev, has_es) {
            (true, true, false) => "helmets_str_dex",
            (true, false, true) => "helmets_str_int",
            (false, true, true) => "helmets_dex_int",
            (false, true, false) => "helmets_dex",
            (false, false, true) => "helmets_int",
            _ => "helmets_str",
        });
    }
    if c.contains("glove") || c.contains("перчат") {
        return Some(match (has_ar, has_ev, has_es) {
            (true, true, false) => "gloves_str_dex",
            (true, false, true) => "gloves_str_int",
            (false, true, true) => "gloves_dex_int",
            (false, true, false) => "gloves_dex",
            (false, false, true) => "gloves_int",
            _ => "gloves_str",
        });
    }
    if c.contains("boot") || c.contains("сапог") || c.contains("ботин") {
        return Some(match (has_ar, has_ev, has_es) {
            (true, true, false) => "boots_str_dex",
            (true, false, true) => "boots_str_int",
            (false, true, true) => "boots_dex_int",
            (false, true, false) => "boots_dex",
            (false, false, true) => "boots_int",
            _ => "boots_str",
        });
    }
    if c.contains("buckler") || c.contains("баклер") {
        return Some("bucklers");
    }
    if c.contains("targe") || c.contains("тарджет") {
        return Some("targes");
    }
    if c.contains("crest") || (c.contains("shield") && has_es) {
        return Some("crest_shields");
    }
    if c.contains("shield") || c.contains("щит") {
        return Some("tower_shields");
    }
    if c.contains("foci") || c.contains("focus") || c.contains("фокус") {
        return Some("foci");
    }
    if c.contains("amulet") || c.contains("амулет") {
        return Some("amulets");
    }
    if c.contains("ring") || c.contains("кольц") {
        return Some("rings");
    }
    if c.contains("belt") || c.contains("пояс") {
        return Some("belts");
    }
    if c.contains("quiver") || c.contains("колчан") {
        return Some("quivers");
    }
    if c.contains("crossbow") || c.contains("арбалет") || c.contains("самострел") {
        return Some("crossbows");
    }
    if c.contains("bow") || c.contains("лук") {
        return Some("bows");
    }
    if c.contains("wand") || c.contains("жезл") {
        return Some("wands");
    }
    if c.contains("quartersta") || c.contains("боевой посох") || c.contains("боевые посох") {
        return Some("quarterstaves");
    }
    if c.contains("stave") || c.contains("staff") || c.contains("посох") {
        return Some("staves");
    }
    if c.contains("sceptre") || c.contains("скипетр") {
        return Some("sceptres");
    }
    if c.contains("two hand sword") || (c.contains("двуручн") && c.contains("меч")) {
        return Some("two_hand_swords");
    }
    if c.contains("two hand axe") || (c.contains("двуручн") && c.contains("топор")) {
        return Some("two_hand_axes");
    }
    if c.contains("two hand mace") || (c.contains("двуручн") && c.contains("булав")) {
        return Some("two_hand_maces");
    }
    if c.contains("talisman") || c.contains("талисман") {
        return Some("talismans");
    }
    if c.contains("sword") || c.contains("меч") {
        return Some("one_hand_swords");
    }
    if c.contains("axe") || c.contains("топор") {
        return Some("one_hand_axes");
    }
    if c.contains("mace") || c.contains("булав") {
        return Some("one_hand_maces");
    }
    if c.contains("dagger") || c.contains("кинжал") {
        return Some("daggers");
    }
    if c.contains("claw") || c.contains("когт") {
        return Some("claws");
    }
    if c.contains("spear") || c.contains("копь") {
        return Some("spears");
    }
    if c.contains("flail") || c.contains("цеп") {
        return Some("flails");
    }
    if c.contains("trap") || c.contains("ловуш") {
        return Some("traps");
    }
    None
}

/// Computes exact 1-step probability (0.0..=100.0%) of hitting ANY `(family_name, min_hi)` target
/// on `target_prefix` side (`true` = Prefix, `false` = Suffix) at the item's `ilvl`,
/// with `min_tier_ilvl` (0 for Exalt, 55 for Greater Exalt, 70 for Perfect Exalt),
/// accounting for occupied `ModFamily` exclusions and 50/50 side split when both P & S are open.
pub fn compute_step_odds(
    item: &crate::parser::ParsedItem,
    target_prefix: bool,
    targets: &[(&str, f64)],
    min_tier_ilvl: u32,
    restrict_to_target_side: bool,
) -> Option<RollOdds> {
    if targets.is_empty() {
        return None;
    }
    let slug = item_to_pool_slug(item)?;
    let slot = item_class_to_slot(&item.item_class)?;
    let data = db();
    let pool = data.pools.get(slug)?;
    let ilvl = item.item_level.unwrap_or(75);

    // Collect already-occupied ModFamily names on the item (explicit/fractured/desecrated)
    let mut occupied: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for m in &item.mods {
        if matches!(
            m.kind,
            crate::parser::ModKind::Explicit
                | crate::parser::ModKind::Fractured
                | crate::parser::ModKind::Desecrated
        ) {
            if let Some(fam) = lookup_mod_family(slot, &m.text, m.is_hybrid) {
                occupied.insert(fam);
            }
        }
    }

    // Compute median of known weights (> 10) on the target side to normalize poe2db placeholder `1` weights.
    let mut known_weights: Vec<u32> = Vec::new();
    for entry in pool {
        if entry.is_prefix != target_prefix {
            continue;
        }
        for t in &entry.tiers {
            if t.weight > 10 {
                known_weights.push(t.weight);
            }
        }
    }
    known_weights.sort_unstable();
    let fallback_w: u64 = known_weights
        .get(known_weights.len() / 2)
        .copied()
        .unwrap_or(1000) as u64;

    let mut total_w: u64 = 0;
    let mut target_w: u64 = 0;
    let mut approx = false;
    let mut other_side_has_eligible = false;

    for entry in pool {
        let fam_name = data
            .pool_families
            .get(entry.family_idx)
            .map(String::as_str)
            .unwrap_or("");
        if fam_name.is_empty() || occupied.contains(fam_name) {
            continue;
        }
        if entry.is_prefix != target_prefix {
            if entry
                .tiers
                .iter()
                .any(|t| t.ilvl <= ilvl && t.ilvl >= min_tier_ilvl)
            {
                other_side_has_eligible = true;
            }
            continue;
        }
        let target_min_hi = targets
            .iter()
            .find(|&&(f, _)| f == fam_name)
            .map(|&(_, min_hi)| min_hi);

        for t in &entry.tiers {
            if t.ilvl > ilvl || t.ilvl < min_tier_ilvl {
                continue;
            }
            let eff_w = if t.weight <= 10 {
                approx = true;
                fallback_w
            } else {
                t.weight as u64
            };
            total_w += eff_w;
            if let Some(min_hi) = target_min_hi {
                if t.hi >= min_hi {
                    target_w += eff_w;
                }
            }
        }
    }

    if total_w == 0 || target_w == 0 {
        return None;
    }

    let open_other = if target_prefix {
        item.open_suffixes.unwrap_or(0) > 0
    } else {
        item.open_prefixes.unwrap_or(0) > 0
    };
    let side_mult = if !restrict_to_target_side && open_other && other_side_has_eligible {
        0.5
    } else {
        1.0
    };
    let pct = (side_mult * (target_w as f64 / total_w as f64) * 100.0).clamp(0.1, 100.0);
    Some(RollOdds {
        hit_pct: (pct * 10.0).round() / 10.0,
        approx,
    })
}

/// Maps a parsed item's `item_class` to its logical `poe2db_mods.json` slot key.
pub fn item_class_to_slot(item_class: &str) -> Option<&'static str> {
    let c = item_class.to_lowercase();
    if c.contains("body") || c.contains("доспех") {
        Some("body_armour")
    } else if c.contains("helmet") || c.contains("шлем") {
        Some("helmet")
    } else if c.contains("glove") || c.contains("перчат") {
        Some("gloves")
    } else if c.contains("boot") || c.contains("сапог") || c.contains("ботин") {
        Some("boots")
    } else if c.contains("shield")
        || c.contains("щит")
        || c.contains("buckler")
        || c.contains("баклер")
        || c.contains("targe")
        || c.contains("тарджет")
    {
        Some("shield")
    } else if c.contains("foci") || c.contains("focus") || c.contains("фокус") {
        Some("focus")
    } else if c.contains("amulet") || c.contains("амулет") {
        Some("amulet")
    } else if c.contains("ring") || c.contains("кольц") {
        Some("ring")
    } else if c.contains("belt") || c.contains("пояс") {
        Some("belt")
    } else if c.contains("quiver") || c.contains("колчан") {
        Some("quiver")
    } else if c.contains("crossbow") || c.contains("арбалет") || c.contains("самострел") {
        Some("crossbow")
    } else if c.contains("bow") || c.contains("лук") {
        Some("bow")
    } else if c.contains("wand") || c.contains("жезл") {
        Some("wand")
    } else if c.contains("quartersta")
        || c.contains("боевой посох")
        || c.contains("боевые посох")
    {
        Some("quarterstaff")
    } else if c.contains("stave") || c.contains("staff") || c.contains("посох") {
        Some("staff")
    } else if c.contains("sceptre") || c.contains("скипетр") {
        Some("sceptre")
    } else if c.contains("trap") || c.contains("ловуш") {
        Some("trap")
    } else if c.contains("two hand") || c.contains("двуручн") || c.contains("talisman") || c.contains("талисман") {
        Some("two_hand_melee")
    } else if c.contains("one hand")
        || c.contains("одноручн")
        || c.contains("dagger")
        || c.contains("кинжал")
        || c.contains("claw")
        || c.contains("когт")
        || c.contains("spear")
        || c.contains("копь")
        || c.contains("копья")
        || c.contains("flail")
        || c.contains("цеп")
    {
        Some("one_hand_melee")
    } else if c.contains("jewel") || c.contains("самоцвет") {
        Some("jewel")
    } else if c.contains("flask") || c.contains("флакон") || c.contains("charm") || c.contains("оберег") {
        Some("flask")
    } else {
        None
    }
}

/// Builds a compact (~50-token) slot-aware `poe2db` context line for AI evaluation so the LLM
/// knows what high-value prefixes/suffixes actually exist on this slot and at what ilvl T1 unlocks.
pub fn build_ai_slot_meta(
    item_class: &str,
    ilvl: Option<u32>,
    open_prefixes: Option<u8>,
    open_suffixes: Option<u8>,
) -> Option<String> {
    let slot = item_class_to_slot(item_class)?;
    let data = db();
    let slot_map = data.slots.get(slot)?;

    // High-signal families players actually chase on PoE 2 items (ordered by importance)
    const CHASE_FAMILIES: &[(&str, &str)] = &[
        ("MovementVelocity", "MoveSpeed"),
        ("IncreasedLife", "MaxLife"),
        ("Spirit", "Spirit"),
        ("AllResistances", "AllRes"),
        ("FireResistance", "EleRes"),
        ("ChaosResistance", "ChaosRes"),
        ("IncreasedAttackSpeed", "AttackSpeed"),
        ("IncreasedCastSpeed", "CastSpeed"),
        ("SpellDamage", "SpellDmg"),
        ("LocalIncreasedPhysicalDamagePercent", "%Phys"),
        ("IncreasedWeaponElementalDamagePercent", "WED"),
        ("ProjectileSpeed", "ProjSpeed"),
        ("CriticalStrikeChance", "CritChance"),
        ("CriticalStrikeMultiplier", "CritMulti"),
        ("ItemFoundRarityIncrease", "Rarity"),
        ("TrapCooldownRecoveryWeapon", "TrapCDR"),
        ("EvasionAppliesToDeflection", "Deflection"),
        ("BeltCharmSlots", "CharmSlots"),
    ];

    let mut prefixes = Vec::new();
    let mut suffixes = Vec::new();
    let mut seen_labels = std::collections::HashSet::new();

    for &(fam_key, short_label) in CHASE_FAMILIES {
        // Find matching non-hybrid entry on this slot
        for (&stat_id, entry) in slot_map {
            let fam = data.families.get(stat_id).map(String::as_str).unwrap_or("");
            if fam != fam_key || seen_labels.contains(short_label) {
                continue;
            }
            seen_labels.insert(short_label);
            let range_str = match (entry.min, entry.max) {
                (Some(lo), Some(hi)) if hi > lo => format!("{short_label}({lo:.0}-{hi:.0}, T1@{})", entry.t1_ilvl),
                _ => format!("{short_label}(T1@{})", entry.t1_ilvl),
            };
            if entry.is_prefix {
                if prefixes.len() < 4 {
                    prefixes.push(range_str);
                }
            } else if suffixes.len() < 4 {
                suffixes.push(range_str);
            }
            break;
        }
    }

    if prefixes.is_empty() && suffixes.is_empty() {
        return None;
    }

    let lv = ilvl.map(|v| format!("ilvl {v}")).unwrap_or_else(|| "ilvl ?".to_string());
    let mut parts = Vec::new();
    if open_prefixes.unwrap_or(1) > 0 && !prefixes.is_empty() {
        parts.push(format!("Key Prefixes: {}", prefixes.join(", ")));
    }
    if open_suffixes.unwrap_or(1) > 0 && !suffixes.is_empty() {
        parts.push(format!("Key Suffixes: {}", suffixes.join(", ")));
    }
    if parts.is_empty() {
        // Full 0P/0S item — still show slot ceilings briefly so AI calibrates stat strength
        if !prefixes.is_empty() {
            parts.push(format!("Slot Prefixes: {}", prefixes.join(", ")));
        }
        if !suffixes.is_empty() {
            parts.push(format!("Slot Suffixes: {}", suffixes.join(", ")));
        }
    }

    Some(format!("poe2db Slot Meta ({slot}, {lv}): {}", parts.join(" | ")))
}
