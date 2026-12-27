# gitpm — Simple Git Profile Manager

A lightweight, zero-dependency Rust CLI tool to manage and switch between Git profiles (`user.name`, `user.email`, optional SSH key, and optional GPG signing key).

## Install on Linux

Run the installer script to download the latest compiled release from GitHub Releases:

```bash
curl -fsSL https://raw.githubusercontent.com/RashmithaDeSilva/Git_Profile_Manager/main/setup.sh | bash
```

Or run `setup.sh` locally:

```bash
chmod +x setup.sh
./setup.sh          # Installs to /usr/local/bin/gitpm
./setup.sh --user   # Installs to ~/.local/bin/gitpm (no sudo)
```

## Quick Usage

```bash
# Show help
gitpm help

# Create a new profile interactively (SSH & GPG are optional)
gitpm set

# Or create a profile directly using flags
gitpm set --id work --name "Jane Doe" --email "jane@company.com" --ssh ~/.ssh/id_work

# List all saved profiles (* marks the active profile)
gitpm list

# Switch Git profile globally (default)
gitpm use work

# Switch Git profile only for the current Git repository
gitpm use work --local
gitpm use work -l

# Check the currently active Git profile
gitpm current

# Update an existing profile by ID (interactive or via flags)
gitpm update work
gitpm update work --email "jane.doe@company.com" --clear-ssh

# Remove a profile by its unique ID
gitpm remove work
```

## Profile Storage (`profiles.json`)

All profiles are saved as human-readable JSON at:

```text
~/.local/share/git-profile-manager/profiles.json
```

You can also edit this file manually at any time:

```json
[
  {
    "id": "work",
    "name": "Jane Doe",
    "email": "jane@company.com",
    "ssh_key": "~/.ssh/id_ed25519_work",
    "gpg_key": null
  },
  {
    "id": "personal",
    "name": "Jane",
    "email": "jane@gmail.com",
    "ssh_key": null,
    "gpg_key": null
  }
]
```

## Build & Test Locally

```bash
cargo test
cargo build --release
```

The compiled binary will be at `target/release/gitpm`.
