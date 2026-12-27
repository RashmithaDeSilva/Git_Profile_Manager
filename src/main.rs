//! Entry point for `gitpm` (Git Profile Manager).
//!
//! Modules:
//! - `cli`: parses commands/flags and handles user interaction
//! - `profile`: `Profile` data model and validation
//! - `storage`: loads and saves `~/.local/share/git-profile-manager/profiles.json`
//! - `json`: clean JSON serialization and parsing for `profiles.json`
//! - `git`: applies profiles to `git config` (`--global` or `--local`)

mod cli;
mod git;
mod json;
mod profile;
mod storage;

use std::env;
use std::process;

fn main() {
    // Skip argv[0] (the binary name) and pass the remaining arguments to the CLI
    let args: Vec<String> = env::args().skip(1).collect();

    if let Err(err) = cli::run(&args) {
        eprintln!("Error: {}", err);
        process::exit(1);
    }
}
