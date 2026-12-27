//! The covers of a scan: those of the albums whose tracks changed, and of the albums in its scope
//! whose folder image changed (added, removed, renamed or rewritten) or that have no cover chosen
//! yet, as after a scan by a version without covers.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::OnceLock;

use melodico_core::db::Db;
use melodico_media::images;
use rayon::prelude::*;
use rayon::{ThreadPool, ThreadPoolBuilder};
use sqlx::SqliteConnection;

use super::{Cover, choose, folder_image, image_rank};
use crate::folders;
use crate::progress::Observer;
use crate::scan::{ScanError, blocking, blocking_in};
use crate::scope::Scope;
use crate::write::dir_of;

/// Albums whose cover is chosen between two checks of the observer.
const CHUNK: usize = 64;

struct Album {
    id: i64,
    dir: String,
    /// The [`stamp`] of the folder image when the cover was last chosen; none if never.
    stamp: Option<String>,
}

/// A removed image reaches the watcher as a possible deleted folder. Check the exact parent
/// album too, without extending the walk or selecting other albums below that parent.
/// Retrying a cancelled disc scan needs the same check even when no track changes again.
fn cover_parent(path: &str) -> Option<&str> {
    let name = folders::name(path);
    (image_rank(name).is_some() || folders::disc(name).is_some()).then(|| dir_of(path))
}

/// IN selects each album once even when the folder and touched IDs overlap.
async fn select_albums(
    db: &Db,
    scope: &Scope,
    touched: &BTreeSet<i64>,
) -> sqlx::Result<Vec<Album>> {
    let (Scope::Partial(paths), Some(folders)) = (scope, scope.folders_json()) else {
        return sqlx::query_as!(
            Album,
            r#"SELECT a.id AS "id!", f.path AS dir,
                  json_extract(a.file_values, '$.cover_stamp') AS "stamp?: String"
           FROM albums a JOIN folders f ON f.id = a.folder_id"#
        )
        .fetch_all(db.read())
        .await;
    };
    let parents: Vec<_> = paths.iter().filter_map(|path| cover_parent(path)).collect();
    let parents = serde_json::to_string(&parents).expect("folder names serialize");
    let ids = serde_json::to_string(touched).expect("album IDs serialize");
    sqlx::query_as!(
        Album,
        r#"SELECT a.id AS "id!", f.path AS dir,
                  json_extract(a.file_values, '$.cover_stamp') AS "stamp?: String"
           FROM albums a JOIN folders f ON f.id = a.folder_id
           WHERE a.id IN (
               SELECT al.id FROM json_each(?) AS d CROSS JOIN folders AS dir
               CROSS JOIN albums AS al ON al.folder_id = dir.id
               WHERE dir.path = d.value OR (dir.path >= d.value || '/' AND dir.path < d.value || '0')
               UNION ALL
               SELECT owner.id FROM json_each(?) AS p
               CROSS JOIN folders AS parent ON parent.path = p.value
               CROSS JOIN albums AS owner ON owner.folder_id = parent.id
               UNION ALL SELECT value FROM json_each(?)
           )"#,
        folders,
        parents,
        ids
    )
    .fetch_all(db.read())
    .await
}

