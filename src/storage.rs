//! Persistent JSON storage for Git profiles.
//!
//! Default file location:
//! `~/.local/share/git-profile-manager/profiles.json`
//!
//! For testing or custom setups, you can override the path with the
//! `GITPM_PROFILES_PATH` environment variable.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::json::{parse_profiles, serialize_profiles};
use crate::profile::{clean_optional, Profile};

/// Manages reading, writing, and CRUD operations on `profiles.json`.
pub struct ProfileStore {
    path: PathBuf,
}

impl ProfileStore {
    /// Opens the store at the default path (or `GITPM_PROFILES_PATH` if set).
    pub fn open_default() -> Result<Self, String> {
        let path = default_profiles_path()?;
        Ok(Self { path })
    }

    /// Opens the store at an explicit path (useful for unit tests).
    #[allow(dead_code)]
    pub fn open(path: PathBuf) -> Self {
        Self { path }
    }

    /// Returns the path to `profiles.json`.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads all profiles from disk. Returns an empty list if the file does not exist yet.
    pub fn load(&self) -> Result<Vec<Profile>, String> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }

        let content = fs::read_to_string(&self.path).map_err(|e| {
            format!(
                "Failed to read profiles file '{}': {}",
                self.path.display(),
                e
            )
        })?;

        parse_profiles(&content)
    }

    /// Saves all profiles to disk as pretty-printed JSON, creating parent folders if needed.
    pub fn save(&self, profiles: &[Profile]) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "Failed to create directory '{}': {}",
                    parent.display(),
                    e
                )
            })?;
        }

        let json = serialize_profiles(profiles);
        fs::write(&self.path, json).map_err(|e| {
            format!(
                "Failed to write profiles file '{}': {}",
                self.path.display(),
                e
            )
        })
    }

    /// Adds a new profile. Fails if a profile with the same unique ID already exists.
    pub fn add(&self, profile: Profile) -> Result<(), String> {
        profile.validate()?;
        let mut profiles = self.load()?;

        if profiles.iter().any(|p| p.id == profile.id) {
            return Err(format!(
                "A profile with ID '{}' already exists. Use 'gitpm update {}' to edit it.",
                profile.id, profile.id
            ));
        }

        profiles.push(profile);
        self.save(&profiles)
    }

    /// Finds a single profile by its unique ID.
    pub fn get(&self, id: &str) -> Result<Profile, String> {
        let profiles = self.load()?;
        profiles
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| format!("Profile '{}' not found. Run 'gitpm list' to see saved profiles.", id))
    }

    /// Updates an existing profile's fields. Any `None` update keeps the existing value.
    pub fn update(
        &self,
        id: &str,
        name: Option<String>,
        email: Option<String>,
        ssh_key: Option<Option<String>>,
        gpg_key: Option<Option<String>>,
    ) -> Result<Profile, String> {
        let mut profiles = self.load()?;
        let target = profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| format!("Profile '{}' not found.", id))?;

        if let Some(new_name) = name {
            target.name = new_name.trim().to_string();
        }
        if let Some(new_email) = email {
            target.email = new_email.trim().to_string();
        }
        if let Some(new_ssh) = ssh_key {
            target.ssh_key = clean_optional(new_ssh);
        }
        if let Some(new_gpg) = gpg_key {
            target.gpg_key = clean_optional(new_gpg);
        }

        target.validate()?;
        let updated = target.clone();
        self.save(&profiles)?;
        Ok(updated)
    }

    /// Removes a profile by its unique ID and returns the removed profile.
    pub fn remove(&self, id: &str) -> Result<Profile, String> {
        let mut profiles = self.load()?;
        let position = profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| format!("Profile '{}' not found.", id))?;

        let removed = profiles.remove(position);
        self.save(&profiles)?;
        Ok(removed)
    }
}

/// Resolves `~/.local/share/git-profile-manager/profiles.json`.
pub fn default_profiles_path() -> Result<PathBuf, String> {
    if let Ok(custom) = env::var("GITPM_PROFILES_PATH") {
        if !custom.trim().is_empty() {
            return Ok(PathBuf::from(custom));
        }
    }

    let home = env::var("HOME")
        .map_err(|_| "Could not determine your HOME directory from environment.".to_string())?;

    Ok(PathBuf::from(home)
        .join(".local")
        .join("share")
        .join("git-profile-manager")
        .join("profiles.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_store_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        env::temp_dir()
            .join(format!("gitpm_test_{}_{}", label, nanos))
            .join("profiles.json")
    }

    #[test]
    fn full_crud_lifecycle() {
        let path = temp_store_path("crud");
        let store = ProfileStore::open(path.clone());

        // Initially empty
        assert!(store.load().unwrap().is_empty());

        // Create
        let work = Profile::new(
            "work".to_string(),
            "Alice Work".to_string(),
            "alice@work.com".to_string(),
            Some("~/.ssh/id_work".to_string()),
            None,
        )
        .unwrap();
        store.add(work.clone()).unwrap();

        // Duplicate ID fails
        assert!(store.add(work).is_err());

        // Read
        let loaded = store.get("work").unwrap();
        assert_eq!(loaded.name, "Alice Work");
        assert_eq!(loaded.ssh_key.as_deref(), Some("~/.ssh/id_work"));

        // Update (change name, clear ssh_key, add gpg_key)
        let updated = store
            .update(
                "work",
                Some("Alice Senior".to_string()),
                None,
                Some(None),
                Some(Some("GPG12345".to_string())),
            )
            .unwrap();
        assert_eq!(updated.name, "Alice Senior");
        assert_eq!(updated.email, "alice@work.com");
        assert_eq!(updated.ssh_key, None);
        assert_eq!(updated.gpg_key.as_deref(), Some("GPG12345"));

        // Delete
        let removed = store.remove("work").unwrap();
        assert_eq!(removed.id, "work");
        assert!(store.load().unwrap().is_empty());

        // Cleanup
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
