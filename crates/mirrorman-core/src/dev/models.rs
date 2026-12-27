use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DevMirror {
    pub name: String,
    pub url: String,
    pub country: String,
    pub country_code: String,
    pub official: bool,
    pub ping_url: String,
    #[serde(default)]
    pub trusted_host: Option<String>,
    #[serde(default)]
    pub speed: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DevEcosystemKind {
    Pip,
    Uv,
    Npm,
    Pnpm,
    Yarn,
    Cargo,
    Go,
    Gem,
    Composer,
    Docker,
    Podman,
}

impl DevEcosystemKind {
    pub const ALL: [DevEcosystemKind; 11] = [
        DevEcosystemKind::Pip,
        DevEcosystemKind::Uv,
        DevEcosystemKind::Npm,
        DevEcosystemKind::Pnpm,
        DevEcosystemKind::Yarn,
        DevEcosystemKind::Cargo,
        DevEcosystemKind::Go,
        DevEcosystemKind::Gem,
        DevEcosystemKind::Composer,
        DevEcosystemKind::Docker,
        DevEcosystemKind::Podman,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            DevEcosystemKind::Pip => "pip",
            DevEcosystemKind::Uv => "uv",
            DevEcosystemKind::Npm => "npm",
            DevEcosystemKind::Pnpm => "pnpm",
            DevEcosystemKind::Yarn => "yarn",
            DevEcosystemKind::Cargo => "cargo",
            DevEcosystemKind::Go => "go",
            DevEcosystemKind::Gem => "gem",
            DevEcosystemKind::Composer => "composer",
            DevEcosystemKind::Docker => "docker",
            DevEcosystemKind::Podman => "podman",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            DevEcosystemKind::Pip => "Python (pip)",
            DevEcosystemKind::Uv => "Python (uv)",
            DevEcosystemKind::Npm => "Node.js (npm)",
            DevEcosystemKind::Pnpm => "Node.js (pnpm)",
            DevEcosystemKind::Yarn => "Node.js (yarn)",
            DevEcosystemKind::Cargo => "Rust (cargo)",
            DevEcosystemKind::Go => "Go (GOPROXY)",
            DevEcosystemKind::Gem => "Ruby (gem)",
            DevEcosystemKind::Composer => "PHP (composer)",
            DevEcosystemKind::Docker => "Docker (Registry)",
            DevEcosystemKind::Podman => "Podman (Registry)",
        }
    }

    pub fn command_name(&self) -> &'static str {
        match self {
            DevEcosystemKind::Pip => "pip",
            DevEcosystemKind::Uv => "uv",
            DevEcosystemKind::Npm => "npm",
            DevEcosystemKind::Pnpm => "pnpm",
            DevEcosystemKind::Yarn => "yarn",
            DevEcosystemKind::Cargo => "cargo",
            DevEcosystemKind::Go => "go",
            DevEcosystemKind::Gem => "gem",
            DevEcosystemKind::Composer => "composer",
            DevEcosystemKind::Docker => "docker",
            DevEcosystemKind::Podman => "podman",
        }
    }

    pub fn icon_name(&self) -> &'static str {
        match self {
            DevEcosystemKind::Pip | DevEcosystemKind::Uv => "application-x-python-bytecode",
            DevEcosystemKind::Npm | DevEcosystemKind::Pnpm | DevEcosystemKind::Yarn => {
                "application-x-javascript"
            }
            DevEcosystemKind::Cargo => "application-x-rust",
            DevEcosystemKind::Go => "application-x-go",
            DevEcosystemKind::Gem => "application-x-ruby",
            DevEcosystemKind::Composer => "application-x-php",
            DevEcosystemKind::Docker | DevEcosystemKind::Podman => "application-x-executable",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "pip" | "python" | "pypi" => Some(DevEcosystemKind::Pip),
            "uv" => Some(DevEcosystemKind::Uv),
            "npm" | "node" | "nodejs" => Some(DevEcosystemKind::Npm),
            "pnpm" => Some(DevEcosystemKind::Pnpm),
            "yarn" => Some(DevEcosystemKind::Yarn),
            "cargo" | "rust" | "crates" => Some(DevEcosystemKind::Cargo),
            "go" | "golang" | "goproxy" => Some(DevEcosystemKind::Go),
            "gem" | "ruby" | "rubygems" => Some(DevEcosystemKind::Gem),
            "composer" | "php" | "packagist" => Some(DevEcosystemKind::Composer),
            "docker" => Some(DevEcosystemKind::Docker),
            "podman" => Some(DevEcosystemKind::Podman),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcosystemStatus {
    pub kind: DevEcosystemKind,
    pub name: String,
    pub command: String,
    pub is_installed: bool,
    pub config_path: Option<String>,
    pub current_mirror: Option<String>,
    pub active_mirror_name: Option<String>,
    pub mirrors: Vec<DevMirror>,
}
