pub mod evaluator;
pub mod ggg_oauth;
pub mod pob2;

use crate::storage::Storage;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const BUILD_STORAGE_KEY: &str = "active_build_profile";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EquippedSlotSummary {
    pub slot: String,
    pub name: String,
    pub base_type: String,
    pub weapon_dps: Option<f64>,
    pub spirit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildContext {
    pub name: String,
    pub class_name: String,
    pub ascendancy: String,
    pub level: u32,
    pub source: String, // "pob2" | "ggg_oauth"
    pub main_skill: String,
    pub dps: Option<f64>,
    pub ehp: Option<f64>,
    pub life: Option<u32>,
    pub energy_shield: Option<u32>,
    pub spirit: Option<u32>,
    pub fire_res: i32,
    pub cold_res: i32,
    pub lightning_res: i32,
    pub chaos_res: i32,
    pub strength: u32,
    pub dexterity: u32,
    pub intelligence: u32,
    pub passive_node_ids: Vec<u32>,
    pub equipped: HashMap<String, EquippedSlotSummary>,
    pub notes: String,
    pub imported_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FitKind {
    Positive,
    Warning,
    Neutral,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildFitNote {
    pub kind: FitKind,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BuildFitReport {
    pub build_name: String,
    pub notes: Vec<BuildFitNote>,
    pub has_upgrade_signal: bool,
}

pub fn load_active_build(storage: &Storage) -> Option<BuildContext> {
    let raw = storage.get_kv(BUILD_STORAGE_KEY)?;
    serde_json::from_str(&raw).ok()
}

pub fn save_active_build(storage: &Storage, build: &BuildContext) -> Result<(), String> {
    let json = serde_json::to_string(build).map_err(|e| format!("Serialize build error: {e}"))?;
    storage.set_kv(BUILD_STORAGE_KEY, &json)
}

pub fn clear_active_build(storage: &Storage) -> Result<(), String> {
    storage.delete_kv(BUILD_STORAGE_KEY)
}

/// Opens an https:// URL safely in the user's default browser without extra Tauri plugins.
pub fn open_external_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://127.0.0.1") {
        return Err("Refusing to open non-HTTPS URL".to_string());
    }

    #[cfg(windows)]
    {
        // Use rundll32 url.dll,FileProtocolHandler to avoid cmd.exe '&' escaping pitfalls
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", trimmed])
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
        Ok(())
    }
}
