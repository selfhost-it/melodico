//! The cover of each playlist: a collage of the covers of its albums, made again when its
//! tracks change, or a saved image. The files live in `data_dir/playlists/covers`;
//! `cover_ref` names the file, `cover_hash` is the SHA-256 of its content. See docs/playlists.md.

use super::{Changed, Error, cover_owned, smart};
use crate::db::Db;

/// The cover of an album, as the scan saved it (`albums.cover_source`, `cover_ref`, `cover_hash`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumCover {
    pub album_id: i64,
    pub source: String,
    pub reference: String,
    pub hash: String,
}

/// The file of a playlist cover and its hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverFile {
    pub reference: String,
    pub hash: String,
}

/// The covers of the albums of the playlist `id` with a cover, each once, in the order their first
/// available track comes; for a smart playlist, the first 500 tracks of its rules now. `None` if
/// there is no such playlist or its cover is not the collage.
pub async fn collage_albums(db: &Db, id: i64) -> Result<Option<Vec<AlbumCover>>, Error> {
    let row = sqlx::query!(
        r#"SELECT owner_id, kind = 'smart' AS "smart!: bool" FROM playlists
           WHERE id = ? AND cover_kind = 'collage'"#,
        id
    )
    .fetch_optional(db.read())
    .await?;
    let Some(row) = row else { return Ok(None) };
    Ok(Some(album_covers(db, id, row.owner_id, row.smart).await?))
}

/// Album covers in playlist order, including when a saved image is active.
pub async fn album_covers(
    db: &Db,
    id: i64,
    owner: i64,
    smart: bool,
) -> Result<Vec<AlbumCover>, Error> {
    let ids = track_ids(db, id, owner, smart).await?;
    let covers = sqlx::query_as!(
        AlbumCover,
        r#"SELECT al.id AS "album_id!", al.cover_source AS "source!", al.cover_ref AS "reference!",
                  al.cover_hash AS "hash!"
           FROM json_each(?) AS j
           JOIN tracks AS t ON t.id = j.value AND t.missing_since IS NULL
           JOIN albums AS al ON al.id = t.album_id
           WHERE al.cover_ref IS NOT NULL AND al.cover_hash IS NOT NULL
           GROUP BY al.id ORDER BY min(j.key)"#,
        ids
    )
    .fetch_all(db.read())
    .await?;
    Ok(covers)
}

/// The ids of the tracks of the playlist `id` of `owner` in order, as a JSON array for `json_each`;
/// for a smart playlist, the first 500 tracks of its rules now.
pub(super) async fn track_ids(db: &Db, id: i64, owner: i64, smart: bool) -> Result<String, Error> {
    let ids = if smart {
        smart::collage_tracks(db, id, owner).await?
    } else {
        sqlx::query_scalar!(
            "SELECT track_id FROM playlist_tracks WHERE playlist_id = ? ORDER BY position",
            id
        )
        .fetch_all(db.read())
        .await?
    };
    Ok(serde_json::to_string(&ids).expect("ids serialize"))
}

/// Saves `cover` as the collage of the playlist `id`, unless its cover is no longer the collage
/// or is that one already: then `None`. Else who should hear of the change, and its owner.
pub async fn set_collage(
    db: &Db,
    id: i64,
    cover: Option<&CoverFile>,
) -> Result<Option<(i64, Changed)>, Error> {
    let (reference, hash) = (cover.map(|c| &c.reference), cover.map(|c| &c.hash));
    let row = sqlx::query!(
        r#"UPDATE playlists SET cover_ref = ?1, cover_hash = ?2
           WHERE id = ?3 AND cover_kind = 'collage' AND cover_hash IS NOT ?2
           RETURNING owner_id, shared AS "shared: bool""#,
        reference,
        hash,
        id
    )
    .fetch_optional(db.write())
    .await?;
    Ok(row.map(|r| {
        (
            r.owner_id,
            Changed {
                id,
                shared: r.shared,
            },
        )
    }))
}

/// Checks that `user` may change the playlist `id`, as the writes do: `NotFound` or `NotOwner`.
pub async fn can_change(db: &Db, user: i64, admin: bool, id: i64) -> Result<(), Error> {
    let mut conn = db.read().acquire().await?;
    cover_owned(&mut conn, user, admin, id).await.map(|_| ())
}

pub enum Choice {
    Collage,
    Image(i64),
}

/// Keep the active image and the fields read by all clients in sync.
pub async fn choose(
    db: &Db,
    user: i64,
    admin: bool,
    id: i64,
    choice: Choice,
) -> Result<Changed, Error> {
    let mut tx = db.begin_write().await?;
    let before = cover_owned(&mut tx, user, admin, id).await?;
    match choice {
        Choice::Collage => {
            sqlx::query!(
                "UPDATE playlists SET cover_kind='collage', cover_ref=NULL,
                          cover_hash=NULL, cover_id=NULL WHERE id=?",
                id
            )
            .execute(&mut *tx)
            .await?;
        }
        Choice::Image(image) => {
            let changed = sqlx::query!(
                "UPDATE playlists AS p SET cover_kind=c.source, cover_ref=c.file,
                cover_hash=c.hash, cover_id=c.id FROM playlist_covers AS c
                WHERE c.id=? AND c.playlist_id=p.id AND p.id=?",
                image,
                id
            )
            .execute(&mut *tx)
            .await?;
            if changed.rows_affected() == 0 {
                return Err(Error::NotFound);
            }
        }
    }
    tx.commit().await?;
    Ok(Changed {
        id,
        shared: before.shared,
    })
}

/// The cover file of the playlist `id` as `user` sees it: `NotFound` if the user cannot see the
/// playlist, `None` if it has no cover yet.
pub async fn cover(db: &Db, user: i64, id: i64) -> Result<Option<CoverFile>, Error> {
    let row = sqlx::query!(
        "SELECT cover_ref, cover_hash FROM playlists WHERE id = ? AND (owner_id = ? OR shared = 1)",
        id,
        user
    )
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)?;
    Ok(row
        .cover_ref
        .zip(row.cover_hash)
        .map(|(reference, hash)| CoverFile { reference, hash }))
}

/// The playlists whose cover is the collage.
pub async fn collage_playlists(db: &Db) -> Result<Vec<i64>, Error> {
    Ok(
        sqlx::query_scalar!("SELECT id FROM playlists WHERE cover_kind = 'collage'")
            .fetch_all(db.read())
            .await?,
    )
}

/// The cover files that playlists use, either directly or in their history: the others can go.
pub async fn cover_files(db: &Db) -> Result<Vec<String>, Error> {
    Ok(sqlx::query_scalar!(
        r#"SELECT cover_ref AS "cover_ref!" FROM playlists WHERE cover_ref IS NOT NULL
           UNION SELECT file FROM playlist_covers"#
    )
    .fetch_all(db.read())
    .await?)
}

#[cfg(test)]
mod tests;
