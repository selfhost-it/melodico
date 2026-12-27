//! The playlists a user sees: their own and those shared by others.

use std::collections::{HashMap, HashSet};

use futures_util::stream::FuturesUnordered;
use futures_util::{TryStreamExt, future};
use serde::Serialize;

use super::Error;
use super::smart::{self, Definition};
use crate::db::Db;
use crate::library::Named;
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
    /// The genres that the rules of a smart playlist name, also those without tracks now.
    pub rule_genres: Vec<Named>,
    /// The artists that the rules of a smart playlist name, also those without tracks now.
    pub rule_artists: Vec<Named>,
    /// In order; for a smart playlist, those of the page asked for, computed now.
    pub tracks: Vec<Entry>,
}

/// The tracks of a page of a smart playlist when the request names none.
pub const PAGE: i64 = 100;

// Keep the projection and ordering identical for list, show and Home. Both query
// variants are checked by sqlx at compile time.
macro_rules! summary_query {
    ($source:literal, $user:expr, $scope:expr) => {
        sqlx::query_as!(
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
           "#
                + $source
                + "
           ORDER BY p.updated_at DESC, p.id DESC",
            $user,
            $scope
        )
    };
}

/// The playlists `user` sees, the last changed first; only `id` if given.
async fn summaries(db: &Db, user: i64, id: Option<i64>) -> Result<Vec<Summary>, Error> {
    let rows = summary_query!(
        "FROM playlists AS p JOIN users AS u ON u.id = p.owner_id
           WHERE (p.owner_id = ?1 OR p.shared = 1) AND (?2 IS NULL OR p.id = ?2)",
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
    // Bound the input before looking up track counts, durations and play times.
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let rows = summary_query!(
        "FROM (SELECT id FROM playlists WHERE owner_id = ?1
               ORDER BY updated_at DESC, id DESC LIMIT ?2) AS recent
         JOIN playlists AS p ON p.id = recent.id
         JOIN users AS u ON u.id = p.owner_id",
        user,
        limit
    )
    .fetch_all(db.read())
    .await?;
    counted(db, rows).await
}

/// `rows` with each smart playlist counted now; one deleted since `rows` were read drops out.
pub(crate) async fn counted(db: &Db, mut rows: Vec<Summary>) -> Result<Vec<Summary>, Error> {
    let smarts = rows.iter_mut().filter(|s| s.kind == "smart");
    let counts: FuturesUnordered<_> = smarts
        .map(|summary| async move {
            match smart::count(db, summary).await {
                Err(Error::NotFound) => Ok(Some(summary.id)),
                done => done.map(|()| None),
            }
        })
        .collect();
    let gone: HashSet<_> = counts.try_filter_map(future::ok).try_collect().await?;
    if !gone.is_empty() {
        rows.retain(|s| !gone.contains(&s.id));
    }
    Ok(rows)
}

/// Only the apps need usernames. Keep the web summary's display name separate.
pub async fn owner_usernames(db: &Db, list: &[Summary]) -> Result<HashMap<i64, String>, Error> {
    if list.is_empty() {
        return Ok(HashMap::new());
    }
    let ids: Vec<_> = list.iter().map(|p| p.owner_id).collect();
    let ids = serde_json::to_string(&ids).expect("owner ids serialize");
    let rows = sqlx::query!(
        "SELECT id, username FROM users WHERE id IN (SELECT value FROM json_each(?))",
        ids
    )
    .fetch_all(db.read())
    .await?;
    Ok(rows.into_iter().map(|u| (u.id, u.username)).collect())
}

async fn summary(db: &Db, user: i64, id: i64) -> Result<Summary, Error> {
    summaries(db, user, Some(id))
        .await?
        .pop()
        .ok_or(Error::NotFound)
}

/// A playlist visible to the app with its ordered track IDs. The app builds
/// its own song models and counts the available entries in that result.
pub async fn song_ids(
    db: &Db,
    user: i64,
    id: i64,
    smart_limit: i64,
) -> Result<(Summary, Vec<i64>), Error> {
    let summary = summary(db, user, id).await?;
    let ids = if summary.kind == "smart" {
        smart::ordered_ids(db, id, summary.owner_id, smart_limit).await?
    } else {
        sqlx::query_scalar!(
            "SELECT track_id FROM playlist_tracks WHERE playlist_id = ? ORDER BY position",
            id
        )
        .fetch_all(db.read())
        .await?
    };
    Ok((summary, ids))
}

/// Positions of the available songs of an owned manual playlist, in the
/// order the apps see. Each occurrence of a track has its own position.
pub async fn available_positions(db: &Db, user: i64, id: i64) -> Result<Vec<i64>, Error> {
    let positions = sqlx::query_scalar!(
        "SELECT pt.position FROM playlist_tracks AS pt
         JOIN playlists AS p ON p.id = pt.playlist_id
         JOIN tracks AS t ON t.id = pt.track_id
         WHERE pt.playlist_id = ? AND p.owner_id = ? AND p.kind = 'manual'
               AND t.missing_since IS NULL
         ORDER BY pt.position",
        id,
        user
    )
    .fetch_all(db.read())
    .await?;
    if positions.is_empty() {
        // A playlist deleted since the initial ownership check also has no
        // positions. Preserve NotFound before the caller validates indexes.
        let mut conn = db.read().acquire().await?;
        super::owned(&mut conn, user, id).await?;
    }
    Ok(positions)
}

/// The page of the playlist `id` as `user` sees it, with its tracks in order: `NotFound` if the
/// user cannot see it. A smart playlist has its first [`PAGE`] tracks.
pub async fn show(db: &Db, user: i64, id: i64) -> Result<Playlist, Error> {
    page(db, user, id, Some(0), PAGE).await
}

/// As [`show`]; a smart playlist, computed now, has its tracks from `offset`, at most `count`, or
/// without `offset` as many drawn at random from all those `user` has not disabled, while a manual one
/// has all of them.
pub async fn page(
    db: &Db,
    user: i64,
    id: i64,
    offset: Option<i64>,
    count: i64,
) -> Result<Playlist, Error> {
    let summary = summary(db, user, id).await?;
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
        rule_genres: Vec::new(),
        rule_artists: Vec::new(),
        tracks,
    })
}
