//! Command-line interface parsing, interactive prompts, and command handlers.

use std::io::{self, Write};

use crate::git::{apply_profile, read_current_config, ConfigScope};
use crate::profile::{clean_optional, Profile};
use crate::storage::ProfileStore;

/// Application version from `Cargo.toml`.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Main CLI dispatcher called by `main()`.
pub fn run(args: &[String]) -> Result<(), String> {
    let Some(command) = args.first().map(String::as_str) else {
        print_help();
        return Ok(());
    };

    match command {
        "help" | "-h" | "--help" => {
            print_help();
            Ok(())
        }
        "version" | "-V" | "--version" => {
            println!("gitpm {}", VERSION);
            Ok(())
        }
        "set" | "add" => cmd_set(&args[1..]),
        "list" | "ls" => cmd_list(&args[1..]),
        "use" | "switch" => cmd_use(&args[1..]),
        "update" | "edit" => cmd_update(&args[1..]),
        "remove" | "rm" | "delete" => cmd_remove(&args[1..]),
        "current" | "status" => cmd_current(&args[1..]),
        other => Err(format!(
            "Unknown command '{}'. Run 'gitpm help' to see available commands.",
            other
        )),
    }
}

/// Prints a clear, friendly help menu with usage examples.
fn print_help() {
    println!(
        "\
gitpm {version} - Simple Git Profile Manager

USAGE:
  gitpm <COMMAND> [OPTIONS]

COMMANDS:
  set, add          Create and save a new Git profile (interactive or with flags)
  list, ls          List all saved Git profiles
  use, switch <id>  Switch Git to a saved profile (global by default, or --local / -l)
  update <id>       Update an existing profile by its unique ID
  remove, rm <id>   Remove a saved profile by its unique ID
  current, status   Show the currently active Git profile settings
  help              Show this help message
  version           Show gitpm version

EXAMPLES:
  # Add a profile interactively (prompts for ID, name, email, optional SSH & GPG)
  gitpm set

  # Add a profile directly with flags
  gitpm set --id work --name \"Jane Doe\" --email \"jane@company.com\" --ssh ~/.ssh/id_work

  # List all saved profiles
  gitpm list

  # Switch globally (default) or only for the current Git repo
  gitpm use work
  gitpm use work --local
  gitpm use work -l

  # Update an existing profile (interactive or with flags)
  gitpm update work
  gitpm update work --email \"jane.doe@company.com\" --clear-ssh

  # Remove a profile by its unique ID
  gitpm remove work

STORAGE:
  Profiles are saved as editable JSON at:
  ~/.local/share/git-profile-manager/profiles.json",
        version = VERSION
    );
}

// ---------------------------------------------------------------------------
// Command: set / add (Create)
// ---------------------------------------------------------------------------

fn cmd_set(args: &[String]) -> Result<(), String> {
    let store = ProfileStore::open_default()?;

    // If no flags are provided, guide the user interactively
    let profile = if args.is_empty() {
        println!("Create a new Git profile (leave optional fields blank and press Enter to skip):\n");
        let id = prompt_required("Profile ID (unique, e.g. work, personal)")?;
        let name = prompt_required("Git Username (user.name)")?;
        let email = prompt_required("Git Email (user.email)")?;
        let ssh_key = prompt_optional("SSH Key path (optional, e.g. ~/.ssh/id_ed25519)")?;
        let gpg_key = prompt_optional("GPG Signing Key ID (optional)")?;

        Profile::new(id, name, email, ssh_key, gpg_key)?
    } else {
        parse_set_flags(args)?
    };

    let id = profile.id.clone();
    store.add(profile)?;
    println!("Profile '{}' saved to {}", id, store.path().display());
    Ok(())
}

