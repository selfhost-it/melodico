//! Users: who signs in, with which role. A user of OIDC only has no password hash. See
//! docs/database.md and docs/architecture.md, "Security model".

use crate::access::{Access, Libraries};
use crate::db::Db;

pub mod admin;
pub mod oidc;

/// A user, without the password hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    /// The role, the permissions, the libraries and the maximum quality.
    pub access: Access,
    pub disabled: bool,
}

/// What a password sign-in checks. No `Debug`: the hash stays out of the logs.
pub struct Credentials {
    pub user_id: i64,
    /// None for a user of OIDC only.
    pub password_hash: Option<String>,
    pub disabled: bool,
}

/// How the user signs in, for changes to the account. No `Debug`: the hash stays out of the logs.
pub struct Account {
    pub created_at: i64,
    pub username: String,
    /// None for a user of OIDC only.
    pub password_hash: Option<String>,
    /// Signs in through OIDC: the provider manages the name and the email.
    pub oidc: bool,
}

/// A user to create.
#[derive(Clone, Copy)]
pub struct NewUser<'a> {
    pub username: &'a str,
    pub display_name: &'a str,
    pub role: &'a str,
    pub password_hash: Option<&'a str>,
}

/// Creates `user` and returns its id. A username taken with other upper and lower case letters is a
/// unique violation.
pub async fn create(db: &Db, user: NewUser<'_>) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        "INSERT INTO users (username, display_name, role, password_hash) VALUES (?, ?, ?, ?)
         RETURNING id",
        user.username,
        user.display_name,
        user.role,
        user.password_hash
    )
    .fetch_one(db.write())
    .await
}

/// The user `id`, if any.
pub async fn by_id(db: &Db, id: i64) -> sqlx::Result<Option<User>> {
    let Some(row) = sqlx::query!(
        r#"SELECT id, username, display_name, email, role, perm_overrides,
                  lib_music AS "lib_music: bool", lib_audiobooks AS "lib_audiobooks: bool",
                  lib_radio AS "lib_radio: bool", max_quality, disabled AS "disabled: bool"
           FROM users WHERE id = ?"#,
        id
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
    Ok(Some(User {
        id: row.id,
        username: row.username,
        display_name: row.display_name,
        email: row.email,
        access: access(&row.role, &row.perm_overrides, libraries, &row.max_quality)?,
        disabled: row.disabled,
    }))
}

/// The access of the columns of a user. A value that the database should never hold is a decode
/// error: it never falls back to other rights.
pub(crate) fn access(
    role: &str,
    overrides: &str,
    libraries: Libraries,
    max_quality: &str,
) -> sqlx::Result<Access> {
    Access::from_columns(role, overrides, libraries, max_quality)
        .map_err(|e| sqlx::Error::Decode(e.into()))
}

/// True if any user is an admin who is not disabled.
pub async fn admin_exists(db: &Db) -> sqlx::Result<bool> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM users WHERE role = 'admin' AND disabled = 0)
           AS "exists!: bool""#
    )
    .fetch_one(db.read())
    .await
}

/// The credentials of `username`, in any case.
pub async fn credentials(db: &Db, username: &str) -> sqlx::Result<Option<Credentials>> {
    sqlx::query_as!(
        Credentials,
        r#"SELECT id AS user_id, password_hash, disabled AS "disabled: bool"
           FROM users WHERE username = ?"#,
        username
    )
    .fetch_optional(db.read())
    .await
}

/// The account of the user `id`, if any.
pub async fn account(db: &Db, id: i64) -> sqlx::Result<Option<Account>> {
    sqlx::query_as!(
        Account,
        r#"SELECT username, created_at, password_hash, oidc_subject IS NOT NULL AS "oidc!: bool"
           FROM users WHERE id = ?"#,
        id
    )
    .fetch_optional(db.read())
    .await
}

/// Replaces the name and the email of the user `id`.
pub async fn set_profile(
    db: &Db,
    id: i64,
    display_name: &str,
    email: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE users SET display_name = ?, email = ? WHERE id = ?",
        display_name,
        email,
        id
    )
    .execute(db.write())
    .await
    .map(|_| ())
}

/// Replaces the password hash of the user `id`, and ends the links to a new password the user
/// has not used: one seen by someone else must not change the new password.
pub async fn set_password_hash(db: &Db, id: i64, hash: &str) -> sqlx::Result<()> {
    let mut tx = db.begin_write().await?;
    sqlx::query!("UPDATE users SET password_hash = ? WHERE id = ?", hash, id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM password_resets WHERE user_id = ?", id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

/// Records a sign-in of the user `id` at `now` (Unix seconds).
pub async fn signed_in(db: &Db, id: i64, now: i64) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE users SET last_login_at = ?1, last_seen_at = ?1 WHERE id = ?2",
        now,
        id
    )
    .execute(db.write())
    .await
    .map(|_| ())
}

/// Deletes the user `id` and, with it, its sessions. True if it existed.
pub async fn delete(db: &Db, id: i64) -> sqlx::Result<bool> {
    let deleted = sqlx::query!("DELETE FROM users WHERE id = ?", id)
        .execute(db.write())
        .await?;
    Ok(deleted.rows_affected() > 0)
}

#[cfg(test)]
mod tests;
