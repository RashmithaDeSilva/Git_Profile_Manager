//! Wrapper around the `git config` CLI for applying and inspecting Git profiles.

use std::env;
use std::process::Command;

use crate::profile::Profile;

/// Where `git config` changes should be written or read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigScope {
    /// Applies to the user's global `~/.gitconfig` (`git config --global`).
    Global,
    /// Applies only to the current Git repository (`.git/config`, `git config --local`).
    Local,
}

impl ConfigScope {
    /// Returns the CLI flag passed to `git config`.
    pub fn as_flag(self) -> &'static str {
        match self {
            ConfigScope::Global => "--global",
            ConfigScope::Local => "--local",
        }
    }

    /// Returns a human-readable label for terminal output.
    pub fn label(self) -> &'static str {
        match self {
            ConfigScope::Global => "global",
            ConfigScope::Local => "local (current repository)",
        }
    }
}

/// Snapshot of the currently configured Git identity settings.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CurrentGitConfig {
    pub name: Option<String>,
    pub email: Option<String>,
    pub ssh_command: Option<String>,
    pub signing_key: Option<String>,
    pub gpg_sign: Option<String>,
}

/// Applies a saved `Profile` to Git using either `--global` or `--local` scope.
///
/// - Always sets `user.name` and `user.email`.
/// - Sets `core.sshCommand` if `ssh_key` is present; otherwise unsets it in this scope
///   so an old profile's SSH key does not stay active.
/// - Sets `user.signingkey` and `commit.gpgsign = true` if `gpg_key` is present;
///   otherwise unsets both in this scope.
pub fn apply_profile(profile: &Profile, scope: ConfigScope) -> Result<(), String> {
    if scope == ConfigScope::Local {
        ensure_inside_git_repo()?;
    }

    // 1. Required identity fields
    git_config_set(scope, "user.name", &profile.name)?;
    git_config_set(scope, "user.email", &profile.email)?;

    // 2. Optional SSH key
    match &profile.ssh_key {
        Some(key_path) => {
            let ssh_cmd = build_ssh_command(key_path);
            git_config_set(scope, "core.sshCommand", &ssh_cmd)?;
        }
        None => {
            git_config_unset(scope, "core.sshCommand")?;
        }
    }

    // 3. Optional GPG signing key
    match &profile.gpg_key {
        Some(gpg_key) => {
            git_config_set(scope, "user.signingkey", gpg_key)?;
            git_config_set(scope, "commit.gpgsign", "true")?;
        }
        None => {
            git_config_unset(scope, "user.signingkey")?;
            git_config_unset(scope, "commit.gpgsign")?;
        }
    }

    Ok(())
}

/// Reads the currently active Git identity settings.
///
/// Pass `None` for the effective config (local overrides global when inside a repo),
/// or `Some(ConfigScope::Global / Local)` for a specific scope.
pub fn read_current_config(scope: Option<ConfigScope>) -> Result<CurrentGitConfig, String> {
    if scope == Some(ConfigScope::Local) {
        ensure_inside_git_repo()?;
    }

    Ok(CurrentGitConfig {
        name: git_config_get(scope, "user.name")?,
        email: git_config_get(scope, "user.email")?,
        ssh_command: git_config_get(scope, "core.sshCommand")?,
        signing_key: git_config_get(scope, "user.signingkey")?,
        gpg_sign: git_config_get(scope, "commit.gpgsign")?,
    })
}

/// Builds a safe `core.sshCommand` value for the given private key path.
///
/// Expands a leading `~/` to `$HOME/` and safely single-quotes the path so paths
/// containing spaces still work reliably.
pub fn build_ssh_command(key_path: &str) -> String {
    let expanded = if let Some(rest) = key_path.strip_prefix("~/") {
        match env::var("HOME") {
            Ok(home) if !home.is_empty() => format!("{}/{}", home.trim_end_matches('/'), rest),
            _ => key_path.to_string(),
        }
    } else {
        key_path.to_string()
    };

    // Safely single-quote the key path for POSIX sh
    let quoted = expanded.replace('\'', "'\\''");
    format!("ssh -i '{}' -o IdentitiesOnly=yes", quoted)
}

/// Checks whether the current working directory is inside a Git repository.
fn ensure_inside_git_repo() -> Result<(), String> {
    let output = Command::new("git")
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .map_err(|e| format!("Failed to run 'git': {}. Is Git installed?", e))?;

    if output.status.success() {
        Ok(())
    } else {
        Err("Not inside a Git repository. Run this inside a repo or omit --local to use global config.".to_string())
    }
}

/// Runs `git config <scope> <key> <value>`.
fn git_config_set(scope: ConfigScope, key: &str, value: &str) -> Result<(), String> {
    let output = Command::new("git")
        .args(["config", scope.as_flag(), key, value])
        .output()
        .map_err(|e| format!("Failed to run 'git': {}. Is Git installed?", e))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(format!("git config failed for '{}': {}", key, stderr))
    }
}

/// Runs `git config <scope> --unset-all <key>`.
/// Exit code 5 means the key was not set in that scope, which is treated as success.
fn git_config_unset(scope: ConfigScope, key: &str) -> Result<(), String> {
    let output = Command::new("git")
        .args(["config", scope.as_flag(), "--unset-all", key])
        .output()
        .map_err(|e| format!("Failed to run 'git': {}. Is Git installed?", e))?;

    if output.status.success() || output.status.code() == Some(5) {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(format!(
            "Failed to unset git config '{}': {}",
            key, stderr
        ))
    }
}

/// Runs `git config [scope] --get <key>`.
/// Returns `Ok(None)` if the key is not set (exit code 1).
fn git_config_get(scope: Option<ConfigScope>, key: &str) -> Result<Option<String>, String> {
    let mut cmd = Command::new("git");
    cmd.arg("config");
    if let Some(s) = scope {
        cmd.arg(s.as_flag());
    }
    cmd.args(["--get", key]);

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to run 'git': {}. Is Git installed?", e))?;

    if output.status.success() {
        let val = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if val.is_empty() {
            Ok(None)
        } else {
            Ok(Some(val))
        }
    } else if output.status.code() == Some(1) {
        // Exit code 1 simply means the key does not exist in git config
        Ok(None)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(format!("Failed to read git config '{}': {}", key, stderr))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_safe_ssh_command_with_spaces() {
        let cmd = build_ssh_command("/tmp/my keys/id_ed25519");
        assert_eq!(cmd, "ssh -i '/tmp/my keys/id_ed25519' -o IdentitiesOnly=yes");
    }
}