/// Parses flags for `gitpm set --id ... --name ... --email ... [--ssh ...] [--gpg ...]`.
fn parse_set_flags(args: &[String]) -> Result<Profile, String> {
    let mut id: Option<String> = None;
    let mut name: Option<String> = None;
    let mut email: Option<String> = None;
    let mut ssh_key: Option<String> = None;
    let mut gpg_key: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "Usage:\n  gitpm set\n  gitpm set --id <id> --name <name> --email <email> [--ssh <path>] [--gpg <key>]"
                );
                std::process::exit(0);
            }
            "--id" => {
                id = Some(next_flag_value(args, &mut i, "--id")?);
            }
            "--name" | "-n" => {
                name = Some(next_flag_value(args, &mut i, "--name")?);
            }
            "--email" | "-e" => {
                email = Some(next_flag_value(args, &mut i, "--email")?);
            }
            "--ssh" | "--ssh-key" => {
                ssh_key = Some(next_flag_value(args, &mut i, "--ssh")?);
            }
            "--gpg" | "--gpg-key" => {
                gpg_key = Some(next_flag_value(args, &mut i, "--gpg")?);
            }
            unknown => {
                return Err(format!(
                    "Unknown option '{}' for 'set'. Use --id, --name, --email, --ssh, --gpg.",
                    unknown
                ));
            }
        }
        i += 1;
    }

    let id = id.ok_or("Missing required flag '--id <unique-id>' (or run 'gitpm set' interactively).")?;
    let name = name.ok_or("Missing required flag '--name <username>'.")?;
    let email = email.ok_or("Missing required flag '--email <email>'.")?;

    Profile::new(id, name, email, ssh_key, gpg_key)
}

// ---------------------------------------------------------------------------
// Command: list / ls (Read)
// ---------------------------------------------------------------------------

fn cmd_list(args: &[String]) -> Result<(), String> {
    if !args.is_empty() {
        return Err("Usage: gitpm list".to_string());
    }

    let store = ProfileStore::open_default()?;
    let profiles = store.load()?;

    if profiles.is_empty() {
        println!("No profiles saved yet.");
        println!("Run 'gitpm set' to create your first profile.");
        return Ok(());
    }

    // Check current effective git config so we can highlight the active profile
    let current = read_current_config(None).unwrap_or_default();

    println!("Saved Git Profiles ({}):\n", profiles.len());
    for profile in &profiles {
        let is_active = current.name.as_deref() == Some(profile.name.as_str())
            && current.email.as_deref() == Some(profile.email.as_str());

        let marker = if is_active { "* " } else { "  " };
        println!("{}[{}] {} <{}>", marker, profile.id, profile.name, profile.email);

        if let Some(ssh) = &profile.ssh_key {
            println!("      SSH Key: {}", ssh);
        }
        if let Some(gpg) = &profile.gpg_key {
            println!("      GPG Key: {}", gpg);
        }
    }

    println!("\nFile: {}", store.path().display());
    Ok(())
}

// ---------------------------------------------------------------------------
// Command: use / switch (Apply profile to Git)
// ---------------------------------------------------------------------------

