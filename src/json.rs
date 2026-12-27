//! Lightweight, dependency-free JSON serializer and parser for `profiles.json`.
//!
//! Profiles are stored as a pretty-printed JSON array of objects so users can
//! also read or edit `~/.local/share/git-profile-manager/profiles.json` manually:
//!
//! ```json
//! [
//!   {
//!     "id": "work",
//!     "name": "Jane Doe",
//!     "email": "jane@company.com",
//!     "ssh_key": "~/.ssh/id_ed25519_work",
//!     "gpg_key": null
//!   }
//! ]
//! ```

use std::collections::HashMap;

use crate::profile::{clean_optional, Profile};

/// Converts a slice of `Profile` structs into a nicely formatted JSON string.
pub fn serialize_profiles(profiles: &[Profile]) -> String {
    if profiles.is_empty() {
        return "[]\n".to_string();
    }

    let mut out = String::from("[\n");

    for (index, profile) in profiles.iter().enumerate() {
        out.push_str("  {\n");
        out.push_str(&format!("    \"id\": {},\n", json_string(&profile.id)));
        out.push_str(&format!("    \"name\": {},\n", json_string(&profile.name)));
        out.push_str(&format!(
            "    \"email\": {},\n",
            json_string(&profile.email)
        ));
        out.push_str(&format!(
            "    \"ssh_key\": {},\n",
            json_optional_string(&profile.ssh_key)
        ));
        out.push_str(&format!(
            "    \"gpg_key\": {}\n",
            json_optional_string(&profile.gpg_key)
        ));

        if index + 1 < profiles.len() {
            out.push_str("  },\n");
        } else {
            out.push_str("  }\n");
        }
    }

    out.push_str("]\n");
    out
}

/// Parses a JSON string (array of profile objects) into `Vec<Profile>`.
///
/// Because users may manually edit `profiles.json`, this parser accepts any
/// valid JSON whitespace, any key ordering, and optional/omitted `ssh_key` or `gpg_key`.
pub fn parse_profiles(input: &str) -> Result<Vec<Profile>, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let mut parser = Parser::new(trimmed);
    let value = parser.parse_value()?;
    parser.skip_whitespace();

    if !parser.is_eof() {
        return Err(format!(
            "Unexpected trailing characters in profiles.json at byte {}",
            parser.pos
        ));
    }

    let items = match value {
        JsonValue::Array(items) => items,
        _ => {
            return Err(
                "profiles.json must contain a JSON array of profile objects (e.g., [ ... ])."
                    .to_string(),
            )
        }
    };

    let mut profiles = Vec::with_capacity(items.len());
    for (idx, item) in items.into_iter().enumerate() {
        let obj = match item {
            JsonValue::Object(map) => map,
            _ => {
                return Err(format!(
                    "Entry #{} in profiles.json must be a JSON object.",
                    idx + 1
                ))
            }
        };

        let id = get_required_string(&obj, "id", idx)?;
        let name = get_required_string(&obj, "name", idx)?;
        let email = get_required_string(&obj, "email", idx)?;
        let ssh_key = clean_optional(get_optional_string(&obj, "ssh_key", idx)?);
        let gpg_key = clean_optional(get_optional_string(&obj, "gpg_key", idx)?);

        let profile = Profile::new(id, name, email, ssh_key, gpg_key)
            .map_err(|e| format!("Invalid profile at entry #{}: {}", idx + 1, e))?;
        profiles.push(profile);
    }

    Ok(profiles)
}

/// Extracts a required string field from a parsed JSON object.
fn get_required_string(
    obj: &HashMap<String, JsonValue>,
    key: &str,
    idx: usize,
) -> Result<String, String> {
    match obj.get(key) {
        Some(JsonValue::String(s)) => Ok(s.clone()),
        Some(_) => Err(format!(
            "Field '{}' in profile #{} must be a string.",
            key,
            idx + 1
        )),
        None => Err(format!(
            "Missing required field '{}' in profile #{}.",
            key,
            idx + 1
        )),
    }
}

/// Extracts an optional string field (`string`, `null`, or omitted) from a JSON object.
fn get_optional_string(
    obj: &HashMap<String, JsonValue>,
    key: &str,
    idx: usize,
) -> Result<Option<String>, String> {
    match obj.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(JsonValue::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!(
            "Field '{}' in profile #{} must be a string or null.",
            key,
            idx + 1
        )),
    }
}

