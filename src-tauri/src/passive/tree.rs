use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PassiveNode {
    pub id: u32,
    pub name: String,
    pub stats: Vec<String>,
    pub is_notable: bool,
    pub is_keystone: bool,
    pub neighbors: Vec<u32>,
}

pub struct PassiveTreeIndex {
    pub nodes: HashMap<u32, PassiveNode>,
    /// Lowercased node name -> node id
    name_index: Vec<(String, u32)>,
    pub source_label: String,
}

impl PassiveTreeIndex {
    /// Loads a user-provided PoE 2 `tree.json` if valid, otherwise uses the built-in starter PoE 2 tree.
    pub fn load_or_default(custom_path: &str) -> Self {
        let trimmed = custom_path.trim();
        if !trimmed.is_empty() && Path::new(trimmed).exists() {
            if let Ok(raw) = std::fs::read_to_string(trimmed) {
                if let Ok(idx) = Self::from_tree_json(&raw, trimmed) {
                    return idx;
                }
            }
        }
        Self::built_in_starter()
    }

    /// Parses standard PoE 2 / PoB2 `tree.json` format (`{ "nodes": { "<id>": { ... } } }`).
    pub fn from_tree_json(raw: &str, label: &str) -> Result<Self, String> {
        let root: Value =
            serde_json::from_str(raw).map_err(|e| format!("Invalid tree.json: {e}"))?;
        let nodes_obj = root
            .get("nodes")
            .and_then(Value::as_object)
            .ok_or_else(|| "tree.json missing top-level 'nodes' object".to_string())?;

        let mut nodes: HashMap<u32, PassiveNode> = HashMap::with_capacity(nodes_obj.len());
        let mut edges: Vec<(u32, u32)> = Vec::new();

        for (id_str, val) in nodes_obj {
            let Ok(id) = id_str.parse::<u32>() else {
                continue;
            };
            let name = val
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() {
                continue;
            }
            let stats: Vec<String> = val
                .get("stats")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();

            let is_notable = val
                .get("isNotable")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let is_keystone = val
                .get("isKeystone")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            let mut neighbors = Vec::new();
            for key in ["out", "in"] {
                if let Some(arr) = val.get(key).and_then(Value::as_array) {
                    for n in arr {
                        if let Some(nid) = n
                            .as_u64()
                            .map(|v| v as u32)
                            .or_else(|| n.as_str().and_then(|s| s.parse::<u32>().ok()))
                        {
                            neighbors.push(nid);
                            edges.push((id, nid));
                        }
                    }
                }
            }

            nodes.insert(
                id,
                PassiveNode {
                    id,
                    name,
                    stats,
                    is_notable,
                    is_keystone,
                    neighbors,
                },
            );
        }

        // Ensure undirected symmetry for shortest-path BFS
        for (a, b) in edges {
            if let Some(nb) = nodes.get_mut(&b) {
                if !nb.neighbors.contains(&a) {
                    nb.neighbors.push(a);
                }
            }
        }

        if nodes.is_empty() {
            return Err("tree.json contained 0 valid passive nodes".to_string());
        }

        let name_index: Vec<(String, u32)> = nodes
            .values()
            .map(|n| (n.name.to_lowercase(), n.id))
            .collect();

        Ok(Self {
            nodes,
            name_index,
            source_label: label.to_string(),
        })
    }

