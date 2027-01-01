//! Inspect only known portraits and paths from the walk. The file stamp can
//! avoid decoding an unchanged JPEG. Only a component date can select a winner.
use crate::{
    Scope,
    artists::shared,
    covers, portable,
    progress::Observer,
    scan::{ScanError, blocking},
    sync,
};
use melodico_core::db::Db;
use melodico_media::images;
use sqlx::{SqliteConnection, types::Json};
use std::{io, os::unix::fs::MetadataExt, path::Path};

#[derive(sqlx::FromRow)]
struct Observation {
    album: i64,
    artist: i64,
    path: String,
    stamp: Option<String>,
    hash: Option<String>,
    prior: Option<String>,
    declared_date: Option<String>,
    date: Option<String>,
    expected: Option<String>,
    blocked: bool,
    unassigned: Option<String>,
    withheld: bool,
}

impl Observation {
    fn picture_date(&self, hash: Option<&String>) -> Option<&String> {
        // A date without a checksum can describe the initial image, but an
        // external replacement must not inherit that date on a later scan.
        self.date.as_ref().filter(|_| {
            hash.is_some()
                && match &self.expected {
                    Some(expected) => Some(expected) == hash,
                    None => {
                        self.declared_date != self.date
                            || (self.prior.is_some() && self.hash.as_ref() == hash)
                    }
                }
        })
    }
}

// Only a decodable picture can be served. Even invalid bytes identify
// a distinct competing version for an ignored conflict.
type Inspection = (Option<String>, Option<String>, Option<String>);
fn inspect(
    root: &Path,
    path: &str,
    known: Option<&String>,
    hash: Option<&String>,
) -> io::Result<Inspection> {
    use rustix::fs::{Mode, OFlags, openat};
    let dir = portable::directory(root, Path::new(path))?;
    let flags = OFlags::CLOEXEC | OFlags::PATH | OFlags::NOFOLLOW;
    let file: std::fs::File = match openat(&dir, "artist.jpg", flags, Mode::empty()) {
        Err(rustix::io::Errno::NOENT) => return Ok((None, None, None)),
        result => result?.into(),
    };
    let m = file.metadata()?;
    if !m.is_file() || m.len() > covers::MAX_BYTES {
        return Ok((None, None, None));
    }
    let stamp = format!(
        "{}:{}:{}:{}.{}:{}.{}",
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec()
    );
    if known == Some(&stamp) {
        return Ok((hash.cloned(), Some(stamp), None));
    }
    let bytes = super::read(root, path)?;
    let _permit = images::background_permit();
    let raw = covers::hash(&bytes);
    let hash = images::decode(&bytes).ok().map(|_| raw.clone());
    Ok((hash, Some(stamp), Some(raw)))
}

pub(crate) async fn reconcile(db: &mut SqliteConnection, id: i64) -> sqlx::Result<()> {
    let copies = sqlx::query_as::<_, (String, Option<String>)>(
        "WITH central AS (
            SELECT s.hash,CASE WHEN s.hash=p.photo_hash THEN p.photo_updated END AS updated
              FROM shared_portraits s JOIN artist_profiles p USING(artist_id,uuid)
              WHERE s.artist_id=?1 AND s.hash IS NOT NULL
         )
         SELECT hash,updated FROM central UNION ALL
         SELECT c.photo_hash,c.photo_updated FROM artist_copies c JOIN albums a
            ON a.id=c.album_id AND c.artist_id=a.album_artist_id
         WHERE c.artist_id=?1 AND c.photo_hash IS NOT NULL AND a.track_count>0
           AND NOT EXISTS(SELECT 1 FROM central)",
    )
    .bind(id)
    .fetch_all(&mut *db)
    .await?;
    let chosen =
        super::super::recover::latest(copies.iter().map(|(h, t)| (h.as_str(), t.as_deref())));
    sqlx::query(
        "UPDATE artist_copies SET photo_conflict=? WHERE artist_id=? AND photo_hash IS NOT NULL",
    )
    .bind(chosen.is_err())
    .bind(id)
    .execute(&mut *db)
    .await?;
    if let Ok(hash) = chosen {
        let version = hash.map(|h| format!("local-{h}"));
        // A picture explicitly chosen on this server keeps priority over stale files.
        sqlx::query(
            "UPDATE artists SET image_ref=?1 WHERE id=?2 AND image_ref IS NOT ?1
            AND (image_ref IS NULL OR image_ref LIKE 'local-%')",
        )
        .bind(&version)
        .bind(id)
        .execute(&mut *db)
        .await?;
        let now = jiff::Timestamp::now();
        let stamp = copies
            .iter()
            .filter(|(h, _)| Some(h.as_str()) == hash)
            .filter_map(|(_, date)| date.as_ref())
            .filter_map(|date| date.parse::<jiff::Timestamp>().ok().map(|t| (t, date)))
            .filter(|(timestamp, _)| *timestamp <= now)
            .max()
            .map(|(_, date)| date);
        sqlx::query("UPDATE artist_profiles SET photo_ref=?,photo_hash=?,photo_updated=?
            WHERE artist_id=? AND EXISTS(SELECT 1 FROM artists a WHERE a.id=artist_id AND a.image_ref IS ?)")
            .bind(&version).bind(hash).bind(stamp).bind(id).bind(&version).execute(db).await?;
    }
    Ok(())
}