fn cmd_use(args: &[String]) -> Result<(), String> {
    let mut profile_id: Option<String> = None;
    let mut scope = ConfigScope::Global; // Global by default

    for arg in args {
        match arg.as_str() {
            "--local" | "-l" => scope = ConfigScope::Local,
            "--global" | "-g" => scope = ConfigScope::Global,
            flag if flag.starts_with('-') => {
                return Err(format!(
                    "Unknown flag '{}' for 'use'. Supported flags: --local (-l), --global (-g).",
                    flag
                ));
            }
            id => {
                if profile_id.is_some() {
                    return Err("Expected only one profile ID. Usage: gitpm use <id> [--local|-l]".to_string());
                }
                profile_id = Some(id.to_string());
            }
        }
    }

    let id = profile_id.ok_or("Missing profile ID. Usage: gitpm use <id> [--local|-l]")?;
    let store = ProfileStore::open_default()?;
    let profile = store.get(&id)?;

    apply_profile(&profile, scope)?;

    println!(
        "Switched {} Git config to profile '{}':",
        scope.label(),
        profile.id
    );
    println!("  Name:    {}", profile.name);
    println!("  Email:   {}", profile.email);
    match &profile.ssh_key {
        Some(ssh) => println!("  SSH Key: {}", ssh),
        None => println!("  SSH Key: (default)"),
    }
    match &profile.gpg_key {
        Some(gpg) => println!("  GPG Key: {} (commit signing enabled)", gpg),
        None => println!("  GPG Key: (disabled)"),
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Command: update / edit (Update)
// ---------------------------------------------------------------------------

fn cmd_update(args: &[String]) -> Result<(), String> {
    let Some(id) = args.first() else {
        return Err("Missing profile ID. Usage: gitpm update <id> [--name ...] [--email ...] [--ssh ... | --clear-ssh] [--gpg ... | --clear-gpg]".to_string());
    };

    let store = ProfileStore::open_default()?;
    let existing = store.get(id)?;

    let flag_args = &args[1..];

    let updated = if flag_args.is_empty() {
        // Interactive update mode
        println!(
            "Updating profile '{}' (press Enter to keep current value, or type '-' to clear optional fields):\n",
            existing.id
        );

        let name = prompt_update_required("Git Username", &existing.name)?;
        let email = prompt_update_required("Git Email", &existing.email)?;
        let ssh_key = prompt_update_optional("SSH Key path", existing.ssh_key.as_deref())?;
        let gpg_key = prompt_update_optional("GPG Signing Key ID", existing.gpg_key.as_deref())?;

        store.update(id, name, email, ssh_key, gpg_key)?
    } else {
        // Non-interactive flag update mode
        let mut name: Option<String> = None;
        let mut email: Option<String> = None;
        let mut ssh_key: Option<Option<String>> = None;
        let mut gpg_key: Option<Option<String>> = None;

        let mut i = 0;
        while i < flag_args.len() {
            match flag_args[i].as_str() {
                "--name" | "-n" => {
                    name = Some(next_flag_value(flag_args, &mut i, "--name")?);
                }
                "--email" | "-e" => {
                    email = Some(next_flag_value(flag_args, &mut i, "--email")?);
                }
                "--ssh" | "--ssh-key" => {
                    let val = next_flag_value(flag_args, &mut i, "--ssh")?;
                    ssh_key = Some(clean_optional(Some(val)));
                }
                "--clear-ssh" => {
                    ssh_key = Some(None);
                }
                "--gpg" | "--gpg-key" => {
                    let val = next_flag_value(flag_args, &mut i, "--gpg")?;
                    gpg_key = Some(clean_optional(Some(val)));
                }
                "--clear-gpg" => {
                    gpg_key = Some(None);
                }
                unknown => {
                    return Err(format!(
                        "Unknown option '{}' for 'update'. Use --name, --email, --ssh, --clear-ssh, --gpg, --clear-gpg.",
                        unknown
                    ));
                }
            }
            i += 1;
        }

        store.update(id, name, email, ssh_key, gpg_key)?
    };

    println!("Updated profile '{}':", updated.id);
    println!("  Name:    {}", updated.name);
    println!("  Email:   {}", updated.email);
    println!(
        "  SSH Key: {}",
        updated.ssh_key.as_deref().unwrap_or("(none)")
    );
    println!(
        "  GPG Key: {}",
        updated.gpg_key.as_deref().unwrap_or("(none)")
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Command: remove / rm / delete (Delete)
// ---------------------------------------------------------------------------

fn cmd_remove(args: &[String]) -> Result<(), String> {
    if args.len() != 1 {
        return Err("Usage: gitpm remove <id>".to_string());
    }

    let id = &args[0];
    let store = ProfileStore::open_default()?;
    let removed = store.remove(id)?;

    println!(
        "Removed profile '{}' ({} <{}>).",
        removed.id, removed.name, removed.email
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Command: current / status (Inspect active Git config)
// ---------------------------------------------------------------------------

fn cmd_current(args: &[String]) -> Result<(), String> {
    let scope = match args {
        [] => None,
        [flag] if flag == "--local" || flag == "-l" => Some(ConfigScope::Local),
        [flag] if flag == "--global" || flag == "-g" => Some(ConfigScope::Global),
        _ => return Err("Usage: gitpm current [--global|-g | --local|-l]".to_string()),
    };

    let current = read_current_config(scope)?;
    let scope_label = match scope {
        None => "effective",
        Some(s) => s.label(),
    };

    // Try to match the current Git identity with a saved profile
    let matched_id = ProfileStore::open_default()
        .ok()
        .and_then(|s| s.load().ok())
        .and_then(|profiles| {
            profiles.into_iter().find(|p| {
                current.name.as_deref() == Some(p.name.as_str())
                    && current.email.as_deref() == Some(p.email.as_str())
            })
        })
        .map(|p| p.id);

    println!("Current {} Git config:", scope_label);
    if let Some(id) = matched_id {
        println!("  Profile: {}", id);
    }
    println!("  Name:    {}", current.name.as_deref().unwrap_or("(not set)"));
    println!("  Email:   {}", current.email.as_deref().unwrap_or("(not set)"));
    if let Some(ssh) = current.ssh_command {
        println!("  SSH Cmd: {}", ssh);
    }
    if let Some(key) = current.signing_key {
        let enabled = current.gpg_sign.as_deref() == Some("true");
        println!(
            "  GPG Key: {} (signing: {})",
            key,
            if enabled { "enabled" } else { "disabled" }
        );
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Small terminal input helpers
// ---------------------------------------------------------------------------

/// Reads the value following a CLI flag (e.g., `--name "Jane"`).
fn next_flag_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("Flag '{}' requires a value.", flag))
}

/// Prompts the user for a required line of input from stdin.
fn prompt_required(label: &str) -> Result<String, String> {
    let input = read_prompt(&format!("{}: ", label))?;
    let trimmed = input.trim().to_string();
    if trimmed.is_empty() {
        return Err(format!("'{}' is required.", label));
    }
    Ok(trimmed)
}

/// Prompts the user for an optional line of input (Enter returns `None`).
fn prompt_optional(label: &str) -> Result<Option<String>, String> {
    let input = read_prompt(&format!("{}: ", label))?;
    Ok(clean_optional(Some(input)))
}

/// Prompts to update a required field (Enter keeps the existing value).
fn prompt_update_required(label: &str, current: &str) -> Result<Option<String>, String> {
    let input = read_prompt(&format!("{} [{}]: ", label, current))?;
    let trimmed = input.trim();
    if trimmed.is_empty() {
        Ok(None) // Keep current value
    } else {
        Ok(Some(trimmed.to_string()))
    }
}

/// Prompts to update an optional field (Enter keeps current, `-` clears it).
fn prompt_update_optional(
    label: &str,
    current: Option<&str>,
) -> Result<Option<Option<String>>, String> {
    let display = current.unwrap_or("none");
    let input = read_prompt(&format!("{} [{}]: ", label, display))?;
    let trimmed = input.trim();

    if trimmed.is_empty() {
        Ok(None) // Keep existing value
    } else if trimmed == "-" {
        Ok(Some(None)) // Explicitly clear value
    } else {
        Ok(Some(Some(trimmed.to_string())))
    }
}

/// Prints a prompt without a trailing newline, flushes stdout, and reads one line.
fn read_prompt(prompt: &str) -> Result<String, String> {
    print!("{}", prompt);
    io::stdout()
        .flush()
        .map_err(|e| format!("Failed to flush output: {}", e))?;

    let mut line = String::new();
    io::stdin()
        .read_line(&mut line)
        .map_err(|e| format!("Failed to read input: {}", e))?;
    Ok(line)
}
