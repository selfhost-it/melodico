//! Links to choose a new password: an admin creates one for a user, valid for 24 hours, and
//! shares it. Using it sets the password and ends every session of the user. The database keeps only
//! the SHA-256 of the token. See docs/auth.md, "New passwords".

use crate::db::Db;
use crate::links::{self, Unusable};
use crate::sessions;

/// How long a link works: 24 hours.
pub const VALID_FOR: i64 = 24 * 3600;

/// The link of a user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reset {
    pub user_id: i64,
    pub username: String,
    /// The user signs in through OIDC only and has no password of melodico.
    pub oidc_only: bool,
    pub expires_at: i64,
}

/// A new link for the user `user_id` at `now`: its token and when it expires. The earlier links of
/// the user stop working.
pub async fn create(db: &Db, user_id: i64, now: i64) -> sqlx::Result<(String, i64)> {
    let (token, hash) = sessions::new_token();
    let expires_at = now + VALID_FOR;
    let mut tx = db.begin_write().await?;
    sqlx::query!("DELETE FROM password_resets WHERE user_id = ?", user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "INSERT INTO password_resets (token_hash, user_id, created_at, expires_at)
         VALUES (?, ?, ?, ?)",
        hash,
        user_id,
        now,
        expires_at
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((token, expires_at))
}

/// The link `token`, if it works at `now`.
pub async fn usable(db: &Db, token: &str, now: i64) -> sqlx::Result<Result<Reset, Unusable>> {
    let mut conn = db.read().acquire().await?;
    by_token(&mut conn, token, now).await
}

async fn by_token(
    conn: &mut sqlx::SqliteConnection,
    token: &str,
    now: i64,
) -> sqlx::Result<Result<Reset, Unusable>> {
    let hash = sessions::id_of(token);
    let Some(row) = sqlx::query!(
        r#"SELECT r.user_id, u.username, r.expires_at, r.used_at,
                  u.oidc_subject IS NOT NULL AND u.password_hash IS NULL AS "oidc_only!: bool"
           FROM password_resets r JOIN users u ON u.id = r.user_id
           WHERE r.token_hash = ?"#,
        hash
    )
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(Err(Unusable::NotFound));
    };
    Ok(
        links::check(row.expires_at, row.used_at, now).map(|()| Reset {
            user_id: row.user_id,
            username: row.username,
            oidc_only: row.oidc_only,
            expires_at: row.expires_at,
        }),
    )
}

/// Uses the link `token` at `now`: the user gets `password_hash` and every session of the user
/// ends. The user and how many sessions ended. All or nothing.
pub async fn complete(
    db: &Db,
    token: &str,
    password_hash: &str,
    now: i64,
) -> sqlx::Result<Result<(i64, u64), Unusable>> {
    let mut tx = db.begin_write().await?;
    let reset = match by_token(&mut tx, token, now).await? {
        Ok(reset) => reset,
        Err(why) => return Ok(Err(why)),
    };
    let hash = sessions::id_of(token);
    sqlx::query!(
        "UPDATE password_resets SET used_at = ? WHERE token_hash = ?",
        now,
        hash
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE users SET password_hash = ? WHERE id = ?",
        password_hash,
        reset.user_id
    )
    .execute(&mut *tx)
    .await?;
    let ended = sqlx::query!("DELETE FROM sessions WHERE user_id = ?", reset.user_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    tx.commit().await?;
    Ok(Ok((reset.user_id, ended)))
}

#[cfg(test)]
mod tests;
