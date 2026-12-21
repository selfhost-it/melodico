//! What an admin does to the users: the list of the Users page, creating users,
//! the rights, disabling and deleting. The server never stays without an enabled admin: the last one keeps the role, stays
//! enabled and is not deleted. Each change checks it in the statement that writes, so two admins
//! that demote each other at once cannot both succeed. See docs/auth.md, "Users".

use serde::Deserialize;

use crate::access::{Libraries, Overrides, Quality, Rights, Role};
use crate::db::Db;
use crate::playlists::Changed;

/// Why a change of a user did not happen.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// No such user.
    NotFound,
    /// The user is the last enabled admin.
    LastAdmin,
    /// The database failed: the message is for the logs.
    Internal(String),
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Error::Internal(format!("users: {e}"))
    }
}

/// A user as the Users page lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub rights: Rights,
    pub disabled: bool,
    /// Signs in through OIDC.
    pub oidc: bool,
    /// Unix seconds, unknown for older links.
    pub oidc_linked_at: Option<i64>,
    /// Has a password of melodico, linked to OIDC or not.
    pub local_password: bool,
    /// Unix seconds: "Dal 3 gennaio 2025".
    pub created_at: i64,
    /// The last use of a session or of an app key, in Unix seconds; None if never.
    pub last_seen_at: Option<i64>,
    /// How many plays the user has.
    pub plays: i64,
    /// How many playlists the user shares: they go, for everyone, with the user.
    pub shared_playlists: i64,
}

/// What each library holds, beside its name on the Users page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    /// The tracks of the music library that are not missing.
    pub tracks: i64,
    pub audiobooks: i64,
    /// The stations of the radio catalog and those an admin published.
    pub stations: i64,
}

/// Every user, by display name.
pub async fn list(db: &Db) -> Result<Vec<Listed>, Error> {
    let rows = sqlx::query!(
        r#"SELECT u.id, u.username, u.display_name, u.email, u.role, u.perm_overrides,
                  u.lib_music AS "lib_music: bool", u.lib_audiobooks AS "lib_audiobooks: bool",
                  u.lib_radio AS "lib_radio: bool", u.max_quality, u.disabled AS "disabled: bool",
                  u.oidc_subject IS NOT NULL AS "oidc!: bool", u.oidc_linked_at,
                  u.password_hash IS NOT NULL AS "local_password!: bool", u.created_at,
                  nullif(max(coalesce(u.last_seen_at, 0),
                             coalesce((SELECT max(k.last_used_at) FROM app_keys k
                                       WHERE k.user_id = u.id), 0)), 0)
                      AS "last_seen_at?: i64",
                  (SELECT count(*) FROM plays p WHERE p.user_id = u.id) AS "plays!: i64",
                  (SELECT count(*) FROM playlists l WHERE l.owner_id = u.id AND l.shared = 1)
                      AS "shared_playlists!: i64"
           FROM users u ORDER BY u.display_name COLLATE NOCASE, u.id"#
    )
    .fetch_all(db.read())
    .await?;
    rows.into_iter()
        .map(|row| {
            let libraries = Libraries {
                music: row.lib_music,
                audiobooks: row.lib_audiobooks,
                radio: row.lib_radio,
            };
            let rights =
                Rights::from_columns(&row.role, &row.perm_overrides, libraries, &row.max_quality)
                    .map_err(Error::Internal)?;
            Ok(Listed {
                id: row.id,
                username: row.username,
                display_name: row.display_name,
                email: row.email,
                rights,
                disabled: row.disabled,
                oidc: row.oidc,
                oidc_linked_at: row.oidc_linked_at,
                local_password: row.local_password,
                created_at: row.created_at,
                last_seen_at: row.last_seen_at,
                plays: row.plays,
                shared_playlists: row.shared_playlists,
            })
        })
        .collect()
}

