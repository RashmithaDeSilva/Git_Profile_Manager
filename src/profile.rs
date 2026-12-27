//! Data model and validation rules for a Git profile.

/// Represents a single saved Git profile.
///
/// Required fields:
/// - `id`: unique identifier chosen by the user (e.g., "work", "personal")
/// - `name`: Git `user.name`
/// - `email`: Git `user.email`
///
/// Optional fields:
/// - `ssh_key`: path to an SSH private key used via `core.sshCommand`
/// - `gpg_key`: GPG key ID used via `user.signingkey` (also enables `commit.gpgsign`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub email: String,
    pub ssh_key: Option<String>,
    pub gpg_key: Option<String>,
}

impl Profile {
    /// Creates a new `Profile` after trimming whitespace and validating inputs.
    pub fn new(
        id: String,
        name: String,
        email: String,
        ssh_key: Option<String>,
        gpg_key: Option<String>,
    ) -> Result<Self, String> {
        let profile = Self {
            id: id.trim().to_string(),
            name: name.trim().to_string(),
            email: email.trim().to_string(),
            ssh_key: clean_optional(ssh_key),
            gpg_key: clean_optional(gpg_key),
        };
        profile.validate()?;
        Ok(profile)
    }

    /// Validates that required fields are present and well-formed.
    pub fn validate(&self) -> Result<(), String> {
        validate_id(&self.id)?;

        if self.name.is_empty() {
            return Err("Username (name) cannot be empty.".to_string());
        }

        if self.email.is_empty() || !self.email.contains('@') {
            return Err("Email must be a valid email address containing '@'.".to_string());
        }

        Ok(())
    }
}

/// Normalizes an optional string: trims whitespace and turns empty strings into `None`.
pub fn clean_optional(value: Option<String>) -> Option<String> {
    value.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

/// Validates a profile's unique ID.
/// Allowed characters: letters, digits, hyphens (`-`), and underscores (`_`).
pub fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("Profile ID cannot be empty.".to_string());
    }

    let valid = id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');

    if !valid {
        return Err(format!(
            "Invalid profile ID '{}'. Use only letters, numbers, '-' or '_'.",
            id
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_valid_profile_with_optional_fields_empty() {
        let p = Profile::new(
            " work ".to_string(),
            " Alice ".to_string(),
            " alice@work.com ".to_string(),
            Some("   ".to_string()),
            None,
        )
        .unwrap();

        assert_eq!(p.id, "work");
        assert_eq!(p.name, "Alice");
        assert_eq!(p.email, "alice@work.com");
        assert_eq!(p.ssh_key, None);
        assert_eq!(p.gpg_key, None);
    }

    #[test]
    fn rejects_invalid_profile_id() {
        let err = Profile::new(
            "my work!".to_string(),
            "Alice".to_string(),
            "alice@work.com".to_string(),
            None,
            None,
        )
        .unwrap_err();
        assert!(err.contains("Invalid profile ID"));
    }

    #[test]
    fn rejects_invalid_email() {
        let err = Profile::new(
            "work".to_string(),
            "Alice".to_string(),
            "not-an-email".to_string(),
            None,
            None,
        )
        .unwrap_err();
        assert!(err.contains("Email"));
    }
}
