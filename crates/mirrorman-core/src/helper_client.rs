use crate::helper_guard::{validate_pacman_args, validate_run_command, BLACKARCH_STRAP_SCRIPT};
use zbus::blocking::Connection;

pub struct HelperClient;

const MAX_CONTENT_LEN: usize = 1_000_000;

fn call_helper(
    method: &str,
    body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
) -> Result<zbus::Message, zbus::Error> {
    let conn = Connection::system()?;
    conn.call_method(
        Some("com.parchlinux.mirrorman.Helper"),
        "/com/parchlinux/mirrorman/Helper",
        Some("com.parchlinux.mirrorman.Helper"),
        method,
        body,
    )
}

/// Returns `true` only when the D-Bus helper service itself is unavailable
/// (so falling back to `pkexec` makes sense). Authorization denials and real
/// command failures must be surfaced directly instead of prompting twice.
fn should_fallback_to_pkexec(err: &zbus::Error) -> bool {
    let msg = err.to_string();
    !msg.contains("AccessDenied")
        && !msg.contains("not authorized")
        && !msg.contains("Failed(")
        && (msg.contains("ServiceUnknown")
            || msg.contains("NameHasNoOwner")
            || msg.contains("NoReply")
            || msg.contains("Could not activate")
            || msg.contains("I/O error")
            || msg.contains("Connection refused")
            || msg.contains("No such file or directory"))
}

impl HelperClient {
    pub fn save_mirrorlist(content: &str) -> Result<(), String> {
        if content.len() > MAX_CONTENT_LEN {
            return Err("mirrorlist content too large".to_string());
        }
        match call_helper("SaveMirrorlist", &(content,)) {
            Ok(reply) => match reply.body().deserialize::<bool>() {
                Ok(true) => Ok(()),
                _ => Err("Helper failed to save mirrorlist".to_string()),
            },
            Err(e) if should_fallback_to_pkexec(&e) => Self::fallback_save_mirrorlist(content),
            Err(e) => Err(format!("Authorization or helper error: {e}")),
        }
    }

    pub fn save_pacman_conf(content: &str) -> Result<(), String> {
        if content.len() > MAX_CONTENT_LEN {
            return Err("pacman.conf content too large".to_string());
        }
        match call_helper("SavePacmanConf", &(content,)) {
            Ok(reply) => match reply.body().deserialize::<bool>() {
                Ok(true) => Ok(()),
                _ => Err("Helper failed to save pacman.conf".to_string()),
            },
            Err(e) if should_fallback_to_pkexec(&e) => Self::fallback_save_pacman_conf(content),
            Err(e) => Err(format!("Authorization or helper error: {e}")),
        }
    }

    pub fn run_pacman(args: &[&str]) -> Result<(bool, String, String), String> {
        let vec_args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        validate_pacman_args(&vec_args)?;
        match call_helper("RunPacman", &(vec_args,)) {
            Ok(reply) => reply
                .body()
                .deserialize::<(bool, String, String)>()
                .map_err(|e| format!("Invalid helper reply: {e}")),
            Err(e) if should_fallback_to_pkexec(&e) => Self::fallback_run_pacman(args),
            Err(e) => Err(format!("Authorization or helper error: {e}")),
        }
    }

    pub fn run_command(command: &str, args: &[&str]) -> Result<(bool, String, String), String> {
        let vec_args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        validate_run_command(command, &vec_args)?;
        match call_helper("RunCommand", &(command, vec_args)) {
            Ok(reply) => reply
                .body()
                .deserialize::<(bool, String, String)>()
                .map_err(|e| format!("Invalid helper reply: {e}")),
            Err(e) if should_fallback_to_pkexec(&e) => Self::fallback_run_command(command, args),
            Err(e) => Err(format!("Authorization or helper error: {e}")),
        }
    }

    /// Runs the pinned BlackArch `strap.sh` bootstrap through the dedicated
    /// helper operation. Never falls through to arbitrary shell execution.
    pub fn run_blackarch_strap() -> Result<(bool, String, String), String> {
        match call_helper("RunBlackArchStrap", &()) {
            Ok(reply) => reply
                .body()
                .deserialize::<(bool, String, String)>()
                .map_err(|e| format!("Invalid helper reply: {e}")),
            Err(e) if should_fallback_to_pkexec(&e) => {
                let output = std::process::Command::new("pkexec")
                    .args(["bash", "-c", BLACKARCH_STRAP_SCRIPT])
                    .output()
                    .map_err(|e| format!("Failed to execute pkexec bash: {e}"))?;
                Ok((
                    output.status.success(),
                    String::from_utf8_lossy(&output.stdout).to_string(),
                    String::from_utf8_lossy(&output.stderr).to_string(),
                ))
            }
            Err(e) => Err(format!("Authorization or helper error: {e}")),
        }
    }

    fn fallback_save_mirrorlist(content: &str) -> Result<(), String> {
        use std::io::Write;
        let mut tmp = tempfile::NamedTempFile::new()
            .map_err(|e| format!("Failed to create temp file: {e}"))?;
        tmp.write_all(content.as_bytes())
            .map_err(|e| format!("Failed to write mirrorlist: {e}"))?;
        let temp_path = tmp
            .path()
            .to_str()
            .ok_or("Temp path contains invalid UTF-8")?;
        let status = std::process::Command::new("pkexec")
            .args(["cp", temp_path, "/etc/pacman.d/mirrorlist"])
            .status()
            .map_err(|e| format!("pkexec failed: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("pkexec failed to save mirrorlist".to_string())
        }
    }

    fn fallback_save_pacman_conf(content: &str) -> Result<(), String> {
        use std::io::Write;
        let mut tmp = tempfile::NamedTempFile::new()
            .map_err(|e| format!("Failed to create temp file: {e}"))?;
        tmp.write_all(content.as_bytes())
            .map_err(|e| format!("Failed to write config: {e}"))?;
        let temp_path = tmp
            .path()
            .to_str()
            .ok_or("Temp path contains invalid UTF-8")?;
        let status = std::process::Command::new("pkexec")
            .args(["cp", temp_path, "/etc/pacman.conf"])
            .status()
            .map_err(|e| format!("pkexec failed: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("pkexec failed to save pacman.conf".to_string())
        }
    }

    fn fallback_run_pacman(args: &[&str]) -> Result<(bool, String, String), String> {
        validate_pacman_args(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())?;
        let output = std::process::Command::new("pkexec")
            .arg("pacman")
            .args(args)
            .output()
            .map_err(|e| format!("Failed to execute pkexec pacman: {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        Ok((output.status.success(), stdout, stderr))
    }

    fn fallback_run_command(
        command: &str,
        args: &[&str],
    ) -> Result<(bool, String, String), String> {
        validate_run_command(
            command,
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )?;
        let path = match command {
            "cp" => "cp",
            "pacman-key" => "pacman-key",
            _ => return Err(format!("command '{command}' is not whitelisted")),
        };
        let output = std::process::Command::new("pkexec")
            .arg(path)
            .args(args)
            .output()
            .map_err(|e| format!("Failed to execute pkexec {command}: {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        Ok((output.status.success(), stdout, stderr))
    }
}