/// The rights of the user `id`.
pub async fn rights(db: &Db, id: i64) -> Result<Rights, Error> {
    let row = sqlx::query!(
        r#"SELECT role, perm_overrides, lib_music AS "lib_music: bool",
                  lib_audiobooks AS "lib_audiobooks: bool", lib_radio AS "lib_radio: bool",
                  max_quality
           FROM users WHERE id = ?"#,
        id
    )
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)?;
    let libraries = Libraries {
        music: row.lib_music,
        audiobooks: row.lib_audiobooks,
        radio: row.lib_radio,
    };
    Rights::from_columns(&row.role, &row.perm_overrides, libraries, &row.max_quality)
        .map_err(Error::Internal)
}

/// The body of `PATCH /api/admin/users/{id}`: what changes, the rest stays. Any other key or value
/// is refused.
#[derive(Debug, Default, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RightsPatch {
    pub role: Option<Role>,
    /// Replaces every override.
    #[schema(inline)]
    pub overrides: Option<Overrides>,
    pub libraries: Option<Libraries>,
    pub max_quality: Option<Quality>,
}

/// Creates the user `username` that an admin adds, with `password_hash`, `email` and
/// `rights`: its display name is the username, and it has no OIDC link. Its id, or None when the
/// username is taken, with other upper and lower case letters too; the unique index decides, so of
/// two requests at once for the same name only one succeeds.
pub async fn create(
    db: &Db,
    username: &str,
    password_hash: &str,
    email: Option<&str>,
    rights: &Rights,
) -> Result<Option<i64>, Error> {
    let role = rights.role.as_str();
    let overrides = serde_json::to_string(&rights.overrides).expect("overrides are JSON");
    let quality = rights.max_quality.as_str();
    let created = sqlx::query_scalar!(
        "INSERT INTO users (username, display_name, email, role, perm_overrides, lib_music,
                            lib_audiobooks, lib_radio, max_quality, password_hash)
         VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) RETURNING id",
        username,
        email,
        role,
        overrides,
        rights.libraries.music,
        rights.libraries.audiobooks,
        rights.libraries.radio,
        quality,
        password_hash
    )
    .fetch_one(db.write())
    .await;
    match created {
        Ok(id) => Ok(Some(id)),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Sets the role, the permission overrides, the libraries and the maximum quality of the user `id`.
/// They apply at its next request. The last enabled admin keeps the role.
pub async fn set_rights(db: &Db, id: i64, rights: &Rights) -> Result<(), Error> {
    let patch = RightsPatch {
        role: Some(rights.role),
        overrides: Some(rights.overrides.clone()),
        libraries: Some(rights.libraries),
        max_quality: Some(rights.max_quality),
    };
    update_rights(db, id, &patch).await
}

/// Changes only what `patch` names, in the statement that writes, so a concurrent change of another
/// field is never undone. The last enabled admin keeps the role.
pub async fn update_rights(db: &Db, id: i64, patch: &RightsPatch) -> Result<(), Error> {
    let role = patch.role.map(Role::as_str);
    let overrides = patch
        .overrides
        .as_ref()
        .map(|overrides| serde_json::to_string(overrides).expect("overrides are JSON"));
    let (music, audiobooks, radio) = (
        patch.libraries.map(|l| l.music),
        patch.libraries.map(|l| l.audiobooks),
        patch.libraries.map(|l| l.radio),
    );
    let quality = patch.max_quality.map(Quality::as_str);
    let updated = sqlx::query!(
        "UPDATE users SET role = coalesce(?1, role), perm_overrides = coalesce(?2, perm_overrides),
                          lib_music = coalesce(?3, lib_music),
                          lib_audiobooks = coalesce(?4, lib_audiobooks),
                          lib_radio = coalesce(?5, lib_radio),
                          max_quality = coalesce(?6, max_quality)
         WHERE id = ?7
           AND (coalesce(?1, role) = 'admin' OR role != 'admin' OR disabled = 1
                OR EXISTS (SELECT 1 FROM users o
                           WHERE o.role = 'admin' AND o.disabled = 0 AND o.id != ?7))",
        role,
        overrides,
        music,
        audiobooks,
        radio,
        quality,
        id
    )
    .execute(db.write())
    .await?;
    done(db, id, updated.rows_affected()).await
}

/// Sets the email of the user `id`, None for no email: the first sign-in with Authentik
/// links the account by it. Ok(false) when the account is linked already, in the statement that
/// writes: the provider then sets the email at each sign-in.
pub async fn set_email(db: &Db, id: i64, email: Option<&str>) -> Result<bool, Error> {
    let updated = sqlx::query!(
        "UPDATE users SET email = ?1 WHERE id = ?2 AND oidc_subject IS NULL",
        email,
        id
    )
    .execute(db.write())
    .await?;
    if updated.rows_affected() > 0 {
        return Ok(true);
    }
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM users WHERE id = ?) AS "exists!: bool""#,
        id
    )
    .fetch_one(db.write())
    .await?;
    if exists {
        Ok(false)
    } else {
        Err(Error::NotFound)
    }
}

