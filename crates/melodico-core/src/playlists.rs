//! Users manage their playlists and can copy shared playlists. Admins may also change covers
//! of shared playlists. A track that leaves the library stays in its playlists as unavailable.
//! See docs/playlists.md.

mod cover;
pub mod covers;
mod played;
pub mod prompt;
pub(crate) mod read;
pub mod smart;
mod tracks;
pub(crate) mod write;

use sqlx::SqliteConnection;

use crate::db::Db;

pub use cover::{
    AlbumCover, Choice, CoverFile, album_covers, can_change, choose, collage_albums,
    collage_playlists, cover, cover_files, set_collage,
};
pub use played::played;
pub use read::{
    Entry, PAGE, Playlist, Summary, Unavailable, available_positions, list, owner_usernames, page,
    recent_mine, show, song_ids, unavailable,
};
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
    /// The selected cover must be changed before deleting this image.
    InUse,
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
    owner: i64,
    cover_id: Option<i64>,
    cover_kind: String,
    shared: bool,
    smart: bool,
}

/// The playlist `id` for `user` to change: `NotFound` if the user cannot see it, `NotOwner` if it
/// is shared by another.
async fn owned(conn: &mut SqliteConnection, user: i64, id: i64) -> Result<Owned, Error> {
    cover_owned(conn, user, false, id).await
}

/// Admins may also change the cover of a playlist shared with them.
async fn cover_owned(
    conn: &mut SqliteConnection,
    user: i64,
    admin: bool,
    id: i64,
) -> Result<Owned, Error> {
    let row = sqlx::query!(
        r#"SELECT owner_id, cover_id, cover_kind, shared AS "shared: bool", kind = 'smart' AS "smart!: bool"
           FROM playlists WHERE id = ?"#,
        id
    )
    .fetch_optional(conn)
    .await?
    .ok_or(Error::NotFound)?;
    match (row.owner_id == user || (admin && row.shared), row.shared) {
        (true, _) => Ok(Owned {
            owner: row.owner_id,
            cover_id: row.cover_id,
            cover_kind: row.cover_kind,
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
