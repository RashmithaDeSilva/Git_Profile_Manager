//! End-to-end integration tests for the `gitpm` binary.
//!
//! Every test runs inside its own isolated temporary `HOME` directory so it never
//! touches the developer's real `~/.gitconfig` or `~/.local/share/git-profile-manager/profiles.json`.

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEST_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Isolated test sandbox containing a temporary `HOME` and optional Git repo.
struct TestEnv {
    root: PathBuf,
    home: PathBuf,
}

impl TestEnv {
    fn new(name: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = env::temp_dir().join(format!("gitpm_it_{}_{}_{}", name, nanos, id));
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        Self { root, home }
    }

    /// Path where `gitpm` stores profiles inside this test's isolated HOME.
    fn profiles_json_path(&self) -> PathBuf {
        self.home
            .join(".local")
            .join("share")
            .join("git-profile-manager")
            .join("profiles.json")
    }

    /// Path to the isolated global gitconfig file.
    fn global_gitconfig(&self) -> PathBuf {
        self.home.join(".gitconfig")
    }

    /// Creates and initializes a temporary Git repository inside this test sandbox.
    fn create_git_repo(&self, dir_name: &str) -> PathBuf {
        let repo = self.root.join(dir_name);
        fs::create_dir_all(&repo).unwrap();
        let status = Command::new("git")
            .arg("init")
            .current_dir(&repo)
            .env("HOME", &self.home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.global_gitconfig())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "git init failed");
        repo
    }

    /// Runs the compiled `gitpm` binary inside `cwd` with optional stdin text.
    fn run_gitpm(&self, args: &[&str], cwd: &Path, stdin_input: Option<&str>) -> Output {
        let bin = env!("CARGO_BIN_EXE_gitpm");
        let mut cmd = Command::new(bin);
        cmd.args(args)
            .current_dir(cwd)
            .env("HOME", &self.home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.global_gitconfig())
            .env_remove("GITPM_PROFILES_PATH")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if stdin_input.is_some() {
            cmd.stdin(Stdio::piped());
        } else {
            cmd.stdin(Stdio::null());
        }

        let mut child = cmd.spawn().expect("failed to launch gitpm binary");
        if let Some(input) = stdin_input {
            child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
        }

        child.wait_with_output().unwrap()
    }

    /// Reads a git config value in the isolated sandbox.
    fn git_config_get(&self, scope_flag: &str, key: &str, cwd: &Path) -> Option<String> {
        let output = Command::new("git")
            .args(["config", scope_flag, "--get", key])
            .current_dir(cwd)
            .env("HOME", &self.home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.global_gitconfig())
            .output()
            .unwrap();

        if output.status.success() {
            Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
        } else {
            None
        }
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn help_and_version_commands_succeed() {
    let env = TestEnv::new("help_version");

    let help = env.run_gitpm(&["help"], &env.root, None);
    assert!(help.status.success());
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert!(stdout.contains("gitpm"));
    assert!(stdout.contains("set, add"));
    assert!(stdout.contains("profiles.json"));

    let version = env.run_gitpm(&["--version"], &env.root, None);
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains("gitpm "));
}

#[test]
fn crud_operations_and_json_persistence() {
    let env = TestEnv::new("crud");

    // 1. Add profile via flags (with optional SSH + GPG)
    let out = env.run_gitpm(
        &[
            "set",
            "--id",
            "work",
            "--name",
            "Rashmitha Work",
            "--email",
            "rashmitha@company.com",
            "--ssh",
            "~/.ssh/id_work",
            "--gpg",
            "KEY123",
        ],
        &env.root,
        None,
    );
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 2. Add second profile interactively (only required fields; skip SSH & GPG with Enter)
    let interactive_input = "personal\nRashmitha\nrashmitha@gmail.com\n\n\n";
    let out = env.run_gitpm(&["set"], &env.root, Some(interactive_input));
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Verify JSON file exists at ~/.local/share/git-profile-manager/profiles.json
    let json_text = fs::read_to_string(env.profiles_json_path()).unwrap();
    assert!(json_text.contains("\"id\": \"work\""));
    assert!(json_text.contains("\"id\": \"personal\""));
    assert!(json_text.contains("\"ssh_key\": \"~/.ssh/id_work\""));
    assert!(json_text.contains("\"gpg_key\": null"));

    // 3. List profiles
    let list = env.run_gitpm(&["list"], &env.root, None);
    assert!(list.status.success());
    let list_out = String::from_utf8_lossy(&list.stdout);
    assert!(list_out.contains("[work] Rashmitha Work <rashmitha@company.com>"));
    assert!(list_out.contains("[personal] Rashmitha <rashmitha@gmail.com>"));

    // 4. Update profile (change email and clear SSH key)
    let upd = env.run_gitpm(
        &[
            "update",
            "work",
            "--email",
            "lead@company.com",
            "--clear-ssh",
        ],
        &env.root,
        None,
    );
    assert!(upd.status.success());

    let updated_json = fs::read_to_string(env.profiles_json_path()).unwrap();
    assert!(updated_json.contains("\"email\": \"lead@company.com\""));
    assert!(!updated_json.contains("~/.ssh/id_work"));

    // 5. Remove profile by unique ID
    let rm = env.run_gitpm(&["remove", "work"], &env.root, None);
    assert!(rm.status.success());

    let list_after = env.run_gitpm(&["list"], &env.root, None);
    let list_after_out = String::from_utf8_lossy(&list_after.stdout);
    assert!(!list_after_out.contains("[work]"));
    assert!(list_after_out.contains("[personal]"));

    // 6. Removing non-existent profile returns error
    let rm_missing = env.run_gitpm(&["remove", "does-not-exist"], &env.root, None);
    assert!(!rm_missing.status.success());
}

