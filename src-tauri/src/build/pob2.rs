use super::{BuildContext, EquippedSlotSummary};
use crate::parser::parse_item;
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::Utc;
use flate2::read::ZlibDecoder;
use reqwest::Client;
use std::collections::HashMap;
use std::io::Read;
use std::time::Duration;

/// Imports a Path of Building 2 build from either a raw export code (base64+zlib XML)
/// or a pobb.in URL (e.g. `https://pobb.in/AbCdEf123456`).
pub async fn import_pob2(input: &str) -> Result<BuildContext, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Paste a PoB2 export code or pobb.in link".to_string());
    }

    let raw_code = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        fetch_pob_from_url(trimmed).await?
    } else {
        trimmed.to_string()
    };

    let xml = decode_pob_code(&raw_code)?;
    parse_pob_xml(&xml)
}

async fn fetch_pob_from_url(url: &str) -> Result<String, String> {
    let fetch_url = if url.contains("pobb.in/") && !url.ends_with("/raw") {
        format!("{}/raw", url.trim_end_matches('/'))
    } else {
        url.to_string()
    };

    let client = Client::builder()
        .user_agent("PoE2-AI-Assistant/0.2.0")
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("HTTP init error: {e}"))?;

    let resp = client
        .get(&fetch_url)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch build URL: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Build URL returned HTTP {}", resp.status()));
    }

    resp.text()
        .await
        .map_err(|e| format!("Failed to read build body: {e}"))
}

pub fn decode_pob_code(code: &str) -> Result<String, String> {
    let compact: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.starts_with("<?xml") || compact.starts_with("<PathOfBuilding") {
        return Ok(code.to_string());
    }

    let bytes = URL_SAFE
        .decode(&compact)
        .or_else(|_| URL_SAFE_NO_PAD.decode(&compact))
        .or_else(|_| STANDARD.decode(&compact))
        .map_err(|e| format!("Invalid PoB2 Base64 code: {e}"))?;

    let mut decoder = ZlibDecoder::new(&bytes[..]);
    let mut xml = String::new();
    decoder
        .read_to_string(&mut xml)
        .map_err(|e| format!("Invalid PoB2 zlib stream: {e}"))?;

    if !xml.contains("<PathOfBuilding") && !xml.contains("<Build") {
        return Err("Decoded data does not look like a Path of Building XML".to_string());
    }

    Ok(xml)
}

pub fn parse_pob_xml(xml: &str) -> Result<BuildContext, String> {
    // 1. Parse <Build ...> attributes
    let build_tag = find_tag_open(xml, "Build").unwrap_or("");
    let level = get_attr(build_tag, "level")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1);
    let class_name = get_attr(build_tag, "className").unwrap_or_default();
    let ascendancy = get_attr(build_tag, "ascendClassName").unwrap_or_default();
    let main_socket_group = get_attr(build_tag, "mainSocketGroup")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(1);

    // 2. Parse <PlayerStat stat="..." value="..."/>
    let mut stats: HashMap<String, f64> = HashMap::new();
    for tag in iter_tags(xml, "PlayerStat") {
        if let (Some(k), Some(v)) = (get_attr(tag, "stat"), get_attr(tag, "value")) {
            if let Ok(num) = v.parse::<f64>() {
                stats.insert(k, num);
            }
        }
    }

    let dps = stats
        .get("CombinedDPS")
        .or_else(|| stats.get("FullDPS"))
        .or_else(|| stats.get("TotalDPS"))
        .copied()
        .filter(|&v| v > 0.0)
        .map(|v| (v * 10.0).round() / 10.0);

    let ehp = stats
        .get("TotalEHP")
        .copied()
        .filter(|&v| v > 0.0)
        .map(|v| v.round());

    let life = stats.get("Life").copied().map(|v| v.max(0.0).round() as u32);
    let energy_shield = stats
        .get("EnergyShield")
        .copied()
        .map(|v| v.max(0.0).round() as u32);
    let spirit = stats
        .get("Spirit")
        .copied()
        .map(|v| v.max(0.0).round() as u32);

    let fire_res = stats.get("FireResist").copied().unwrap_or(0.0).round() as i32;
    let cold_res = stats.get("ColdResist").copied().unwrap_or(0.0).round() as i32;
    let lightning_res = stats
        .get("LightningResist")
        .copied()
        .unwrap_or(0.0)
        .round() as i32;
    let chaos_res = stats.get("ChaosResist").copied().unwrap_or(0.0).round() as i32;

    let strength = stats.get("Str").copied().unwrap_or(0.0).max(0.0).round() as u32;
    let dexterity = stats.get("Dex").copied().unwrap_or(0.0).max(0.0).round() as u32;
    let intelligence = stats.get("Int").copied().unwrap_or(0.0).max(0.0).round() as u32;

    // 3. Parse active passive tree node IDs from <Spec ... nodes="123,456,...">
    let mut passive_node_ids: Vec<u32> = Vec::new();
    if let Some(spec_tag) = find_tag_open(xml, "Spec") {
        if let Some(nodes_str) = get_attr(spec_tag, "nodes") {
            passive_node_ids = nodes_str
                .split(',')
                .filter_map(|s| s.trim().parse::<u32>().ok())
                .collect();
        }
    }

    // 4. Extract main active skill name
    let main_skill = extract_main_skill(xml, main_socket_group);

    // 5. Parse <Item id="..."> raw text blocks + <Slot name="..." itemId="..."/>
    let items_by_id = extract_items_by_id(xml);
    let mut equipped: HashMap<String, EquippedSlotSummary> = HashMap::new();
    for slot_tag in iter_tags(xml, "Slot") {
        let Some(slot_name) = get_attr(slot_tag, "name") else {
            continue;
        };
        let Some(item_id) = get_attr(slot_tag, "itemId") else {
            continue;
        };
        if item_id == "0" {
            continue;
        }
        if let Some(raw_item) = items_by_id.get(&item_id) {
            if let Some(summary) = summarize_pob_item(&slot_name, raw_item) {
                equipped.insert(slot_name, summary);
            }
        }
    }

    let display_class = if !ascendancy.is_empty() && ascendancy != "None" {
        ascendancy.clone()
    } else if !class_name.is_empty() {
        class_name.clone()
    } else {
        "Exile".to_string()
    };

    let name = if !main_skill.is_empty() {
        format!("{display_class} · {main_skill}")
    } else {
        format!("{display_class} (Lv {level})")
    };

    Ok(BuildContext {
        name,
        class_name,
        ascendancy,
        level,
        source: "pob2".to_string(),
        main_skill,
        dps,
        ehp,
        life,
        energy_shield,
        spirit,
        fire_res,
        cold_res,
        lightning_res,
        chaos_res,
        strength,
        dexterity,
        intelligence,
        passive_node_ids,
        equipped,
        notes: String::new(),
        imported_at: Utc::now().timestamp(),
    })
}

