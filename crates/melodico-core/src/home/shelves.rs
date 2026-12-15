//! The albums of the Home: the album of the month, the album to resume and the albums added, and the
//! new albums of the last scan for the welcome line.

use std::collections::HashMap;

use serde::Serialize;

use crate::db::Db;
use crate::library::Error;

/// An album on the Home.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct HomeAlbum {
    pub id: i64,
    pub title: String,
    /// The main artist; null for none.
    pub artist_id: Option<i64>,
    pub artist: Option<String>,
    /// The hash of the cover, which changes with it; null without a cover.
    pub cover_hash: Option<String>,
    /// `#rrggbb`.
    pub dominant_color: Option<String>,
    pub track_count: i64,
    /// When the scan found it, in Unix seconds: "aggiunto 2 giorni fa".
    pub added_at: i64,
}

/// "Album del mese".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct MonthAlbum {
    #[serde(flatten)]
    pub album: HomeAlbum,
    /// The plays of its tracks by the user this month.
    pub plays: i64,
}

/// "Riprendi": "Album · 27%", "traccia 3 di 11".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Resume {
    #[serde(flatten)]
    pub album: HomeAlbum,
    /// The current track of the saved queue.
    pub track_id: i64,
    /// Its place in the album, from 1, of `track_count`.
    pub track_number: i64,
    /// The time listened of the album, up to the position in the current track, in percent of
    /// its length, rounded.
    pub percent: i64,
}

/// For the welcome line: "Hai 3 album nuovi dall'ultima scansione".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Welcome {
    /// The albums that the last scan that ended well added.
    pub new_albums: i64,
}

/// The album the user is listening to, from the saved queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LastPlayed {
    pub album: i64,
    track: i64,
    number: i64,
    percent: i64,
}

impl LastPlayed {
    pub(super) fn resume(self, album: HomeAlbum) -> Resume {
        Resume {
            album,
            track_id: self.track,
            track_number: self.number,
            percent: self.percent,
        }
    }
}

/// Within this much of the end of its last track an album is over.
const END_MS: i64 = 5_000;

/// The album of the current track of `user`'s saved queue, when the queue holds the whole album in
/// album order around it (a track played alone, or the album shuffled, is no album to resume: the
/// tracks before it did not play), unless it played to the end of the album.
pub(super) async fn last_played(db: &Db, user: i64) -> Result<Option<LastPlayed>, Error> {
    let queue = sqlx::query!(
        r#"SELECT track_ids AS "track_ids!: String", current_index AS "index!: i64",
                  position_ms AS "position!: i64"
           FROM play_queue WHERE user_id = ?"#,
        user
    )
    .fetch_optional(db.read())
    .await?;
    let Some(queue) = queue else {
        return Ok(None);
    };
    let ids: Vec<i64> = serde_json::from_str(&queue.track_ids).unwrap_or_default();
    let Some(index) = usize::try_from(queue.index).ok() else {
        return Ok(None);
    };
    let Some(&current) = ids.get(index) else {
        return Ok(None);
    };
    // The present tracks of its album, in the order of the album page.
    let tracks = sqlx::query!(
        r#"SELECT t.id AS "id!: i64", t.album_id AS "album!: i64", t.duration_ms AS "ms!: i64"
           FROM tracks AS t
           WHERE t.album_id = (SELECT album_id FROM tracks WHERE id = ? AND missing_since IS NULL)
             AND t.missing_since IS NULL
           ORDER BY coalesce(t.disc_no, 1), t.track_no IS NULL, t.track_no, t.sort_title, t.id"#,
        current
    )
    .fetch_all(db.read())
    .await?;
    let Some(at) = tracks.iter().position(|t| t.id == current) else {
        return Ok(None);
    };
    let album = index
        .checked_sub(at)
        .and_then(|start| ids.get(start..start + tracks.len()));
    if !album.is_some_and(|queued| queued.iter().eq(tracks.iter().map(|t| &t.id))) {
        return Ok(None);
    }
    let ms = tracks[at].ms.max(0);
    let position = queue.position.min(ms);
    // At the end of the queue the player keeps its last track at its end.
    if at + 1 == tracks.len() && position > 0 && position + END_MS >= ms {
        return Ok(None);
    }
    let before: i64 = tracks[..at].iter().map(|t| t.ms.max(0)).sum();
    let total: i64 = tracks.iter().map(|t| t.ms.max(0)).sum();
    let number = i64::try_from(at + 1).unwrap_or(i64::MAX);
    let count = i64::try_from(tracks.len()).unwrap_or(i64::MAX);
    // Without lengths, the place of the track tells.
    let percent = if total > 0 {
        ((before + position) * 200 + total) / (total * 2)
    } else {
        ((number - 1) * 200 + count) / (count * 2)
    };
    Ok(Some(LastPlayed {
        album: tracks[at].album,
        track: current,
        number,
        percent,
    }))
}

/// The ids of the `limit` albums added last.
pub(super) async fn added(db: &Db, limit: i64) -> Result<Vec<i64>, Error> {
    let ids = sqlx::query_scalar!(
        r#"SELECT id AS "id!: i64" FROM albums WHERE track_count > 0
           ORDER BY added_at DESC, id DESC LIMIT ?"#,
        limit
    )
    .fetch_all(db.read())
    .await?;
    Ok(ids)
}

/// The albums `ids` that have a present track, by id.
pub(super) async fn albums(db: &Db, ids: &[i64]) -> Result<HashMap<i64, HomeAlbum>, Error> {
    let ids = serde_json::to_string(ids).map_err(|e| Error::Internal(format!("home: {e}")))?;
    let rows = sqlx::query_as!(
        HomeAlbum,
        r#"SELECT al.id AS "id!: i64", al.title AS "title!: String",
                  al.album_artist_id AS "artist_id?: i64", ar.name AS "artist?: String",
                  al.cover_hash AS "cover_hash?: String",
                  al.dominant_color AS "dominant_color?: String",
                  al.track_count AS "track_count!: i64", al.added_at AS "added_at!: i64"
           FROM json_each(?1) AS ids CROSS JOIN albums AS al ON al.id = ids.value
           LEFT JOIN artists AS ar ON ar.id = al.album_artist_id
           WHERE al.track_count > 0"#,
        ids
    )
    .fetch_all(db.read())
    .await?;
    Ok(rows.into_iter().map(|a| (a.id, a)).collect())
}

/// The albums added since the start of the last scan that ended well; none before a scan.
pub(super) async fn welcome(db: &Db) -> Result<Welcome, Error> {
    let new_albums = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!: i64" FROM albums
           WHERE track_count > 0 AND added_at >= (
               SELECT started_at FROM jobs WHERE kind = 'scan' AND state = 'done'
               ORDER BY id DESC LIMIT 1)"#
    )
    .fetch_one(db.read())
    .await?;
    Ok(Welcome { new_albums })
}

#[cfg(test)]
mod tests;
