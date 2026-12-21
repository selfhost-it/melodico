//! The playlists a user sees: their own and those shared by others.

use futures_util::future::try_join_all;
use serde::Serialize;

use super::Error;
use super::smart::{self, Definition};
use crate::db::Db;
use crate::library::tracks::{self, Track};

/// A playlist in the list, and the head of its page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = PlaylistSummary)]
pub struct Summary {
    pub id: i64,
    pub name: String,
    pub description: String,
    /// `manual` or `smart`.
    pub kind: String,
    pub owner_id: i64,
    /// The display name of the owner: "di Marco".
    pub owner: String,
    /// The user owns it, so may change it.
    pub mine: bool,
    /// Visible, read-only, to every user.
    pub shared: bool,
    /// `collage`, `upload` or `ai`.
    pub cover_kind: String,
    pub cover_hash: Option<String>,
    /// The tracks, available or not; of a smart playlist, those of its rules now.
    pub track_count: i64,
    /// The length of the available tracks.
    pub duration_ms: i64,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds: the last change of its name, description or tracks.
    pub updated_at: i64,
    /// Last start by the requesting listener in Unix seconds, or null if never played.
    pub played_at: Option<i64>,
}

/// A track of a playlist, at its position.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[schema(as = PlaylistEntry)]
pub struct Entry {
    /// From 0.
    pub position: i64,
    pub track_id: i64,
    /// Unix seconds.
    pub added_at: i64,
    /// Null when the track is not available (missing from the music folder, or gone): the player
    /// skips it.
    pub track: Option<Track>,
}

/// The page of a playlist.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Playlist {
    #[serde(flatten)]
    pub summary: Summary,
    /// The rules of a smart playlist; null for a manual one.
    pub smart: Option<Definition>,
    /// In order; for a smart playlist, those of the page asked for, computed now.
    pub tracks: Vec<Entry>,
}

/// The tracks of a page of a smart playlist when the request names none.
pub const PAGE: i64 = 100;

/// The playlists `user` sees, the last changed first; only `id` if given.
async fn summaries(db: &Db, user: i64, id: Option<i64>) -> Result<Vec<Summary>, Error> {
    let rows = sqlx::query_as!(
        Summary,
        r#"SELECT p.id AS "id!", p.name, p.description, p.kind, p.owner_id,
                  u.display_name AS owner, p.owner_id = ?1 AS "mine!: bool",
                  p.shared AS "shared!: bool", p.cover_kind, p.cover_hash,
                  (SELECT count(*) FROM playlist_tracks AS pt WHERE pt.playlist_id = p.id)
                      AS "track_count!: i64",
                  (SELECT coalesce(sum(t.duration_ms), 0) FROM playlist_tracks AS pt
                   JOIN tracks AS t ON t.id = pt.track_id AND t.missing_since IS NULL
                   WHERE pt.playlist_id = p.id) AS "duration_ms!: i64",
                  p.created_at, p.updated_at,
                  (SELECT played_at FROM playlist_plays
                   WHERE user_id = ?1 AND playlist_id = p.id) AS "played_at?: i64"
           FROM playlists AS p JOIN users AS u ON u.id = p.owner_id
           WHERE (p.owner_id = ?1 OR p.shared = 1) AND (?2 IS NULL OR p.id = ?2)
           ORDER BY p.updated_at DESC, p.id DESC"#,
        user,
        id
    )
    .fetch_all(db.read())
    .await?;
    Ok(rows)
}

/// The playlists of `user` and those shared by others, the last changed first ("Modificate di
/// recente"); a smart playlist with its tracks now.
pub async fn list(db: &Db, user: i64) -> Result<Vec<Summary>, Error> {
    counted(db, summaries(db, user, None).await?).await
}

/// The `limit` playlists of `user`'s own changed last ("Le tue playlist" of the Home); a smart
/// playlist with its tracks now.
pub async fn recent_mine(db: &Db, user: i64, limit: usize) -> Result<Vec<Summary>, Error> {
    let mut rows = summaries(db, user, None).await?;
    rows.retain(|s| s.mine);
    rows.truncate(limit);
    counted(db, rows).await
}

/// `rows` with each smart playlist counted now; one deleted since `rows` were read drops out.
pub(crate) async fn counted(db: &Db, mut rows: Vec<Summary>) -> Result<Vec<Summary>, Error> {
    let smarts = rows.iter_mut().filter(|s| s.kind == "smart");
    let gone = try_join_all(smarts.map(|summary| async move {
        match smart::count(db, &mut *summary).await {
            Err(Error::NotFound) => Ok(Some(summary.id)),
            done => done.map(|()| None),
        }
    }))
    .await?;
    rows.retain(|s| !gone.contains(&Some(s.id)));
    Ok(rows)
}

/// The page of the playlist `id` as `user` sees it, with its tracks in order: `NotFound` if the
/// user cannot see it. A smart playlist has its first [`PAGE`] tracks.
pub async fn show(db: &Db, user: i64, id: i64) -> Result<Playlist, Error> {
    page(db, user, id, 0, PAGE).await
}

/// As [`show`]; a smart playlist, computed now, has its tracks from `offset`, at most `count`,
/// while a manual one has all of them.
pub async fn page(db: &Db, user: i64, id: i64, offset: i64, count: i64) -> Result<Playlist, Error> {
    let summary = summaries(db, user, Some(id))
        .await?
        .pop()
        .ok_or(Error::NotFound)?;
    if summary.kind == "smart" {
        return smart::page(db, user, summary, offset, count).await;
    }
    let rows = sqlx::query!(
        "SELECT position, track_id, added_at FROM playlist_tracks
         WHERE playlist_id = ? ORDER BY position",
        id
    )
    .fetch_all(db.read())
    .await?;
    let ids: Vec<i64> = rows.iter().map(|r| r.track_id).collect();
    let found = tracks::by_ids(db, user, &ids).await?;
    let tracks = rows
        .into_iter()
        .map(|r| Entry {
            position: r.position,
            track_id: r.track_id,
            added_at: r.added_at,
            track: found.get(&r.track_id).cloned(),
        })
        .collect();
    Ok(Playlist {
        summary,
        smart: None,
        tracks,
    })
}