fn summarize_pob_item(slot: &str, raw_pob_item: &str) -> Option<EquippedSlotSummary> {
    let lines: Vec<&str> = raw_pob_item
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }

    // Only delegate to clipboard parser if PoB item actually has standard PoE `--------` sections
    if raw_pob_item.contains("\n--------\n") {
        if let Ok(parsed) = parse_item(raw_pob_item) {
            return Some(EquippedSlotSummary {
                slot: slot.to_string(),
                name: parsed.name,
                base_type: parsed.base_type,
                weapon_dps: parsed.weapon_stats.map(|w| w.total_dps),
                spirit: parsed.spirit,
            });
        }
    }

    // Fallback: PoB's compact item text (Rarity: RARE\nName\nBaseType\n...)
    let mut name = String::new();
    let mut base_type = String::new();
    let mut title_lines = Vec::new();
    for line in &lines {
        if line.starts_with("Rarity:") {
            continue;
        }
        if line.contains(':') {
            break;
        }
        title_lines.push(*line);
        if title_lines.len() == 2 {
            break;
        }
    }
    if let Some(first) = title_lines.first() {
        name = (*first).to_string();
        base_type = title_lines.get(1).copied().unwrap_or(first).to_string();
    }

    if name.is_empty() {
        return None;
    }

    // Compute approximate DPS if PoB wrote "Physical Damage:" / "Attacks per Second:" lines
    let mut phys_avg = 0.0;
    let mut elem_avg = 0.0;
    let mut aps = 0.0;
    let mut spirit = None;
    for line in &lines {
        if let Some(rest) = line.strip_prefix("Physical Damage:") {
            phys_avg = parse_avg_range(rest);
        } else if let Some(rest) = line.strip_prefix("Elemental Damage:") {
            elem_avg = rest.split(',').map(parse_avg_range).sum();
        } else if let Some(rest) = line.strip_prefix("Attacks per Second:") {
            aps = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0);
        } else if let Some(rest) = line.strip_prefix("Spirit:") {
            spirit = rest.trim().parse::<u32>().ok();
        }
    }
    let weapon_dps = if aps > 0.0 && (phys_avg + elem_avg) > 0.0 {
        Some((((phys_avg + elem_avg) * aps) * 10.0).round() / 10.0)
    } else {
        None
    };

    Some(EquippedSlotSummary {
        slot: slot.to_string(),
        name,
        base_type,
        weapon_dps,
        spirit,
    })
}

fn parse_avg_range(s: &str) -> f64 {
    let cleaned: String = s
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '-' || *c == '.')
        .collect();
    if let Some((a, b)) = cleaned.split_once('-') {
        if let (Ok(lo), Ok(hi)) = (a.parse::<f64>(), b.parse::<f64>()) {
            return (lo + hi) / 2.0;
        }
    }
    0.0
}