    /// Curated built-in PoE 2 Notables & Keystones starter graph so Passive Advisor works out of the box.
    pub fn built_in_starter() -> Self {
        let starter = vec![
            PassiveNode {
                id: 1001,
                name: "Wildstorm".to_string(),
                stats: vec![
                    "15% more Maximum Lightning Damage".to_string(),
                    "25% increased Lightning Damage".to_string(),
                ],
                is_notable: true,
                is_keystone: false,
                neighbors: vec![1002, 1003],
            },
            PassiveNode {
                id: 1002,
                name: "Pure Power".to_string(),
                stats: vec![
                    "2% increased Lightning Damage per 10 Intelligence".to_string(),
                    "20% increased Lightning Damage".to_string(),
                ],
                is_notable: true,
                is_keystone: false,
                neighbors: vec![1001, 1004],
            },
            PassiveNode {
                id: 1003,
                name: "Lightning Quick".to_string(),
                stats: vec![
                    "14% increased Lightning Damage".to_string(),
                    "8% increased Attack and Cast Speed with Lightning Skills".to_string(),
                ],
                is_notable: true,
                is_keystone: false,
                neighbors: vec![1001, 1005],
            },
            PassiveNode {
                id: 1004,
                name: "Heavy Buffer".to_string(),
                stats: vec![
                    "40% increased Maximum Energy Shield".to_string(),
                    "+20 to Maximum Energy Shield".to_string(),
                ],
                is_notable: true,
                is_keystone: false,
                neighbors: vec![1002, 1006],
            },
            PassiveNode {
                id: 1005,
                name: "Prism Guard".to_string(),
                stats: vec![
                    "+12% to all Elemental Resistances".to_string(),
                    "+1% to all Maximum Elemental Resistances".to_string(),
                ],
                is_notable: true,
                is_keystone: false,
                neighbors: vec![1003, 1006],
            },
            PassiveNode {
                id: 1006,
                name: "Deadly Force".to_string(),
                stats: vec![
                    "30% increased Critical Hit Chance".to_string(),
                    "20% increased Critical Damage Bonus".to_string(),
                ],
                is_notable: true,
                is_keystone: false,
                neighbors: vec![1004, 1005, 1007],
            },
            PassiveNode {
                id: 1007,
                name: "Heartstopping".to_string(),
                stats: vec![
                    "+15 to Intelligence".to_string(),
                    "25% increased Critical Hit Chance".to_string(),
                ],
                is_notable: true,
                is_keystone: false,
                neighbors: vec![1006, 1008],
            },
            PassiveNode {
                id: 1008,
                name: "Falcon Technique".to_string(),
                stats: vec![
                    "1% increased Attack Speed per 15 Dexterity".to_string(),
                    "+12 to Dexterity".to_string(),
                ],
                is_notable: true,
                is_keystone: false,
                neighbors: vec![1007, 1009],
            },
            PassiveNode {
                id: 1009,
                name: "Blur".to_string(),
                stats: vec![
                    "20% increased Evasion Rating".to_string(),
                    "4% increased Movement Speed".to_string(),
                ],
                is_notable: true,
                is_keystone: false,
                neighbors: vec![1008, 1010],
            },
            PassiveNode {
                id: 1010,
                name: "Beef".to_string(),
                stats: vec!["+25 to Strength".to_string()],
                is_notable: true,
                is_keystone: false,
                neighbors: vec![1009],
            },
            PassiveNode {
                id: 2001,
                name: "Chaos Inoculation".to_string(),
                stats: vec![
                    "Maximum Life becomes 1".to_string(),
                    "Immune to Chaos Damage and Bleeding".to_string(),
                ],
                is_notable: false,
                is_keystone: true,
                neighbors: vec![1004],
            },
            PassiveNode {
                id: 2002,
                name: "Mind over Matter".to_string(),
                stats: vec!["All Damage is taken from Mana before Life".to_string()],
                is_notable: false,
                is_keystone: true,
                neighbors: vec![1002],
            },
            PassiveNode {
                id: 2003,
                name: "Acrobatics".to_string(),
                stats: vec![
                    "Can Evade all Hits".to_string(),
                    "70% less Evasion Rating".to_string(),
                ],
                is_notable: false,
                is_keystone: true,
                neighbors: vec![1009],
            },
        ];

        let mut nodes = HashMap::new();
        let mut name_index = Vec::new();
        for n in starter {
            name_index.push((n.name.to_lowercase(), n.id));
            nodes.insert(n.id, n);
        }

        Self {
            nodes,
            name_index,
            source_label: "built-in-starter".to_string(),
        }
    }

    /// Matches OCR tooltip lines against known tree node names, falling back to a synthetic node
    /// parsed directly from the OCR stat lines when no tree.json match is found.
    pub fn resolve_from_ocr_lines(&self, lines: &[String]) -> Option<(PassiveNode, bool)> {
        if lines.is_empty() {
            return None;
        }

        let mut best_match: Option<(f64, u32)> = None;
        for line in lines.iter().take(4) {
            let candidate = line.trim().to_lowercase();
            if candidate.len() < 3 {
                continue;
            }
            for (name_low, id) in &self.name_index {
                let sim = normalized_similarity(&candidate, name_low);
                if sim >= 0.72 && best_match.is_none_or(|(b, _)| sim > b) {
                    best_match = Some((sim, *id));
                }
            }
        }

        if let Some((_, id)) = best_match {
            if let Some(node) = self.nodes.get(&id) {
                return Some((node.clone(), true));
            }
        }

        // Direct OCR stat-line fallback: pick the clearest title line + any stat-like lines (EN & RU)
        let title = lines
            .iter()
            .find(|l| !l.chars().any(|c| c.is_ascii_digit()) && l.chars().count() >= 3)
            .cloned()
            .unwrap_or_else(|| lines[0].trim().to_string());

        let stats: Vec<String> = lines
            .iter()
            .filter(|l| l.as_str() != title.as_str())
            .filter(|l| {
                let low = l.to_lowercase();
                l.chars().any(|c| c.is_ascii_digit())
                    || l.contains('%')
                    || l.contains('+')
                    || low.contains("увеличен")
                    || low.contains("повышен")
                    || low.contains("флакон")
                    || low.contains("заряд")
                    || low.contains("здоровь")
                    || low.contains("урон")
                    || low.contains("сопротивлен")
                    || low.contains("скорост")
                    || low.contains("immune")
                    || low.contains("increased")
                    || low.contains("more ")
            })
            .cloned()
            .collect();

        let effective_stats = if stats.is_empty() {
            lines.iter().take(4).cloned().collect()
        } else {
            stats
        };

        Some((
            PassiveNode {
                id: 0,
                name: title,
                stats: effective_stats,
                is_notable: true,
                is_keystone: false,
                neighbors: vec![],
            },
            false,
        ))
    }

