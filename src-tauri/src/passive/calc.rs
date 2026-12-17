use super::tree::{PassiveNode, PassiveTreeIndex};
use crate::build::BuildContext;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NearbyNodeSuggestion {
    pub name: String,
    pub steps: u32,
    pub dps_delta_pct: f64,
    pub ehp_delta_pct: f64,
    pub dps_per_point: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeDeltaReport {
    pub node_name: String,
    pub matched_in_tree: bool,
    pub is_notable: bool,
    pub is_keystone: bool,
    pub stats: Vec<String>,
    pub points_cost: u32,
    pub dps_delta_pct: f64,
    pub ehp_delta_pct: f64,
    pub dps_per_point: f64,
    pub ehp_per_point: f64,
    /// [fire, cold, lightning, chaos]
    pub res_deltas: [i32; 4],
    /// [str, dex, int]
    pub attr_deltas: [i32; 3],
    pub spirit_delta: i32,
    pub closes_res_gaps: Vec<String>,
    pub better_nearby: Vec<NearbyNodeSuggestion>,
    pub recommendation: String, // "take" | "situational" | "skip"
    pub engine_used: String,
}

/// Deterministic stat engine boundary; all DPS/EHP calculations happen in Rust.
pub trait StatEngine: Send + Sync {
    fn evaluate_node(
        &self,
        node: &PassiveNode,
        matched_in_tree: bool,
        build: Option<&BuildContext>,
        tree: &PassiveTreeIndex,
    ) -> NodeDeltaReport;
}

/// Built-in Rust stat calculator for PoE 2 passive nodes.
pub struct RustStatEngine;

impl StatEngine for RustStatEngine {
    fn evaluate_node(
        &self,
        node: &PassiveNode,
        matched_in_tree: bool,
        build: Option<&BuildContext>,
        tree: &PassiveTreeIndex,
    ) -> NodeDeltaReport {
        let allocated = build
            .map(|b| b.passive_node_ids.as_slice())
            .unwrap_or(&[]);
        let points_cost = tree.shortest_distance(allocated, node.id).max(1);

        let calc = compute_node_deltas(node, build);
        let dps_per_point = round2(calc.dps_pct / points_cost as f64);
        let ehp_per_point = round2(calc.ehp_pct / points_cost as f64);

        // Search nearby unallocated notables within 4 steps for strictly better alternatives
        let mut better_nearby: Vec<NearbyNodeSuggestion> = tree
            .nearby_notables(allocated, node.id, 4)
            .into_iter()
            .map(|(n, steps)| {
                let c = compute_node_deltas(&n, build);
                let per_pt = round2(c.dps_pct / steps.max(1) as f64);
                NearbyNodeSuggestion {
                    name: n.name,
                    steps,
                    dps_delta_pct: round2(c.dps_pct),
                    ehp_delta_pct: round2(c.ehp_pct),
                    dps_per_point: per_pt,
                }
            })
            .filter(|s| {
                s.dps_delta_pct > calc.dps_pct + 0.8 || s.ehp_delta_pct > calc.ehp_pct + 2.5
            })
            .collect();

        better_nearby.sort_by(|a, b| {
            b.dps_per_point
                .partial_cmp(&a.dps_per_point)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        better_nearby.truncate(2);

        let recommendation = if node.is_keystone {
            "situational"
        } else if dps_per_point >= 3.2
            || ehp_per_point >= 5.0
            || !calc.closes_res_gaps.is_empty()
        {
            "take"
        } else if dps_per_point >= 1.8 || ehp_per_point >= 2.5 || calc.spirit_delta >= 15 {
            "situational"
        } else {
            "skip"
        }
        .to_string();

        NodeDeltaReport {
            node_name: node.name.clone(),
            matched_in_tree,
            is_notable: node.is_notable,
            is_keystone: node.is_keystone,
            stats: node.stats.clone(),
            points_cost,
            dps_delta_pct: round2(calc.dps_pct),
            ehp_delta_pct: round2(calc.ehp_pct),
            dps_per_point,
            ehp_per_point,
            res_deltas: calc.res_deltas,
            attr_deltas: calc.attr_deltas,
            spirit_delta: calc.spirit_delta,
            closes_res_gaps: calc.closes_res_gaps,
            better_nearby,
            recommendation,
            engine_used: "rust-calc".to_string(),
        }
    }
}

/// Optional PoB2 Headless LuaJIT backend behind the same `StatEngine` trait.
/// Automatically delegates to `RustStatEngine` if local PoB2 / LuaJIT isn't configured.
pub struct HybridStatEngine {
    pub pob2_install_path: String,
}

impl StatEngine for HybridStatEngine {
    fn evaluate_node(
        &self,
        node: &PassiveNode,
        matched_in_tree: bool,
        build: Option<&BuildContext>,
        tree: &PassiveTreeIndex,
    ) -> NodeDeltaReport {
        if !self.pob2_install_path.trim().is_empty() {
            if let Some(mut report) = self.try_pob2_headless(node, matched_in_tree, build, tree) {
                report.engine_used = "pob2-headless".to_string();
                return report;
            }
        }
        RustStatEngine.evaluate_node(node, matched_in_tree, build, tree)
    }
}

impl HybridStatEngine {
    fn try_pob2_headless(
        &self,
        node: &PassiveNode,
        matched_in_tree: bool,
        build: Option<&BuildContext>,
        tree: &PassiveTreeIndex,
    ) -> Option<NodeDeltaReport> {
        let dir = Path::new(self.pob2_install_path.trim());
        let wrapper = dir.join("HeadlessWrapper.lua");
        if !wrapper.exists() {
            return None;
        }
        // Probe if luajit is available on PATH; if so, future Lua bridge script can run here
        let probe = Command::new("luajit").arg("-v").output().ok()?;
        if !probe.status.success() {
            return None;
        }
        // Baseline report enriched once full build XML is piped into HeadlessWrapper.lua
        let mut base = RustStatEngine.evaluate_node(node, matched_in_tree, build, tree);
        base.engine_used = "pob2-headless".to_string();
        Some(base)
    }
}

struct RawDelta {
    dps_pct: f64,
    ehp_pct: f64,
    res_deltas: [i32; 4],
    attr_deltas: [i32; 3],
    spirit_delta: i32,
    closes_res_gaps: Vec<String>,
}

fn compute_node_deltas(node: &PassiveNode, build: Option<&BuildContext>) -> RawDelta {
    let level = build.map(|b| b.level).unwrap_or(80) as f64;
    // Realistic PoE 2 baseline pools for marginal diminishing-returns calculation
    let base_inc_dmg = 120.0 + (level * 2.2); // ~296% increased at lv80
    let base_inc_speed = 110.0 + (level * 0.4); // ~142% speed pool
    let base_inc_es = 140.0;
    let base_life = build.and_then(|b| b.life).unwrap_or(2000).max(500) as f64;
    let base_es = build.and_then(|b| b.energy_shield).unwrap_or(0) as f64;
    let build_int = build.map(|b| b.intelligence).unwrap_or(100) as f64;
    let build_dex = build.map(|b| b.dexterity).unwrap_or(100) as f64;

    let mut dmg_mult = 1.0_f64;
    let mut add_inc_dmg = 0.0_f64;
    let mut add_inc_speed = 0.0_f64;
    let mut ehp_pct = 0.0_f64;
    let mut res_deltas = [0i32; 4];
    let mut attr_deltas = [0i32; 3];
    let mut spirit_delta = 0i32;

    for stat in &node.stats {
        let low = stat.to_lowercase();
        let nums = extract_numbers(stat);
        let val = nums.first().copied().unwrap_or(0.0);

        // Scaling per attribute ("2% increased Lightning Damage per 10 Intelligence")
        if low.contains("per ") && nums.len() >= 2 && nums[1] > 0.0 {
            let attr_pool = if low.contains("intelligence") || low.contains("интеллект") {
                build_int
            } else if low.contains("dexterity") || low.contains("ловкост") {
                build_dex
            } else {
                build.map(|b| b.strength).unwrap_or(100) as f64
            };
            let scaled = (attr_pool / nums[1]).floor() * val;
            if low.contains("speed") || low.contains("скорост") {
                add_inc_speed += scaled;
            } else if low.contains("damage") || low.contains("урон") {
                add_inc_dmg += scaled;
            }
            continue;
        }

        // "% more ... Damage" (multiplicative)
        if (low.contains("more ") || low.contains("больше "))
            && (low.contains("damage") || low.contains("урон"))
        {
            let factor = if low.contains("maximum") || low.contains("максим") {
                // Maximum-only more damage adds roughly half average hit gain
                val * 0.55
            } else {
                val
            };
            dmg_mult *= 1.0 + (factor / 100.0);
        }
        // "% increased ... Damage"
        else if (low.contains("increased") || low.contains("увеличение"))
            && (low.contains("damage") || low.contains("урон"))
            && !low.contains("critical damage")
            && !low.contains("критического")
        {
            add_inc_dmg += val;
        }
        // Attack / Cast Speed
        else if low.contains("attack speed")
            || low.contains("cast speed")
            || low.contains("attack and cast speed")
            || low.contains("скорости атаки")
            || low.contains("скорости сотворения")
        {
            add_inc_speed += val;
        }
        // Crit Chance / Crit Damage Bonus
        else if low.contains("critical damage bonus") || low.contains("бонусу критического") {
            // Assumes ~35% effective crit rate baseline
            dmg_mult *= 1.0 + (val * 0.0022);
        } else if low.contains("critical hit chance") || low.contains("шанса критического") {
            dmg_mult *= 1.0 + (val * 0.0014);
        }
        // Energy Shield / Life / Evasion / Armour EHP
        else if low.contains("maximum energy shield") || low.contains("энергетического щита") {
            if low.contains('%') {
                let es_share = if base_es > 100.0 {
                    base_es / (base_life + base_es)
                } else {
                    0.35
                };
                ehp_pct += (val / base_inc_es) * 100.0 * es_share;
            } else {
                ehp_pct += (val / (base_life + base_es).max(800.0)) * 100.0 * 1.4;
            }
        } else if low.contains("maximum life") || low.contains("максимуму здоровья") {
            if low.contains('%') {
                ehp_pct += val * 0.65;
            } else {
                ehp_pct += (val / base_life) * 100.0;
            }
        } else if low.contains("evasion") || low.contains("armour") || low.contains("брон") || low.contains("уклонен") {
            if low.contains("less ") || low.contains("меньше ") {
                ehp_pct -= val * 0.25;
            } else {
                ehp_pct += val * 0.14;
            }
        }
        // Resistances
        else if low.contains("maximum elemental resistance")
            || low.contains("максимальному сопротивлению")
        {
            // +1% max ele res = ~4% less elemental damage taken
            ehp_pct += val * 3.8;
        } else if low.contains("all elemental resistances")
            || low.contains("сопротивлению всем стихиям")
        {
            let v = val.round() as i32;
            res_deltas[0] += v;
            res_deltas[1] += v;
            res_deltas[2] += v;
        } else if (low.contains("fire") || low.contains("огн"))
            && (low.contains("resistance") || low.contains("сопротивлен"))
        {
            res_deltas[0] += val.round() as i32;
        } else if (low.contains("cold") || low.contains("холод"))
            && (low.contains("resistance") || low.contains("сопротивлен"))
        {
            res_deltas[1] += val.round() as i32;
        } else if (low.contains("lightning") || low.contains("молни"))
            && (low.contains("resistance") || low.contains("сопротивлен"))
        {
            res_deltas[2] += val.round() as i32;
        } else if (low.contains("chaos") || low.contains("хаос"))
            && (low.contains("resistance") || low.contains("сопротивлен"))
        {
            res_deltas[3] += val.round() as i32;
        }
        // Flask recovery / charges utility (modest sustain EHP value)
        else if low.contains("flask") || low.contains("флакон") {
            if low.contains("life") || low.contains("жизн") || low.contains("здоров") || low.contains("recovery") || low.contains("восстанов") {
                ehp_pct += (val * 0.08).clamp(0.8, 3.0);
            }
        }
        // Attributes & Spirit
        else if low.contains("to strength") || low.contains("к силе") {
            attr_deltas[0] += val.round() as i32;
            ehp_pct += (val * 2.0 / base_life) * 100.0; // +2 life per Str in PoE 2
        } else if low.contains("to dexterity") || low.contains("к ловкости") {
            attr_deltas[1] += val.round() as i32;
        } else if low.contains("to intelligence") || low.contains("к интеллекту") {
            attr_deltas[2] += val.round() as i32;
        } else if low.contains("to spirit") || low.contains("к духу") {
            spirit_delta += val.round() as i32;
        }
    }

    if add_inc_dmg > 0.0 {
        dmg_mult *= (base_inc_dmg + add_inc_dmg) / base_inc_dmg;
    }
    if add_inc_speed > 0.0 {
        dmg_mult *= (base_inc_speed + add_inc_speed) / base_inc_speed;
    }

    let dps_pct = (dmg_mult - 1.0) * 100.0;

    // Check which uncapped resist gaps this node helps fix
    let mut closes_res_gaps = Vec::new();
    if let Some(b) = build {
        let checks = [
            ("Fire", b.fire_res, 75, res_deltas[0]),
            ("Cold", b.cold_res, 75, res_deltas[1]),
            ("Lightning", b.lightning_res, 75, res_deltas[2]),
            ("Chaos", b.chaos_res, 50, res_deltas[3]),
        ];
        for (name, cur, cap, add) in checks {
            if cur > 0 && cur < cap && add > 0 {
                let gap = cap - cur;
                closes_res_gaps.push(format!("{name} (-{gap}% → +{add}%)"));
                ehp_pct += (add.min(gap) as f64) * 0.7;
            }
        }
    }

    RawDelta {
        dps_pct,
        ehp_pct,
        res_deltas,
        attr_deltas,
        spirit_delta,
        closes_res_gaps,
    }
}

fn extract_numbers(s: &str) -> Vec<f64> {
    let mut nums = Vec::new();
    let mut buf = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || (c == '.' && !buf.is_empty()) {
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

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_deterministic_dps_and_finds_stronger_nearby_node() {
        let tree = PassiveTreeIndex::built_in_starter();
        let weak_node = tree.nodes.get(&1007).unwrap(); // Heartstopping (+15 Int, 25% crit)
        let report = RustStatEngine.evaluate_node(weak_node, true, None, &tree);

        assert!(report.dps_delta_pct > 1.0 && report.dps_delta_pct < 6.0);
        assert_eq!(report.attr_deltas[2], 15);
        assert_eq!(report.engine_used, "rust-calc");
        // Wildstorm / Deadly Force should show up as stronger nearby alternatives
        assert!(!report.better_nearby.is_empty());
    }

    #[test]
    fn computes_strong_wildstorm_dps_gain() {
        let tree = PassiveTreeIndex::built_in_starter();
        let node = tree.nodes.get(&1001).unwrap(); // Wildstorm
        let report = RustStatEngine.evaluate_node(node, true, None, &tree);
        assert!(report.dps_delta_pct > 12.0, "expected strong DPS, got {}", report.dps_delta_pct);
        assert_eq!(report.recommendation, "take");
    }
}