fn extract_main_skill(xml: &str, main_group_1based: usize) -> String {
    let mut skill_idx = 0usize;
    let mut search_pos = 0usize;
    while let Some(rel) = xml[search_pos..].find("<Skill ") {
        let start = search_pos + rel;
        let Some(end_rel) = xml[start..].find("</Skill>") else {
            break;
        };
        let block = &xml[start..start + end_rel];
        skill_idx += 1;
        if skill_idx == main_group_1based {
            if let Some(gem_tag) = find_tag_open(block, "Gem") {
                if let Some(name) = get_attr(gem_tag, "nameSpec") {
                    if !name.is_empty() {
                        return name;
                    }
                }
            }
        }
        search_pos = start + end_rel + 8;
    }
    // Fallback: first Gem nameSpec in document
    if let Some(gem_tag) = find_tag_open(xml, "Gem") {
        if let Some(name) = get_attr(gem_tag, "nameSpec") {
            return name;
        }
    }
    String::new()
}

fn extract_items_by_id(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut pos = 0usize;
    while let Some(rel) = xml[pos..].find("<Item ") {
        let start = pos + rel;
        let Some(open_end_rel) = xml[start..].find('>') else {
            break;
        };
        let open_tag = &xml[start..start + open_end_rel + 1];
        let body_start = start + open_end_rel + 1;
        let Some(close_rel) = xml[body_start..].find("</Item>") else {
            break;
        };
        let body = xml[body_start..body_start + close_rel].trim();
        if let Some(id) = get_attr(open_tag, "id") {
            map.insert(id, unescape_xml(body));
        }
        pos = body_start + close_rel + 7;
    }
    map
}

fn find_tag_open<'a>(xml: &'a str, tag_name: &str) -> Option<&'a str> {
    let needle = format!("<{tag_name} ");
    let start = xml.find(&needle)?;
    let end = xml[start..].find('>')?;
    Some(&xml[start..=start + end])
}

fn iter_tags<'a>(xml: &'a str, tag_name: &str) -> Vec<&'a str> {
    let needle = format!("<{tag_name} ");
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(rel) = xml[pos..].find(&needle) {
        let start = pos + rel;
        let Some(end) = xml[start..].find('>') else {
            break;
        };
        out.push(&xml[start..=start + end]);
        pos = start + end + 1;
    }
    out
}

fn get_attr(tag: &str, attr: &str) -> Option<String> {
    let pat = format!("{attr}=\"");
    let idx = tag.find(&pat)? + pat.len();
    let end = tag[idx..].find('"')?;
    Some(unescape_xml(&tag[idx..idx + end]))
}

fn unescape_xml(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn decodes_and_parses_pob2_code() {
        let sample_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
  <Build level="88" className="Ranger" ascendClassName="Deadeye" mainSocketGroup="1">
    <PlayerStat stat="Life" value="2450"/>
    <PlayerStat stat="EnergyShield" value="320"/>
    <PlayerStat stat="Spirit" value="130"/>
    <PlayerStat stat="FireResist" value="75"/>
    <PlayerStat stat="ColdResist" value="75"/>
    <PlayerStat stat="LightningResist" value="61"/>
    <PlayerStat stat="ChaosResist" value="12"/>
    <PlayerStat stat="Str" value="58"/>
    <PlayerStat stat="Dex" value="234"/>
    <PlayerStat stat="Int" value="72"/>
    <PlayerStat stat="CombinedDPS" value="48250.5"/>
    <PlayerStat stat="TotalEHP" value="18400"/>
  </Build>
  <Tree activeSpec="1">
    <Spec nodes="101,202,303,404"/>
  </Tree>
  <Skills>
    <Skill enabled="true">
      <Gem nameSpec="Lightning Arrow" enabled="true"/>
    </Skill>
  </Skills>
  <Items>
    <Item id="1">
Rarity: RARE
Storm Song
Expert Dualstring Bow
Physical Damage: 100-180
Attacks per Second: 1.40
    </Item>
    <Slot name="Weapon 1" itemId="1"/>
  </Items>
</PathOfBuilding2>"#;

        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(sample_xml.as_bytes()).unwrap();
        let compressed = enc.finish().unwrap();
        let code = URL_SAFE.encode(compressed);

        let xml = decode_pob_code(&code).expect("decode ok");
        let build = parse_pob_xml(&xml).expect("parse ok");

        assert_eq!(build.level, 88);
        assert_eq!(build.ascendancy, "Deadeye");
        assert_eq!(build.main_skill, "Lightning Arrow");
        assert_eq!(build.lightning_res, 61);
        assert_eq!(build.life, Some(2450));
        assert_eq!(build.spirit, Some(130));
        assert_eq!(build.passive_node_ids, vec![101, 202, 303, 404]);
        let w1 = build.equipped.get("Weapon 1").expect("weapon 1 parsed");
        assert_eq!(w1.name, "Storm Song");
        assert!((w1.weapon_dps.unwrap() - 196.0).abs() < 0.2);
    }
}
