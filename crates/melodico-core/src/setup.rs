//! The first start: the one-time setup code that creates the first admin, or the admin preset
//! in the configuration (`initial_admin`). See docs/auth.md, "First start".

use sha2::{Digest, Sha256};

use crate::config::InitialAdmin;
use crate::db::Db;
use crate::password;
use crate::users::{self, NewUser};

/// The characters of a setup code: base32 without those easy to confuse (0 and O, 1 and I).
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// A new setup code, `XXXX-XXXX`: 40 random bits.
pub fn new_code() -> String {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).expect("random numbers from the system");
    // 256 is a multiple of 32: every character is as likely as the others.
    let chars: String = bytes
        .iter()
        .map(|byte| char::from(ALPHABET[usize::from(byte % 32)]))
        .collect();
    format!("{}-{}", &chars[..4], &chars[4..])
}

/// The SHA-256 of `code` in hex, as the user may type it: in any case, with or without the dash
/// and spaces. Only this digest stays in memory.
pub fn digest(code: &str) -> String {
    let normal: String = code
        .chars()
        .filter(|c| *c != '-' && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    hex::encode(Sha256::digest(normal.as_bytes()))
}

/// What the start did with the admin of `initial_admin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// Created, with this id.
    Created(i64),
    /// The user existed: nothing changed.
    Exists,
}

/// Creates the admin of `preset` with its password, unless the user exists: then it changes nothing
/// and says so in the log. The password comes from `MELODICO_INITIAL_ADMIN__PASSWORD` or from its
/// file, read at every start (systemd credentials in `$CREDENTIALS_DIRECTORY`, sops-nix, Docker
/// secrets), so a missing file stops the start; a final line break is not part of the password.
/// Errors name the variable or the key, never the password.
pub async fn preset_admin(db: &Db, preset: &InitialAdmin) -> Result<Preset, String> {
    let username = preset.username.trim();
    if username.is_empty() {
        return Err("initial_admin.username: must not be empty".to_owned());
    }
    let (password, source) = match (&preset.password, &preset.password_file) {
        (Some(password), _) => (
            password.expose().to_owned(),
            "MELODICO_INITIAL_ADMIN__PASSWORD".to_owned(),
        ),
        (None, Some(path)) => {
            let source = format!("initial_admin.password_file: {}", path.display());
            let password = tokio::fs::read_to_string(path)
                .await
                .map_err(|e| format!("{source}: cannot read it: {e}"))?;
            (password, source)
        }
        (None, None) => {
            return Err(
                "initial_admin.password: missing: set MELODICO_INITIAL_ADMIN__PASSWORD or \
                 initial_admin.password_file"
                    .to_owned(),
            );
        }
    };
    let password = password.trim_end_matches(['\n', '\r']);
    password::check(password, username).map_err(|weak| format!("{source}: {weak}"))?;
    let database = |e: sqlx::Error| format!("initial_admin: database: {e}");
    if users::credentials(db, username)
        .await
        .map_err(database)?
        .is_some()
    {
        tracing::info!(username, "initial_admin: the user exists, nothing changed");
        return Ok(Preset::Exists);
    }
    let hash = password::hash_blocking(password.to_owned()).await;
    let admin = NewUser {
        username,
        display_name: username,
        role: "admin",
        password_hash: Some(&hash),
    };
    let id = users::create(db, admin).await.map_err(database)?;
    tracing::info!(
        user = id,
        username,
        "initial_admin: created the first admin"
    );
    Ok(Preset::Created(id))
}

#[cfg(test)]
mod tests;