#[test]
fn switching_global_and_local_git_configs() {
    let env = TestEnv::new("switch");
    let repo = env.create_git_repo("demo-repo");

    // Create two profiles: one full (with SSH + GPG), one minimal (name + email only)
    assert!(env
        .run_gitpm(
            &[
                "set",
                "--id",
                "work",
                "--name",
                "Work User",
                "--email",
                "work@corp.com",
                "--ssh",
                "~/.ssh/id_work",
                "--gpg",
                "GPG999",
            ],
            &env.root,
            None,
        )
        .status
        .success());

    assert!(env
        .run_gitpm(
            &[
                "set",
                "--id",
                "personal",
                "--name",
                "Personal User",
                "--email",
                "me@home.com",
            ],
            &env.root,
            None,
        )
        .status
        .success());

    // Switch globally (default) to "work"
    let use_work = env.run_gitpm(&["use", "work"], &env.root, None);
    assert!(use_work.status.success());

    assert_eq!(
        env.git_config_get("--global", "user.name", &env.root).as_deref(),
        Some("Work User")
    );
    assert_eq!(
        env.git_config_get("--global", "user.email", &env.root).as_deref(),
        Some("work@corp.com")
    );
    let ssh_cmd = env
        .git_config_get("--global", "core.sshCommand", &env.root)
        .expect("core.sshCommand should be set");
    assert!(ssh_cmd.contains("id_work"));
    assert_eq!(
        env.git_config_get("--global", "user.signingkey", &env.root)
            .as_deref(),
        Some("GPG999")
    );
    assert_eq!(
        env.git_config_get("--global", "commit.gpgsign", &env.root)
            .as_deref(),
        Some("true")
    );

    // Switch ONLY the local repo to "personal" using `-l`
    let use_local = env.run_gitpm(&["use", "personal", "-l"], &repo, None);
    assert!(use_local.status.success());

    // Local repo should have personal profile
    assert_eq!(
        env.git_config_get("--local", "user.name", &repo).as_deref(),
        Some("Personal User")
    );
    assert_eq!(
        env.git_config_get("--local", "user.email", &repo).as_deref(),
        Some("me@home.com")
    );

    // Global config must still remain "work"
    assert_eq!(
        env.git_config_get("--global", "user.name", &env.root).as_deref(),
        Some("Work User")
    );

    // Now switch global to "personal" -> should unset SSH and GPG keys globally
    let use_global_personal = env.run_gitpm(&["use", "personal"], &env.root, None);
    assert!(use_global_personal.status.success());
    assert_eq!(
        env.git_config_get("--global", "user.name", &env.root).as_deref(),
        Some("Personal User")
    );
    assert_eq!(
        env.git_config_get("--global", "core.sshCommand", &env.root),
        None
    );
    assert_eq!(
        env.git_config_get("--global", "user.signingkey", &env.root),
        None
    );
    assert_eq!(
        env.git_config_get("--global", "commit.gpgsign", &env.root),
        None
    );

    // Using `--local` outside a git repo should fail cleanly
    let outside = env.run_gitpm(&["use", "work", "--local"], &env.root, None);
    assert!(!outside.status.success());
    assert!(String::from_utf8_lossy(&outside.stderr).contains("Not inside a Git repository"));
}

#[test]
fn supports_manually_edited_profiles_json() {
    let env = TestEnv::new("manual_json");
    let json_path = env.profiles_json_path();
    fs::create_dir_all(json_path.parent().unwrap()).unwrap();

    // Simulate a user manually editing profiles.json (omitting optional fields)
    fs::write(
        &json_path,
        r#"[
  {
    "id": "manual",
    "name": "Manual Editor",
    "email": "manual@example.com"
  }
]
"#,
    )
    .unwrap();

    let out = env.run_gitpm(&["use", "manual"], &env.root, None);
    assert!(out.status.success());
    assert_eq!(
        env.git_config_get("--global", "user.name", &env.root).as_deref(),
        Some("Manual Editor")
    );
    assert_eq!(
        env.git_config_get("--global", "user.email", &env.root).as_deref(),
        Some("manual@example.com")
    );
}
