use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirrorTemplate {
    pub name: String,
    pub created_at: String,
    pub mirrors: Vec<TemplateMirror>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateMirror {
    pub url: String,
    pub country: String,
    pub protocol: String,
    pub enabled: bool,
}

impl MirrorTemplate {
    fn get_templates_dir() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home".to_string());
        let config_base = std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(format!("{home}/.config")));
        let mut dir = config_base;
        dir.push("mirrorman");
        dir.push("templates");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn list_all() -> Vec<Self> {
        let dir = Self::get_templates_dir();
        let mut templates = Vec::new();
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if entry.path().extension().and_then(|s| s.to_str()) == Some("json") {
                    if let Ok(content) = fs::read_to_string(entry.path()) {
                        if let Ok(tpl) = serde_json::from_str::<Self>(&content) {
                            templates.push(tpl);
                        }
                    }
                }
            }
        }
        templates.sort_by(|a, b| a.name.cmp(&b.name));
        templates
    }

    fn sanitize_filename(name: &str) -> Result<String, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Template name cannot be empty".to_string());
        }
        if trimmed.contains("..") || trimmed.starts_with('.') {
            return Err("Template name cannot contain '..' or start with '.'".to_string());
        }
        if trimmed.contains(['/', '\\', '\0']) || trimmed.chars().any(char::is_control) {
            return Err("Template name contains invalid path characters".to_string());
        }
        let cleaned: String = trimmed
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if cleaned.trim_matches('_').is_empty() {
            return Err("Template name must contain at least one letter or number".to_string());
        }
        Ok(format!("{cleaned}.json"))
    }

    pub fn save(name: &str, mirrors: &[crate::mirror_manager::Mirror]) -> Result<(), String> {
        let safe_filename = Self::sanitize_filename(name)?;
        let mut dir = Self::get_templates_dir();
        dir.push(safe_filename);

        let template_mirrors = mirrors
            .iter()
            .map(|m| TemplateMirror {
                url: m.url.clone(),
                country: m.country.clone(),
                protocol: m.protocol.clone(),
                enabled: m.enabled,
            })
            .collect();

        let tpl = Self {
            name: name.trim().to_string(),
            created_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            mirrors: template_mirrors,
        };

        let json = serde_json::to_string_pretty(&tpl).map_err(|e| e.to_string())?;
        fs::write(dir, json).map_err(|e| format!("Failed to write template: {e}"))
    }

    pub fn delete(name: &str) -> Result<(), String> {
        let safe_filename = Self::sanitize_filename(name)?;
        let mut dir = Self::get_templates_dir();
        dir.push(safe_filename);
        if dir.exists() {
            fs::remove_file(dir).map_err(|e| format!("Failed to delete template: {e}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_filename_rejects_traversal() {
        assert!(MirrorTemplate::sanitize_filename("").is_err());
        assert!(MirrorTemplate::sanitize_filename("..").is_err());
        assert!(MirrorTemplate::sanitize_filename("../evil").is_err());
        assert!(MirrorTemplate::sanitize_filename("a/b").is_err());
        assert!(MirrorTemplate::sanitize_filename("a\\b").is_err());
        assert!(MirrorTemplate::sanitize_filename(".hidden").is_err());
        assert_eq!(
            MirrorTemplate::sanitize_filename("Fast EU Mirrors").unwrap(),
            "Fast_EU_Mirrors.json"
        );
    }
}