/// Disables the user `id`, ending its sessions, or enables it again. A disabled user cannot sign
/// in, and its sessions and app keys stop working. The last enabled admin stays enabled.
pub async fn set_disabled(db: &Db, id: i64, disabled: bool) -> Result<(), Error> {
    let mut tx = db.begin_write().await?;
    let updated = sqlx::query!(
        "UPDATE users SET disabled = ?1
         WHERE id = ?2
           AND (?1 = 0 OR role != 'admin' OR disabled = 1
                OR EXISTS (SELECT 1 FROM users o
                           WHERE o.role = 'admin' AND o.disabled = 0 AND o.id != ?2))",
        disabled,
        id
    )
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        drop(tx);
        return done(db, id, 0).await;
    }
    if disabled {
        sqlx::query!("DELETE FROM sessions WHERE user_id = ?", id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Deletes the user `id` and everything that is its own: sessions, app keys, ratings, favorites,
/// plays, playlists (shared ones too), personal stations and the radio history. Its playlists,
/// whose covers go and whose users hear of it. The last enabled admin is not deleted.
pub async fn delete(db: &Db, id: i64) -> Result<Vec<Changed>, Error> {
    let mut tx = db.begin_write().await?;
    let playlists = sqlx::query_as!(
        Changed,
        r#"SELECT id, shared AS "shared: bool" FROM playlists WHERE owner_id = ? ORDER BY id"#,
        id
    )
    .fetch_all(&mut *tx)
    .await?;
    let deleted = sqlx::query!(
        "DELETE FROM users
         WHERE id = ?1
           AND (role != 'admin' OR disabled = 1
                OR EXISTS (SELECT 1 FROM users o
                           WHERE o.role = 'admin' AND o.disabled = 0 AND o.id != ?1))",
        id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    done(db, id, deleted.rows_affected()).await?;
    Ok(playlists)
}

/// What each library holds.
pub async fn counts(db: &Db) -> Result<Counts, Error> {
    let row = sqlx::query!(
        r#"SELECT (SELECT count(*) FROM tracks WHERE missing_since IS NULL) AS "tracks!: i64",
                  (SELECT count(*) FROM radio_stations)
                  + (SELECT count(*) FROM radio_custom_stations WHERE published = 1)
                      AS "stations!: i64""#
    )
    .fetch_one(db.read())
    .await?;
    Ok(Counts {
        tracks: row.tracks,
        // shortcut: no audiobook library yet; count its items when it comes.
        audiobooks: 0,
        stations: row.stations,
    })
}

/// Ok if a statement changed the user `id`; else why not: the user is gone, or is the last admin.
async fn done(db: &Db, id: i64, changed: u64) -> Result<(), Error> {
    if changed > 0 {
        return Ok(());
    }
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM users WHERE id = ?) AS "exists!: bool""#,
        id
    )
    .fetch_one(db.write())
    .await?;
    Err(if exists {
        Error::LastAdmin
    } else {
        Error::NotFound
    })
}

#[cfg(test)]
mod tests;