pub(crate) async fn scan(
    db: &Db,
    root: &Path,
    scope: &Scope,
    seen: Vec<String>,
    observer: &dyn Observer,
) -> Result<(), ScanError> {
    let ids = scope.album_ids(db, |p| p.ends_with("/artist.jpg")).await?;
    shared_photos(db, root, scope, ids.as_deref(), observer).await?;
    let albums = sqlx::query_as::<_, Observation>(
        "SELECT a.id AS album,a.album_artist_id AS artist,f.path,c.stamp,c.photo_hash AS hash,c.photo_updated AS prior,c.declared_date,
          CASE WHEN x.hash IS NULL AND json_extract(d.state,'$.issue') IS NULL AND json_extract(d.state,'$.file.artist.photo.path')='artist.jpg'
          THEN json_extract(d.state,'$.file.artist.photo.updatedAt') END AS date,
          CASE WHEN x.hash IS NULL THEN json_extract(d.state,'$.file.artist.photo.sha256') END AS expected,
          json_extract(d.state,'$.issue') IS 'edition' AS blocked,
          coalesce(x.hash,json_extract(d.state,'$.file.unassignedArtistPhoto')) AS unassigned,
          coalesce(c.photo_conflict AND c.photo_hash IS NULL,0) AS withheld
        FROM albums a JOIN folders f ON a.folder_id=f.id
        LEFT JOIN artist_copies c ON c.album_id=a.id AND c.artist_id=a.album_artist_id
        LEFT JOIN previous_portraits x ON x.album_id=a.id
        LEFT JOIN album_documents d ON d.album_id=a.id
        WHERE a.track_count>0 AND a.album_artist_id IS NOT NULL AND a.id IN (
          SELECT al.id FROM json_each(?1) p CROSS JOIN folders dir ON dir.path=p.value
          CROSS JOIN albums al ON al.folder_id=dir.id
          UNION ALL
          SELECT album_id FROM artist_copies WHERE ?2 IS NULL
            AND (stamp IS NOT NULL OR photo_hash IS NOT NULL OR photo_conflict)
          UNION ALL SELECT album_id FROM previous_portraits WHERE ?2 IS NULL
          UNION ALL SELECT value FROM json_each(?2) s
            WHERE EXISTS (SELECT 1 FROM artist_copies c WHERE c.album_id=s.value
              AND (c.stamp IS NOT NULL OR c.photo_hash IS NOT NULL OR c.photo_conflict))
               OR EXISTS (SELECT 1 FROM previous_portraits x WHERE x.album_id=s.value)
        ) AND (?2 IS NULL OR a.id IN (SELECT value FROM json_each(?2)))",
    )
    .bind(Json(seen))
    .bind(ids)
    .fetch_all(db.read())
    .await?;
    for album in albums {
        if observer.cancelled() {
            break;
        }
        let _guard = sync::lock(album.album).await;
        let dir = root.to_owned();
        let (album, result) = blocking(move || {
            let result = if album.blocked {
                Ok((None, None, None))
            } else {
                inspect(&dir, &album.path, album.stamp.as_ref(), album.hash.as_ref())
            };
            (album, result)
        })
        .await?;
        let Ok((hash, stamp, _)) = result else {
            continue;
        };
        let withheld = hash.is_some() && hash == album.unassigned && hash != album.expected;
        let (hash, stamp) = if withheld {
            (None, None)
        } else {
            (hash, stamp)
        };
        let date = album.picture_date(hash.as_ref());
        if album.withheld == withheld
            && album.stamp == stamp
            && album.hash == hash
            && album.prior.as_ref() == date
            && album.date == album.declared_date
        {
            continue;
        }
        let mut tx = db.begin_write().await?;
        let changed = sqlx::query(
            "INSERT INTO artist_copies(album_id,artist_id,photo_hash,photo_updated,stamp,declared_date,photo_conflict)
            SELECT id,album_artist_id,?3,?4,?5,?6,?7 FROM albums WHERE id=?1 AND album_artist_id=?2
            ON CONFLICT(album_id) DO UPDATE SET
              profile=iif(artist_id=?2,profile,NULL),profile_conflict=iif(artist_id=?2,profile_conflict,0),
              managed=iif(artist_id=?2,managed,NULL),artist_id=?2,photo_hash=?3,photo_updated=?4,
              stamp=?5,declared_date=?6,photo_conflict=?7
            WHERE artist_id IS NOT ?2 OR photo_hash IS NOT ?3
              OR photo_updated IS NOT ?4 OR stamp IS NOT ?5 OR declared_date IS NOT ?6 OR photo_conflict<>?7",
        )
        .bind(album.album)
        .bind(album.artist)
        .bind(&hash)
        .bind(date)
        .bind(stamp)
        .bind(&album.date)
        .bind(withheld)
        .execute(&mut *tx)
        .await?;
        if changed.rows_affected() > 0 {
            super::super::recover::invalidate(&mut tx, album.artist).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Shared {
    artist_id: i64,
    uuid: String,
    hash: Option<String>,
    stamp: Option<String>,
}

/// The walk ignores hidden directories. Join only the UUIDs on disk and prior
/// observations, so a library without portable portraits needs no album probes.
async fn shared_photos(
    db: &Db,
    root: &Path,
    scope: &Scope,
    albums: Option<&str>,
    observer: &dyn Observer,
) -> Result<(), ScanError> {
    let all = scope.contains(".melodico/artists");
    let uuids = if all {
        let dir = root.to_owned();
        blocking(move || shared::directories(&dir))
            .await?
            .unwrap_or_default()
    } else if let Scope::Partial(paths) = scope {
        // A removed directory no longer appears in the listing. Resolve
        // watcher paths against catalog UUIDs, never as filesystem input.
        paths
            .iter()
            .filter_map(|path| {
                let item = path.strip_prefix(".melodico/artists/")?;
                Some(item.strip_suffix("/artist.jpg").unwrap_or(item).to_owned())
            })
            .collect()
    } else {
        Vec::new()
    };
    let artists = sqlx::query_as::<_, Shared>(
        "SELECT p.artist_id,p.uuid,s.hash,s.stamp
         FROM artist_profiles p LEFT JOIN shared_portraits s USING(artist_id,uuid)
         WHERE p.artist_id IN (
            SELECT p.artist_id FROM json_each(?1) u CROSS JOIN artist_profiles p ON p.uuid=u.value
            UNION ALL SELECT artist_id FROM shared_portraits WHERE ?3
            UNION ALL SELECT a.album_artist_id FROM json_each(?2) j CROSS JOIN albums a ON a.id=j.value
         ) AND EXISTS(SELECT 1 FROM albums WHERE album_artist_id=p.artist_id AND track_count>0)",
    )
    .bind(Json(uuids))
    .bind(albums)
    .bind(all)
    .fetch_all(db.read())
    .await?;
    for photo in artists {
        if observer.cancelled() {
            break;
        }
        let _guard = shared::lock(photo.artist_id).await;
        let root = root.to_owned();
        let (photo, inspected) = blocking(move || {
            let path = shared::folder(&photo.uuid);
            let result = inspect(&root, &path, photo.stamp.as_ref(), photo.hash.as_ref());
            (photo, result)
        })
        .await?;
        let (hash, stamp, raw) = match inspected {
            Ok(found) => found,
            Err(e) if e.kind() == io::ErrorKind::NotFound => (None, None, None),
            Err(_) => continue,
        };
        if photo.stamp == stamp && photo.hash == hash {
            continue;
        }
        let mut tx = db.begin_write().await?;
        sqlx::query(
            "INSERT INTO shared_portraits(artist_id,uuid,hash,stamp,observed)
             SELECT artist_id,uuid,?3,?4,?5 FROM artist_profiles WHERE artist_id=?1 AND uuid=?2
             ON CONFLICT(artist_id) DO UPDATE SET hash=?3,stamp=?4,observed=?5,
               managed=CASE WHEN managed=?3 OR ?3 IS NULL THEN managed END WHERE uuid=?2",
        )
        .bind(photo.artist_id)
        .bind(&photo.uuid)
        .bind(&hash)
        .bind(stamp)
        .bind(raw)
        .execute(&mut *tx)
        .await?;
        if let Some(hash) = &hash {
            // Identical bytes retire the outstanding change. A repair by
            // another writer does not give us ownership of its file.
            sqlx::query(
                "UPDATE shared_portraits SET pending=0,conflict=0,failure=NULL,managed=iif(conflict,NULL,managed)
                 WHERE artist_id=?1 AND uuid=?2 AND (pending OR conflict)
                   AND EXISTS(SELECT 1 FROM artist_profiles p JOIN artists r ON r.id=p.artist_id
                              WHERE p.artist_id=?1 AND p.photo_hash=?3 AND p.photo_ref=r.image_ref)",
            )
            .bind(photo.artist_id)
            .bind(&photo.uuid)
            .bind(hash)
            .execute(&mut *tx)
            .await?;
        }
        if photo.hash != hash {
            super::super::recover::invalidate(&mut tx, photo.artist_id).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}
