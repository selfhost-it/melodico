//! Creating, changing, deleting and copying playlists.

use serde::Deserialize;

use super::smart::{self, Definition};
use super::{Changed, Error, owned, tracks};
use crate::db::Db;
use crate::search;

/// The longest name and description, in characters.
pub(super) const NAME_MAX: usize = 200;
const DESCRIPTION_MAX: usize = 2000;

/// What a change of a playlist sets; what is `None` stays.
#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
#[schema(as = PlaylistEdit)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub name: Option<String>,
    pub description: Option<String>,
    /// Needs the permission `share_playlists`.
    pub shared: Option<bool>,
    /// The rules of a smart playlist.
    pub smart: Option<Definition>,
}

/// `name` without white space around it: 1 to 200 characters.
pub(crate) fn name(name: &str) -> Result<&str, Error> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(Error::Invalid("a name has 1 to 200 characters"));
    }
    Ok(name)
}

pub(crate) fn description(description: &str) -> Result<&str, Error> {
    if description.chars().count() > DESCRIPTION_MAX {
        return Err(Error::Invalid("a description has at most 2000 characters"));
    }
    Ok(description.trim())
}

/// A new manual playlist of `user`, empty and not shared: its id.
pub async fn create(db: &Db, user: i64, title: &str, about: &str) -> Result<i64, Error> {
    create_with(db, user, title, about, &[]).await
}

/// As [`create`], with `songs` in that order: `NotFound`, and no playlist, if a track is not in
/// the library.
pub async fn create_with(
    db: &Db,
    user: i64,
    title: &str,
    about: &str,
    songs: &[i64],
) -> Result<i64, Error> {
    let (title, about) = (name(title)?, description(about)?);
    let mut tx = db.begin_write().await?;
    let id = sqlx::query!(
        "INSERT INTO playlists (owner_id, name, description) VALUES (?, ?, ?)",
        user,
        title,
        about
    )
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    tracks::populate(&mut tx, id, songs).await?;
    search::sync(&mut tx).await?;
    tx.commit().await?;
    Ok(id)
}

/// Changes the name, description, sharing or rules of the playlist `id` of `user`.
pub async fn update(db: &Db, user: i64, id: i64, edit: &Edit) -> Result<Changed, Error> {
    update_with(db, user, id, edit, &[], &[]).await
}

/// As [`update`], and in the same change, on a manual playlist, takes out the tracks at
/// `positions` and adds `songs` at the end: `Invalid` on a smart playlist or a position out of
/// range, `NotFound` if a track is not in the library. Nothing changes on an error.
pub async fn update_with(
    db: &Db,
    user: i64,
    id: i64,
    edit: &Edit,
    positions: &[i64],
    songs: &[i64],
) -> Result<Changed, Error> {
    let title = edit.name.as_deref().map(name).transpose()?;
    let about = edit.description.as_deref().map(description).transpose()?;
    let columns = edit.smart.as_ref().map(smart::columns).transpose()?;
    let mut tx = db.begin_write().await?;
    let before = owned(&mut tx, user, id).await?;
    if let Some((rules, sort, limit)) = columns {
        if !before.smart {
            return Err(Error::Invalid("only a smart playlist has rules"));
        }
        sqlx::query!(
            "UPDATE playlists SET rules = ?, sort = ?, limit_n = ? WHERE id = ?",
            rules,
            sort,
            limit,
            id
        )
        .execute(&mut *tx)
        .await?;
    }
    if !positions.is_empty() || !songs.is_empty() {
        tracks::splice(&mut tx, &before, id, positions, songs).await?;
    }
    sqlx::query!(
        "UPDATE playlists SET name = coalesce(?, name), description = coalesce(?, description),
                              shared = coalesce(?, shared), updated_at = unixepoch()
         WHERE id = ?",
        title,
        about,
        edit.shared,
        id
    )
    .execute(&mut *tx)
    .await?;
    search::sync(&mut tx).await?;
    tx.commit().await?;
    Ok(Changed {
        id,
        shared: before.shared || edit.shared == Some(true),
    })
}

/// Deletes the playlist `id` of `user`, with its tracks.
pub async fn delete(db: &Db, user: i64, id: i64) -> Result<Changed, Error> {
    let mut tx = db.begin_write().await?;
    let before = owned(&mut tx, user, id).await?;
    sqlx::query!("DELETE FROM playlists WHERE id = ?", id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Changed {
        id,
        shared: before.shared,
    })
}

/// "Salva una copia": a new playlist of `user`, not shared, with the name, description, rules and
/// tracks of the playlist `id`, which the user sees. Its id.
pub async fn copy(db: &Db, user: i64, id: i64) -> Result<i64, Error> {
    let mut tx = db.begin_write().await?;
    let copy = sqlx::query!(
        "INSERT INTO playlists (owner_id, name, description, kind, rules, sort, limit_n)
         SELECT ?1, name, description, kind, rules, sort, limit_n FROM playlists
         WHERE id = ?2 AND (owner_id = ?1 OR shared = 1)",
        user,
        id
    )
    .execute(&mut *tx)
    .await?;
    if copy.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    let copy = copy.last_insert_rowid();
    sqlx::query!(
        "INSERT INTO playlist_tracks (playlist_id, position, track_id, last_title, last_artist)
         SELECT ?, position, track_id, last_title, last_artist FROM playlist_tracks WHERE playlist_id = ?",
        copy,
        id
    )
    .execute(&mut *tx)
    .await?;
    search::sync(&mut tx).await?;
    tx.commit().await?;
    Ok(copy)
}

#[cfg(test)]
mod tests;
