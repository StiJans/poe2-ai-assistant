use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

const POE2DB_MODS_JSON: &str = include_str!("../../data/poe2db_mods.json");

#[derive(Debug, Deserialize)]
struct RawPoe2Db {
    families: Vec<String>,
    templates: HashMap<String, usize>,
    slots: HashMap<String, HashMap<String, Vec<serde_json::Value>>>,
}

#[derive(Debug, Clone, Copy)]
pub struct Poe2DbTier {
    pub lo: f64,
    pub hi: f64,
    pub ilvl: u32,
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
        CompiledDb {
            families: raw.families,
            templates: raw.templates,
            slots,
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