/// Escapes a Rust string as a valid JSON string literal.
fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Serializes an `Option<String>` as either `"..."` or `null`.
fn json_optional_string(value: &Option<String>) -> String {
    match value {
        Some(s) => json_string(s),
        None => "null".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Minimal recursive-descent JSON parser (supports full standard JSON syntax)
// ---------------------------------------------------------------------------

#[derive(Debug)]
enum JsonValue {
    Null,
    Bool,
    Number,
    String(String),
    Array(Vec<JsonValue>),
    Object(HashMap<String, JsonValue>),
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_whitespace();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b't') => self.expect_literal("true").map(|()| JsonValue::Bool),
            Some(b'f') => self.expect_literal("false").map(|()| JsonValue::Bool),
            Some(b'n') => self.expect_literal("null").map(|()| JsonValue::Null),
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            Some(ch) => Err(format!(
                "Unexpected character '{}' in JSON at byte {}",
                ch as char, self.pos
            )),
            None => Err("Unexpected end of JSON input.".to_string()),
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // consume '{'
        let mut map = HashMap::new();

        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }

        loop {
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return Err(format!("Expected object key string at byte {}", self.pos));
            }
            let key = self.parse_string()?;

            self.skip_whitespace();
            if self.peek() != Some(b':') {
                return Err(format!("Expected ':' after key '{}' at byte {}", key, self.pos));
            }
            self.pos += 1; // consume ':'

            let val = self.parse_value()?;
            map.insert(key, val);

            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => {
                    return Err(format!(
                        "Expected ',' or '}}' in JSON object at byte {}",
                        self.pos
                    ))
                }
            }
        }

        Ok(JsonValue::Object(map))
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // consume '['
        let mut items = Vec::new();

        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }

        loop {
            let val = self.parse_value()?;
            items.push(val);

            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => {
                    return Err(format!(
                        "Expected ',' or ']' in JSON array at byte {}",
                        self.pos
                    ))
                }
            }
        }

        Ok(JsonValue::Array(items))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // consume opening '"'
        let mut out = String::new();

        while !self.is_eof() {
            let ch = self.next_char()?;
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let esc = self.next_char()?;
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000C}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let code = self.parse_hex4()?;
                            let decoded = char::from_u32(code).ok_or_else(|| {
                                format!("Invalid unicode escape \\u{:04x}", code)
                            })?;
                            out.push(decoded);
                        }
                        other => {
                            return Err(format!("Unsupported escape sequence '\\{}'", other))
                        }
                    }
                }
                other => out.push(other),
            }
        }

        Err("Unterminated JSON string.".to_string())
    }

    fn parse_hex4(&mut self) -> Result<u32, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("Incomplete \\uXXXX unicode escape.".to_string());
        }
        let slice = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| "Invalid UTF-8 in unicode escape.".to_string())?;
        self.pos += 4;
        u32::from_str_radix(slice, 16)
            .map_err(|_| format!("Invalid hex digits '{}' in unicode escape.", slice))
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        while let Some(b) = self.peek() {
            if matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') {
                self.pos += 1;
            } else {
                break;
            }
        }
        Ok(JsonValue::Number)
    }

    fn expect_literal(&mut self, lit: &str) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("Expected '{}' at byte {}", lit, self.pos))
        }
    }

    /// Reads the next full UTF-8 character so Unicode names work properly.
    fn next_char(&mut self) -> Result<char, String> {
        let rest = std::str::from_utf8(&self.bytes[self.pos..])
            .map_err(|_| "Invalid UTF-8 in profiles.json.".to_string())?;
        let ch = rest
            .chars()
            .next()
            .ok_or_else(|| "Unexpected end of JSON string.".to_string())?;
        self.pos += ch.len_utf8();
        Ok(ch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_profiles_with_special_characters() {
        let profiles = vec![
            Profile {
                id: "work".to_string(),
                name: "Jane \"Dev\" O'Connor".to_string(),
                email: "jane@company.com".to_string(),
                ssh_key: Some("/home/jane/.ssh/id_ed25519_work".to_string()),
                gpg_key: Some("ABCD1234".to_string()),
            },
            Profile {
                id: "personal".to_string(),
                name: "Rāshmitha".to_string(),
                email: "me@example.com".to_string(),
                ssh_key: None,
                gpg_key: None,
            },
        ];

        let json = serialize_profiles(&profiles);
        let parsed = parse_profiles(&json).unwrap();
        assert_eq!(parsed, profiles);
    }

    #[test]
    fn parses_manually_edited_json_with_omitted_optional_fields() {
        let manual = r#"
        [
          {
            "email": "dev@example.com",
            "id": "simple",
            "name": "Dev User"
          }
        ]
        "#;

        let parsed = parse_profiles(manual).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "simple");
        assert_eq!(parsed[0].ssh_key, None);
        assert_eq!(parsed[0].gpg_key, None);
    }

    #[test]
    fn rejects_malformed_json() {
        let bad = r#"[{"id": "broken", "name": "No Closing Brace""#;
        assert!(parse_profiles(bad).is_err());
    }
}
