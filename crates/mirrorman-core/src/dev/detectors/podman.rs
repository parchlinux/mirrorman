use std::path::PathBuf;

use super::{is_command_in_path, EcosystemDetector};
use crate::dev::models::{DevEcosystemKind, DevMirror};

#[derive(Default)]
pub struct PodmanDetector;

impl PodmanDetector {
    pub fn new() -> Self {
        Self
    }

    fn resolve_config_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        let xdg_config = std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(&home).join(".config"));
        xdg_config.join("containers").join("registries.conf")
    }
}

impl EcosystemDetector for PodmanDetector {
    fn kind(&self) -> DevEcosystemKind {
        DevEcosystemKind::Podman
    }

    fn is_installed(&self) -> bool {
        is_command_in_path("podman")
    }

    fn get_config_path(&self) -> Option<PathBuf> {
        Some(Self::resolve_config_path())
    }

    fn get_current_mirror(&self) -> Option<String> {
        let path = Self::resolve_config_path();
        if !path.exists() {
            return Some("https://docker.io".to_string());
        }
        let content = std::fs::read_to_string(&path).ok()?;
        parse_podman_mirror(&content).or_else(|| Some("https://docker.io".to_string()))
    }

    fn set_mirror(&self, mirror: &DevMirror) -> Result<(), String> {
        let path = Self::resolve_config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create containers config dir: {e}"))?;
        }
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = update_podman_mirror(&content, &mirror.url);
        std::fs::write(&path, updated)
            .map_err(|e| format!("Failed to write registries.conf: {e}"))
    }

    fn reset_mirror(&self) -> Result<(), String> {
        let path = Self::resolve_config_path();
        if !path.exists() {
            return Ok(());
        }
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = reset_podman_mirror(&content);
        if updated.trim().is_empty() {
            let _ = std::fs::remove_file(&path);
        } else {
            std::fs::write(&path, updated)
                .map_err(|e| format!("Failed to write registries.conf: {e}"))?;
        }
        Ok(())
    }
}

fn strip_scheme(url: &str) -> &str {
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
}

pub fn parse_podman_mirror(content: &str) -> Option<String> {
    let mut in_mirror = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[[registry.mirror]]" {
            in_mirror = true;
            continue;
        }
        if trimmed.starts_with('[') && trimmed != "[[registry.mirror]]" {
            in_mirror = false;
            continue;
        }
        if in_mirror {
            if let Some((k, v)) = trimmed.split_once('=') {
                if k.trim() == "location" {
                    let host = v.trim().trim_matches('"').trim_matches('\'');
                    if !host.is_empty() {
                        return Some(format!("https://{host}"));
                    }
                }
            }
        }
    }
    None
}

pub fn update_podman_mirror(content: &str, url: &str) -> String {
    let host = strip_scheme(url);
    let cleaned = reset_podman_mirror(content);
    let block = format!(
        "[[registry]]\nprefix = \"docker.io\"\nlocation = \"docker.io\"\n\n[[registry.mirror]]\nlocation = \"{host}\"\n"
    );
    if cleaned.trim().is_empty() {
        block
    } else {
        format!("{}\n\n{block}", cleaned.trim_end())
    }
}

pub fn reset_podman_mirror(content: &str) -> String {
    let mut out = Vec::new();
    let mut skip_block = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[[registry]]" {
            skip_block = true;
            continue;
        }
        if trimmed == "[[registry.mirror]]" {
            skip_block = true;
            continue;
        }
        if trimmed.starts_with('[') {
            skip_block = false;
        }
        if !skip_block {
            out.push(line);
        }
    }
    let mut s = out.join("\n");
    if !s.is_empty() && !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_podman_update_parse_reset() {
        let updated = update_podman_mirror("", "https://docker.iranserver.com");
        assert_eq!(
            parse_podman_mirror(&updated).as_deref(),
            Some("https://docker.iranserver.com")
        );
        let reset = reset_podman_mirror(&updated);
        assert!(reset.trim().is_empty());
    }
}
