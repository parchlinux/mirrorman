use std::path::PathBuf;

use super::{is_command_in_path, EcosystemDetector};
use crate::dev::models::{DevEcosystemKind, DevMirror};

const DAEMON_JSON: &str = "/etc/docker/daemon.json";

#[derive(Default)]
pub struct DockerDetector;

impl DockerDetector {
    pub fn new() -> Self {
        Self
    }

    fn resolve_config_path() -> PathBuf {
        PathBuf::from(DAEMON_JSON)
    }
}

impl EcosystemDetector for DockerDetector {
    fn kind(&self) -> DevEcosystemKind {
        DevEcosystemKind::Docker
    }

    fn is_installed(&self) -> bool {
        is_command_in_path("docker")
    }

    fn get_config_path(&self) -> Option<PathBuf> {
        Some(Self::resolve_config_path())
    }

    fn get_current_mirror(&self) -> Option<String> {
        let path = Self::resolve_config_path();
        if !path.exists() {
            return Some("https://registry-1.docker.io".to_string());
        }
        let content = std::fs::read_to_string(&path).ok()?;
        parse_docker_mirror(&content).or_else(|| Some("https://registry-1.docker.io".to_string()))
    }

    fn set_mirror(&self, mirror: &DevMirror) -> Result<(), String> {
        let path = Self::resolve_config_path();
        let content = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".to_string());
        let updated = update_docker_mirror(&content, &mirror.url)?;
        std::fs::write(&path, &updated).map_err(|e| {
            format!(
                "Cannot write {DAEMON_JSON} ({e}). Run with root permissions or add this to {DAEMON_JSON}:\n{updated}"
            )
        })
    }

    fn reset_mirror(&self) -> Result<(), String> {
        let path = Self::resolve_config_path();
        if !path.exists() {
            return Ok(());
        }
        let content = std::fs::read_to_string(&path).unwrap_or_else(|_| "{}".to_string());
        let updated = reset_docker_mirror(&content)?;
        std::fs::write(&path, &updated).map_err(|e| {
            format!(
                "Cannot write {DAEMON_JSON} ({e}). Run with root permissions to update {DAEMON_JSON}."
            )
        })
    }
}

pub fn parse_docker_mirror(content: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(content).ok()?;
    val.get("registry-mirrors")?
        .as_array()?
        .first()?
        .as_str()
        .map(String::from)
}

pub fn update_docker_mirror(content: &str, url: &str) -> Result<String, String> {
    let mut val: serde_json::Value = if content.trim().is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(content).map_err(|e| format!("Invalid daemon.json: {e}"))?
    };
    let obj = val
        .as_object_mut()
        .ok_or_else(|| "daemon.json root must be a JSON object".to_string())?;
    obj.insert("registry-mirrors".to_string(), serde_json::json!([url]));
    serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
}

pub fn reset_docker_mirror(content: &str) -> Result<String, String> {
    let mut val: serde_json::Value = if content.trim().is_empty() {
        return Ok("{}".to_string());
    } else {
        serde_json::from_str(content).map_err(|e| format!("Invalid daemon.json: {e}"))?
    };
    if let Some(obj) = val.as_object_mut() {
        obj.remove("registry-mirrors");
    }
    serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_docker_update_parse_reset() {
        let initial = r#"{"log-driver":"json-file"}"#;
        let updated = update_docker_mirror(initial, "https://docker.iranserver.com").unwrap();
        assert_eq!(
            parse_docker_mirror(&updated).as_deref(),
            Some("https://docker.iranserver.com")
        );
        assert!(updated.contains("log-driver"));

        let reset = reset_docker_mirror(&updated).unwrap();
        assert!(parse_docker_mirror(&reset).is_none());
        assert!(reset.contains("log-driver"));
    }
}