    /// Computes shortest point distance from any allocated passive node to `target_id`.
    /// Defaults to 1 if allocated set is empty or target is not connected in the current index.
    pub fn shortest_distance(&self, allocated: &[u32], target_id: u32) -> u32 {
        if target_id == 0 || allocated.is_empty() {
            return 1;
        }
        let alloc_set: HashSet<u32> = allocated.iter().copied().collect();
        if alloc_set.contains(&target_id) {
            return 0;
        }

        let mut visited: HashSet<u32> = alloc_set.clone();
        let mut queue: VecDeque<(u32, u32)> = alloc_set.into_iter().map(|id| (id, 0)).collect();

        while let Some((curr, dist)) = queue.pop_front() {
            if dist >= 10 {
                continue;
            }
            if let Some(node) = self.nodes.get(&curr) {
                for &next in &node.neighbors {
                    if next == target_id {
                        return dist + 1;
                    }
                    if visited.insert(next) {
                        queue.push_back((next, dist + 1));
                    }
                }
            }
        }
        1
    }

    /// Finds unallocated Notable nodes reachable within `max_steps` from allocated nodes (or from `hovered_id`).
    pub fn nearby_notables(
        &self,
        allocated: &[u32],
        hovered_id: u32,
        max_steps: u32,
    ) -> Vec<(PassiveNode, u32)> {
        let mut seeds: Vec<u32> = allocated
            .iter()
            .copied()
            .filter(|id| self.nodes.contains_key(id))
            .collect();

        if seeds.is_empty() && hovered_id != 0 && self.nodes.contains_key(&hovered_id) {
            seeds.push(hovered_id);
        }
        if seeds.is_empty() {
            return vec![];
        }

        let alloc_set: HashSet<u32> = allocated.iter().copied().collect();
        let mut visited: HashSet<u32> = seeds.iter().copied().collect();
        let mut queue: VecDeque<(u32, u32)> = seeds.into_iter().map(|id| (id, 0)).collect();
        let mut found: Vec<(PassiveNode, u32)> = Vec::new();

        while let Some((curr, dist)) = queue.pop_front() {
            if dist >= max_steps {
                continue;
            }
            if let Some(node) = self.nodes.get(&curr) {
                for &next in &node.neighbors {
                    if visited.insert(next) {
                        let nd = dist + 1;
                        if let Some(next_node) = self.nodes.get(&next) {
                            if next_node.is_notable
                                && next != hovered_id
                                && !alloc_set.contains(&next)
                            {
                                found.push((next_node.clone(), nd));
                            }
                        }
                        queue.push_back((next, nd));
                    }
                }
            }
        }

        found
    }
}

fn normalized_similarity(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let max_len = a.chars().count().max(b.chars().count());
    if max_len == 0 {
        return 0.0;
    }
    let dist = levenshtein(a, b);
    1.0 - (dist as f64 / max_len as f64)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    let mut curr = vec![0; b_chars.len() + 1];

    for (i, &ac) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in b_chars.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b_chars.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matches_noisy_fontin_ocr_name() {
        let tree = PassiveTreeIndex::built_in_starter();
        let lines = vec!["Wildstorrn".to_string(), "Notable Passive".to_string()];
        let (node, matched) = tree.resolve_from_ocr_lines(&lines).expect("should match");
        assert!(matched);
        assert_eq!(node.name, "Wildstorm");
    }

    #[test]
    fn finds_nearby_notables_via_bfs() {
        let tree = PassiveTreeIndex::built_in_starter();
        let nearby = tree.nearby_notables(&[1007], 1007, 3);
        assert!(nearby.iter().any(|(n, _)| n.name == "Deadly Force"));
    }
}
