use std::path::PathBuf;

use super::{is_command_in_path, EcosystemDetector};
use crate::dev::models::{DevEcosystemKind, DevMirror};

#[derive(Default)]
pub struct YarnDetector;

impl YarnDetector {
    pub fn new() -> Self {
        Self
    }

    fn resolve_config_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join(".yarnrc")
    }
}

impl EcosystemDetector for YarnDetector {
    fn kind(&self) -> DevEcosystemKind {
        DevEcosystemKind::Yarn
    }

    fn is_installed(&self) -> bool {
        is_command_in_path("yarn")
    }

    fn get_config_path(&self) -> Option<PathBuf> {
        Some(Self::resolve_config_path())
    }

    fn get_current_mirror(&self) -> Option<String> {
        let path = Self::resolve_config_path();
        if !path.exists() {
            return Some("https://registry.yarnpkg.com/".to_string());
        }
        let content = std::fs::read_to_string(&path).ok()?;
        parse_yarn_registry(&content).or_else(|| Some("https://registry.yarnpkg.com/".to_string()))
    }

    fn set_mirror(&self, mirror: &DevMirror) -> Result<(), String> {
        let path = Self::resolve_config_path();
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = update_yarn_registry(&content, &mirror.url);
        std::fs::write(&path, updated).map_err(|e| format!("Failed to write .yarnrc: {e}"))
    }

    fn reset_mirror(&self) -> Result<(), String> {
        let path = Self::resolve_config_path();
        if !path.exists() {
            return Ok(());
        }
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = reset_yarn_registry(&content);
        if updated.trim().is_empty() {
            let _ = std::fs::remove_file(&path);
        } else {
            std::fs::write(&path, updated).map_err(|e| format!("Failed to write .yarnrc: {e}"))?;
        }
        Ok(())
    }
}

pub fn parse_yarn_registry(content: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("registry") {
            let val = rest.trim().trim_matches('"').trim_matches('\'');
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

pub fn update_yarn_registry(content: &str, url: &str) -> String {
    let mut found = false;
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('#') && trimmed.starts_with("registry ") {
            out.push(format!("registry \"{url}\""));
            found = true;
        } else {
            out.push(line.to_string());
        }
    }
    if !found {
        out.push(format!("registry \"{url}\""));
    }
    let mut s = out.join("\n");
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

pub fn reset_yarn_registry(content: &str) -> String {
    let out: Vec<&str> = content
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            trimmed.starts_with('#') || !trimmed.starts_with("registry ")
        })
        .collect();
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
    fn test_yarn_update_parse_reset() {
        let updated = update_yarn_registry("save-prefix \"^\"\n", "https://registry.npmmirror.com/");
        assert_eq!(
            parse_yarn_registry(&updated).as_deref(),
            Some("https://registry.npmmirror.com/")
        );
        let reset = reset_yarn_registry(&updated);
        assert!(reset.contains("save-prefix"));
        assert!(!reset.contains("npmmirror"));
    }
}
