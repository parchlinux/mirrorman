use std::collections::HashMap;
use std::path::PathBuf;

use super::models::{DevEcosystemKind, DevMirror};

const DEFAULT_MIRRORS_JSON: &str = include_str!("data/dev_mirrors.json");

pub fn user_custom_mirrors_path() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            PathBuf::from(home).join(".config")
        });
    base.join("mirrorman").join("dev_mirrors.json")
}

pub fn load_curated_mirrors() -> HashMap<String, Vec<DevMirror>> {
    let mut map: HashMap<String, Vec<DevMirror>> =
        serde_json::from_str(DEFAULT_MIRRORS_JSON).unwrap_or_default();

    // Check for user overrides
    let custom_path = user_custom_mirrors_path();
    if custom_path.exists() {
        if let Ok(content) = std::fs::read_to_string(&custom_path) {
            if let Ok(custom_map) =
                serde_json::from_str::<HashMap<String, Vec<DevMirror>>>(&content)
            {
                for (eco, custom_mirrors) in custom_map {
                    let entry = map.entry(eco).or_default();
                    for cm in custom_mirrors {
                        if !entry.iter().any(|m| m.url == cm.url) {
                            entry.push(cm);
                        }
                    }
                }
            }
        }
    }

    map
}

pub fn get_mirrors_for_ecosystem(kind: DevEcosystemKind) -> Vec<DevMirror> {
    let map = load_curated_mirrors();
    map.get(kind.as_str()).cloned().unwrap_or_default()
}

pub fn load_user_custom_mirrors() -> HashMap<String, Vec<DevMirror>> {
    let custom_path = user_custom_mirrors_path();
    let Ok(content) = std::fs::read_to_string(custom_path) else {
        return HashMap::new();
    };
    serde_json::from_str(&content).unwrap_or_default()
}

pub fn save_user_custom_mirrors(map: &HashMap<String, Vec<DevMirror>>) -> Result<(), String> {
    let custom_path = user_custom_mirrors_path();
    if let Some(parent) = custom_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {e}"))?;
    }
    let json = serde_json::to_string_pretty(map)
        .map_err(|e| format!("Failed to serialize custom mirrors: {e}"))?;
    std::fs::write(custom_path, json)
        .map_err(|e| format!("Failed to write custom mirrors: {e}"))
}

pub fn add_custom_mirror(
    kind: DevEcosystemKind,
    name: &str,
    url: &str,
) -> Result<DevMirror, String> {
    let name = name.trim();
    let url = url.trim();
    if name.is_empty() {
        return Err("Mirror name is required".to_string());
    }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Mirror URL must start with http:// or https://".to_string());
    }
    if url.chars().any(char::is_whitespace) {
        return Err("Mirror URL cannot contain whitespace".to_string());
    }

    let mut custom = load_user_custom_mirrors();
    let entry = custom.entry(kind.as_str().to_string()).or_default();
    let normalized = url.trim_end_matches('/');
    if entry
        .iter()
        .any(|m| m.url.trim_end_matches('/') == normalized)
    {
        return Err("A custom mirror with this URL already exists".to_string());
    }

    let mirror = DevMirror {
        name: name.to_string(),
        url: url.to_string(),
        country: "Custom".to_string(),
        country_code: "XX".to_string(),
        official: false,
        ping_url: url.to_string(),
        trusted_host: None,
        speed: None,
    };
    entry.push(mirror.clone());
    save_user_custom_mirrors(&custom)?;
    Ok(mirror)
}

pub fn remove_custom_mirror(kind: DevEcosystemKind, url: &str) -> Result<(), String> {
    let mut custom = load_user_custom_mirrors();
    let normalized = url.trim_end_matches('/');
    if let Some(entry) = custom.get_mut(kind.as_str()) {
        let before = entry.len();
        entry.retain(|m| m.url.trim_end_matches('/') != normalized);
        if entry.len() != before {
            return save_user_custom_mirrors(&custom);
        }
    }
    Ok(())
}