/// Chooses again the cover of the albums in `touched` and of those in `scope` whose folder image
/// changed since the last choice, and saves it where it differs. Once `observer` cancels it stops
/// between chunks of albums: those left lose their stamp, so the next scan chooses their cover, and
/// so do the albums with a file that could not be read. False if it stopped.
pub async fn update(
    db: &Db,
    root: &Path,
    scope: &Scope,
    touched: &BTreeSet<i64>,
    observer: &dyn Observer,
) -> Result<bool, ScanError> {
    let albums = select_albums(db, scope, touched).await?;
    let root = root.to_path_buf();
    let touched = touched.clone();
    // (album, the stamp of its folder image now)
    let changed: Vec<(Album, String)> = blocking({
        let root = root.clone();
        move || {
            albums
                .into_par_iter()
                .filter_map(|album| {
                    let now = stamp(&root.join(&album.dir));
                    let same = album.stamp.as_deref() == Some(now.as_str());
                    (!same || touched.contains(&album.id)).then_some((album, now))
                })
                .collect()
        }
    })
    .await?;
    let mut work = Vec::with_capacity(changed.len());
    for (album, now) in changed {
        let first = sqlx::query_scalar!(
            "SELECT path FROM tracks
               WHERE album_id = ? AND missing_since IS NULL
               ORDER BY disc_no, track_no, path LIMIT 1",
            album.id
        )
        .fetch_optional(db.read())
        .await?;
        work.push((album, now, first));
    }
    // (album, the stamp to save: none to choose again, its cover: none to leave it as it is)
    let mut chosen: Vec<(Album, Option<String>, Option<Cover>)> = Vec::with_capacity(work.len());
    let mut left = Vec::new();
    let mut work = work.into_iter();
    loop {
        let chunk: Vec<_> = work.by_ref().take(CHUNK).collect();
        if chunk.is_empty() {
            break;
        }
        if observer.cancelled() {
            left = chunk
                .into_iter()
                .chain(work)
                .map(|(album, ..)| album.id)
                .collect();
            break;
        }
        let root = root.clone();
        let done: Vec<_> = blocking_in(cover_pool(), move || {
            chunk
                .into_par_iter()
                .map(|(album, now, first)| {
                    let (cover, unread) = choose(&root, &album.dir, first.as_deref());
                    let keep = unread && cover == Cover::NONE;
                    (album, (!unread).then_some(now), (!keep).then_some(cover))
                })
                .collect()
        })
        .await?;
        chosen.extend(done);
    }
    let mut tx = db.begin_write().await?;
    for (album, now, cover) in &chosen {
        if let Some(cover) = cover {
            save(&mut tx, album.id, cover).await?;
        }
        if album.stamp != *now {
            save_stamp(&mut tx, album.id, now.as_deref()).await?;
        }
    }
    for id in &left {
        save_stamp(&mut tx, *id, None).await?;
    }
    tx.commit().await?;
    Ok(left.is_empty())
}

/// The threads that choose covers: as many as the images a scan decodes at once, so no thread holds
/// the bytes of an image while it waits for its turn to decode it.
fn cover_pool() -> &'static ThreadPool {
    static POOL: OnceLock<ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        ThreadPoolBuilder::new()
            .num_threads(images::BACKGROUND_DECODES)
            .thread_name(|n| format!("cover-{n}"))
            .build()
            .expect("the cover threads start")
    })
}

/// Saves the stamp of the folder image of the album `id`; none makes the next scan choose again.
async fn save_stamp(db: &mut SqliteConnection, id: i64, stamp: Option<&str>) -> sqlx::Result<()> {
    sqlx::query!(
        // The text of the query is that of its entry in `.sqlx`: keep its spaces.
        "UPDATE albums SET file_values = json_set(file_values, '$.cover_stamp', ?)
                 WHERE id = ?",
        stamp,
        id
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// What changes with the folder image of `dir`: its name, size, and times of change to the
/// nanosecond; `none` without one, or when `dir` cannot be read. An image rewritten in place changes
/// its own times, not those of its folder.
fn stamp(dir: &Path) -> String {
    let Ok(Some(name)) = folder_image(dir) else {
        return "none".to_owned();
    };
    let times = fs::metadata(dir.join(&name)).map_or_else(
        |e| e.to_string(),
        |m| {
            format!(
                "{} {}.{} {}.{}",
                m.len(),
                m.mtime(),
                m.mtime_nsec(),
                m.ctime(),
                m.ctime_nsec()
            )
        },
    );
    format!("{name} {times}")
}

/// Saves `cover` as the cover the files give the album `id` (`file_values`), and in the columns
/// unless the album has a cover of its own in `override_values` (a Deezer import). Writes nothing
/// when the files give the same cover as before.
async fn save(db: &mut SqliteConnection, id: i64, cover: &Cover) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE albums SET
            file_values = json_set(file_values, '$.cover_source', ?2, '$.cover_ref', ?3,
                                   '$.cover_hash', ?4, '$.dominant_color', ?5),
            cover_source = coalesce(json_extract(override_values, '$.cover_source'), ?2),
            cover_ref = CASE WHEN json_extract(override_values, '$.cover_source') IS NULL
                             THEN ?3 ELSE json_extract(override_values, '$.cover_ref') END,
            cover_hash = CASE WHEN json_extract(override_values, '$.cover_source') IS NULL
                              THEN ?4 ELSE json_extract(override_values, '$.cover_hash') END,
            dominant_color = CASE WHEN json_extract(override_values, '$.cover_source') IS NULL
                                  THEN ?5 ELSE json_extract(override_values, '$.dominant_color') END,
            updated_at = unixepoch()
         WHERE id = ?1
           AND (json_extract(file_values, '$.cover_source') IS NOT ?2
                OR json_extract(file_values, '$.cover_ref') IS NOT ?3
                OR json_extract(file_values, '$.cover_hash') IS NOT ?4
                OR json_extract(file_values, '$.dominant_color') IS NOT ?5)",
        id,
        cover.source,
        cover.reference,
        cover.hash,
        cover.color
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
