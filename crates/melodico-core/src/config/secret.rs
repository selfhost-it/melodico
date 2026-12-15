//! A secret of the configuration: its value never shows in `Debug` or in `melodico config check`.

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize, Serializer};

/// What `Debug` and the printed configuration show in place of a secret.
pub const HIDDEN: &str = "(hidden)";

/// A secret, such as the OIDC client secret, given in an environment variable.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Secret {
        Secret(value.into())
    }

    /// The value, for the code that uses it: never for a log or a response.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(HIDDEN)
    }
}

impl Serialize for Secret {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(HIDDEN)
    }
}

/// The secret given by `value` or by the file `file`, whose key `file_key` the error names; `None`
/// without either. A file that cannot be read or is empty is an error that never shows its content.
pub fn read_secret(
    value: Option<&Secret>,
    file: Option<&Path>,
    file_key: &str,
) -> Result<Option<String>, String> {
    if let Some(value) = value {
        return Ok(Some(value.expose().to_owned()));
    }
    let Some(file) = file else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(file)
        .map_err(|e| format!("{file_key}: {}: cannot read it: {e}", file.display()))?;
    match text.trim() {
        "" => Err(format!("{file_key}: {} is empty", file.display())),
        secret => Ok(Some(secret.to_owned())),
    }
}

#[cfg(test)]
mod tests;
