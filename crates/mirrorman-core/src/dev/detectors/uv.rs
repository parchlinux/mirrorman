use std::path::PathBuf;

use super::{is_command_in_path, EcosystemDetector};
use crate::dev::models::{DevEcosystemKind, DevMirror};

#[derive(Default)]
pub struct UvDetector;

impl UvDetector {
    pub fn new() -> Self {
        Self
    }

    fn resolve_config_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        let xdg_config = std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(&home).join(".config"));
        xdg_config.join("uv").join("uv.toml")
    }
}

impl EcosystemDetector for UvDetector {
    fn kind(&self) -> DevEcosystemKind {
        DevEcosystemKind::Uv
    }

    fn is_installed(&self) -> bool {
        is_command_in_path("uv")
    }

    fn get_config_path(&self) -> Option<PathBuf> {
        Some(Self::resolve_config_path())
    }

    fn get_current_mirror(&self) -> Option<String> {
        let path = Self::resolve_config_path();
        if !path.exists() {
            return Some("https://pypi.org/simple".to_string());
        }
        let content = std::fs::read_to_string(&path).ok()?;
        parse_uv_index_url(&content).or_else(|| Some("https://pypi.org/simple".to_string()))
    }

    fn set_mirror(&self, mirror: &DevMirror) -> Result<(), String> {
        let path = Self::resolve_config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create uv config dir: {e}"))?;
        }
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = update_uv_index_url(&content, &mirror.url);
        std::fs::write(&path, updated).map_err(|e| format!("Failed to write uv.toml: {e}"))
    }

    fn reset_mirror(&self) -> Result<(), String> {
        let path = Self::resolve_config_path();
        if !path.exists() {
            return Ok(());
        }
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = reset_uv_index_url(&content);
        if updated.trim().is_empty() {
            let _ = std::fs::remove_file(&path);
        } else {
            std::fs::write(&path, updated).map_err(|e| format!("Failed to write uv.toml: {e}"))?;
        }
        Ok(())
    }
}

pub fn parse_uv_index_url(content: &str) -> Option<String> {
    let mut in_index = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[[index]]" {
            in_index = true;
            continue;
        }
        if trimmed.starts_with('[') && trimmed != "[[index]]" {
            in_index = false;
            continue;
        }
        if in_index {
            if let Some((k, v)) = trimmed.split_once('=') {
                if k.trim() == "url" {
                    return Some(v.trim().trim_matches('"').trim_matches('\'').to_string());
                }
            }
        }
    }
    None
}

pub fn update_uv_index_url(content: &str, url: &str) -> String {
    let cleaned = reset_uv_index_url(content);
    let block = format!("[[index]]\nurl = \"{url}\"\ndefault = true\n");
    if cleaned.trim().is_empty() {
        block
    } else {
        format!("{}\n{block}", cleaned.trim_end())
    }
}

pub fn reset_uv_index_url(content: &str) -> String {
    let mut out = Vec::new();
    let mut skip_index = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[[index]]" {
            skip_index = true;
            continue;
        }
        if trimmed.starts_with('[') {
            skip_index = false;
        }
        if !skip_index {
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
    fn test_uv_update_parse_reset() {
        let updated = update_uv_index_url("", "https://pypi.tuna.tsinghua.edu.cn/simple");
        assert_eq!(
            parse_uv_index_url(&updated).as_deref(),
            Some("https://pypi.tuna.tsinghua.edu.cn/simple")
        );
        let reset = reset_uv_index_url(&updated);
        assert!(reset.trim().is_empty());
    }
}
