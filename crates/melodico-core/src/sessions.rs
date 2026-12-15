//! Sessions of the web app. The cookie holds a random token; the database keeps only its SHA-256,
//! the id of the session. Times are Unix seconds. See docs/architecture.md, "Security model".

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use crate::access::{Access, Libraries};
use crate::db::Db;
use crate::users;

/// How long a session lasts after its last use, with "Remember this device": 90 days.
pub const REMEMBER_FOR: i64 = 90 * 24 * 3600;
/// How long a session lasts after its last use, without it: 24 hours.
pub const IDLE_FOR: i64 = 24 * 3600;

/// How long a session lasts after its last use.
pub fn lifetime(remember: bool) -> i64 {
    if remember { REMEMBER_FOR } else { IDLE_FOR }
}

/// A new token for a cookie, 32 random bytes in base64url, and the id of its session.
pub fn new_token() -> (String, String) {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("random numbers from the system");
    let token = URL_SAFE_NO_PAD.encode(bytes);
    let id = id_of(&token);
    (token, id)
}

/// The id of the session of `token`: its SHA-256 in hex.
pub fn id_of(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// A session to create.
#[derive(Clone, Copy)]
pub struct NewSession<'a> {
    pub user_id: i64,
    pub remember: bool,
    pub ip: Option<&'a str>,
    pub user_agent: Option<&'a str>,
    /// The client that is not a browser, if any.
    pub client_label: Option<&'a str>,
    /// `password` or `oidc`.
    pub auth_method: &'a str,
}

/// A session in use, with what its user may do and see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Active {
    pub id: String,
    pub user_id: i64,
    pub access: Access,
    pub remember: bool,
    pub last_seen_at: i64,
}

/// A session as its user sees it among the devices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub created_at: i64,
    pub last_seen_at: i64,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub client_label: Option<String>,
    pub auth_method: String,
}

/// Creates the session `id` at `now`, and deletes the expired sessions of its user.
pub async fn create(db: &Db, id: &str, session: NewSession<'_>, now: i64) -> sqlx::Result<()> {
    let expires_at = now + lifetime(session.remember);
    let mut tx = db.begin_write().await?;
    sqlx::query!(
        "DELETE FROM sessions WHERE user_id = ? AND expires_at <= ?",
        session.user_id,
        now
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO sessions (id, user_id, created_at, last_seen_at, expires_at, remember, ip,
                               user_agent, client_label, auth_method)
         VALUES (?1, ?2, ?3, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        id,
        session.user_id,
        now,
        expires_at,
        session.remember,
        session.ip,
        session.user_agent,
        session.client_label,
        session.auth_method
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// The session `id` if it has not expired at `now` and its user is not disabled, with the access
/// of its user as it is now.
pub async fn active(db: &Db, id: &str, now: i64) -> sqlx::Result<Option<Active>> {
    let Some(row) = sqlx::query!(
        r#"SELECT s.id, s.user_id, s.remember AS "remember: bool", s.last_seen_at,
                  u.role, u.perm_overrides, u.lib_music AS "lib_music: bool",
                  u.lib_audiobooks AS "lib_audiobooks: bool", u.lib_radio AS "lib_radio: bool",
                  u.max_quality
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.id = ? AND s.expires_at > ? AND u.disabled = 0"#,
        id,
        now
    )
    .fetch_optional(db.read())
    .await?
    else {
        return Ok(None);
    };
    let libraries = Libraries {
        music: row.lib_music,
        audiobooks: row.lib_audiobooks,
        radio: row.lib_radio,
    };
    let access = users::access(&row.role, &row.perm_overrides, libraries, &row.max_quality)?;
    Ok(Some(Active {
        id: row.id,
        user_id: row.user_id,
        access,
        remember: row.remember,
        last_seen_at: row.last_seen_at,
    }))
}

/// Records a use of the session `id` of `user_id` at `now`: its expiry slides.
pub async fn touch(db: &Db, id: &str, user_id: i64, remember: bool, now: i64) -> sqlx::Result<()> {
    let expires_at = now + lifetime(remember);
    let mut tx = db.begin_write().await?;
    sqlx::query!(
        "UPDATE sessions SET last_seen_at = ?, expires_at = ? WHERE id = ?",
        now,
        expires_at,
        id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE users SET last_seen_at = ? WHERE id = ?",
        now,
        user_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// The sessions of `user_id` that have not expired at `now`, the latest used first.
pub async fn list(db: &Db, user_id: i64, now: i64) -> sqlx::Result<Vec<Device>> {
    sqlx::query_as!(
        Device,
        "SELECT id, created_at, last_seen_at, ip, user_agent, client_label, auth_method
         FROM sessions WHERE user_id = ? AND expires_at > ?
         ORDER BY last_seen_at DESC, created_at DESC",
        user_id,
        now
    )
    .fetch_all(db.read())
    .await
}

/// Ends the session `id` of `user_id`. True if it existed.
pub async fn revoke(db: &Db, user_id: i64, id: &str) -> sqlx::Result<bool> {
    let deleted = sqlx::query!(
        "DELETE FROM sessions WHERE id = ? AND user_id = ?",
        id,
        user_id
    )
    .execute(db.write())
    .await?;
    Ok(deleted.rows_affected() > 0)
}

/// Ends the sessions of `user_id` but `keep`; how many there were.
pub async fn revoke_others(db: &Db, user_id: i64, keep: &str) -> sqlx::Result<u64> {
    let deleted = sqlx::query!(
        "DELETE FROM sessions WHERE user_id = ? AND id != ?",
        user_id,
        keep
    )
    .execute(db.write())
    .await?;
    Ok(deleted.rows_affected())
}

/// Ends every session of `user_id`; how many there were.
pub async fn revoke_all(db: &Db, user_id: i64) -> sqlx::Result<u64> {
    let deleted = sqlx::query!("DELETE FROM sessions WHERE user_id = ?", user_id)
        .execute(db.write())
        .await?;
    Ok(deleted.rows_affected())
}

#[cfg(test)]
mod tests;
