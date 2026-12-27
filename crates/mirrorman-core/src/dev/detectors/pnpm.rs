use std::path::PathBuf;

use super::npm::{parse_npm_registry, reset_npm_registry, update_npm_registry};
use super::{is_command_in_path, EcosystemDetector};
use crate::dev::models::{DevEcosystemKind, DevMirror};

#[derive(Default)]
pub struct PnpmDetector;

impl PnpmDetector {
    pub fn new() -> Self {
        Self
    }

    fn resolve_config_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        let xdg_config = std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(&home).join(".config"));
        xdg_config.join("pnpm").join("rc")
    }
}

impl EcosystemDetector for PnpmDetector {
    fn kind(&self) -> DevEcosystemKind {
        DevEcosystemKind::Pnpm
    }

    fn is_installed(&self) -> bool {
        is_command_in_path("pnpm")
    }

    fn get_config_path(&self) -> Option<PathBuf> {
        Some(Self::resolve_config_path())
    }

    fn get_current_mirror(&self) -> Option<String> {
        let path = Self::resolve_config_path();
        if !path.exists() {
            return Some("https://registry.npmjs.org/".to_string());
        }
        let content = std::fs::read_to_string(&path).ok()?;
        parse_npm_registry(&content).or_else(|| Some("https://registry.npmjs.org/".to_string()))
    }

    fn set_mirror(&self, mirror: &DevMirror) -> Result<(), String> {
        let path = Self::resolve_config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create pnpm config dir: {e}"))?;
        }
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = update_npm_registry(&content, &mirror.url);
        std::fs::write(&path, updated).map_err(|e| format!("Failed to write pnpm rc: {e}"))
    }

    fn reset_mirror(&self) -> Result<(), String> {
        let path = Self::resolve_config_path();
        if !path.exists() {
            return Ok(());
        }
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = reset_npm_registry(&content);
        if updated.trim().is_empty() {
            let _ = std::fs::remove_file(&path);
        } else {
            std::fs::write(&path, updated).map_err(|e| format!("Failed to write pnpm rc: {e}"))?;
        }
        Ok(())
    }
}
