//! Playlists: manual playlists of each user, with tracks in the order the owner gives
//! them. Only the owner changes a playlist; a shared one is visible, read-only, to every user, who
//! can save a copy of their own. A track that leaves the library stays in its playlists, as
//! unavailable. See docs/playlists.md.

mod cover;
pub mod prompt;
pub(crate) mod read;
pub mod smart;
mod tracks;
pub(crate) mod write;

use sqlx::SqliteConnection;

use crate::db::Db;

pub use cover::{
    AlbumCover, CoverFile, can_change, collage_albums, collage_playlists, cover, cover_files,
    set_ai, set_collage, set_upload, use_collage, use_previous,
};
pub use read::{Entry, PAGE, Playlist, Summary, list, page, recent_mine, show};
pub use tracks::{MAX_TRACKS, add, move_to, remove, replace};
pub use write::{Edit, copy, create, create_with, delete, update, update_with};

/// Why a request on playlists failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The request is not valid: the message says why, for people.
    Invalid(&'static str),
    /// No such playlist for this user (another's that is not shared), or no such track.
    NotFound,
    /// The rules of a smart playlist are not valid: a problem for each.
    Rules(Vec<smart::Problem>),
    /// The user sees the playlist, shared by another, but may not change it.
    NotOwner,
    /// The database failed: the message is for the logs.
    Internal(String),
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Error::Internal(format!("playlists: {e}"))
    }
}

impl From<crate::library::Error> for Error {
    fn from(e: crate::library::Error) -> Self {
        match e {
            crate::library::Error::Invalid(message) => Error::Invalid(message),
            crate::library::Error::NotFound => Error::NotFound,
            crate::library::Error::Internal(cause) => Error::Internal(cause),
        }
    }
}

/// A playlist that changed: who should hear of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed {
    pub id: i64,
    /// Shared before or after the change: every user sees it.
    pub shared: bool,
}

/// A playlist as the owner may change it.
struct Owned {
    shared: bool,
    smart: bool,
}

/// The playlist `id` for `user` to change: `NotFound` if the user cannot see it, `NotOwner` if it
/// is shared by another.
async fn owned(conn: &mut SqliteConnection, user: i64, id: i64) -> Result<Owned, Error> {
    let row = sqlx::query!(
        r#"SELECT owner_id, shared AS "shared: bool", kind = 'smart' AS "smart!: bool"
           FROM playlists WHERE id = ?"#,
        id
    )
    .fetch_optional(conn)
    .await?
    .ok_or(Error::NotFound)?;
    match (row.owner_id == user, row.shared) {
        (true, _) => Ok(Owned {
            shared: row.shared,
            smart: row.smart,
        }),
        (false, true) => Err(Error::NotOwner),
        (false, false) => Err(Error::NotFound),
    }
}

/// Whether the playlist `id`, which `user` owns, is smart: `NotFound` if the user cannot see it,
/// `NotOwner` if it is shared by another.
pub async fn is_smart(db: &Db, user: i64, id: i64) -> Result<bool, Error> {
    let mut conn = db.read().acquire().await?;
    Ok(owned(&mut conn, user, id).await?.smart)
}

/// Marks the playlist `id` as changed now: "Modificate di recente".
async fn touch(conn: &mut SqliteConnection, id: i64) -> Result<(), Error> {
    sqlx::query!(
        "UPDATE playlists SET updated_at = unixepoch() WHERE id = ?",
        id
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
