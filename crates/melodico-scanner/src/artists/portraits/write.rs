//! One target per main artist. A matching file is a usable source, but only
//! publication by this server grants permission to replace it later.
use crate::{
    artists::shared::{self, ResultFile},
    covers, portable, publish, sync,
};
use melodico_core::{config::media::Reason, db::Db, settings::storage::Category};
use std::{io, path::Path};

#[derive(sqlx::FromRow)]
struct Choice {
    id: i64,
    uuid: String,
    reference: String,
    hash: Option<String>,
    managed: Option<String>,
    conflict: bool,
    pending: bool,
    disputed: bool,
    #[sqlx(default)]
    observed: Option<String>,
}

impl Choice {
    async fn load(db: &Db, id: i64) -> sqlx::Result<Option<Self>> {
        sqlx::query_as(
            "SELECT r.id,p.uuid,r.image_ref AS reference,
              CASE WHEN r.image_ref LIKE 'local-%' THEN substr(r.image_ref,7)
                   WHEN p.photo_ref=r.image_ref THEN p.photo_hash END AS hash,
              s.managed,coalesce(s.conflict,0) AS conflict,coalesce(s.pending,0) AS pending,
              (r.image_ref LIKE 'local-%' AND EXISTS(
                 SELECT 1 FROM artist_copies c JOIN albums a ON a.id=c.album_id
                 AND a.album_artist_id=c.artist_id WHERE c.artist_id=r.id AND c.photo_conflict AND a.track_count>0)) disputed
             FROM artists r JOIN artist_profiles p ON r.id=p.artist_id
             LEFT JOIN shared_portraits s USING(artist_id,uuid)
             WHERE r.id=? AND r.image_ref IS NOT NULL AND EXISTS(
               SELECT 1 FROM albums WHERE album_artist_id=r.id AND track_count>0)",
        )
        .bind(id)
        .fetch_optional(db.read())
        .await
    }

    fn source(&self, root: &Path, data: &Path, folders: &[String]) -> Option<Vec<u8>> {
        if !self.reference.is_empty()
            && self.reference.bytes().all(|b| b.is_ascii_digit())
            && let Ok(bytes) = covers::read(
                Some(data),
                data,
                "folder",
                &format!("deezer/artists/{}.jpg", self.reference),
            )
            && !bytes.is_empty()
            && self
                .hash
                .as_ref()
                .is_none_or(|hash| covers::hash(&bytes) == *hash)
        {
            return Some(bytes);
        }
        super::local(root, folders, self.hash.as_deref()?).ok()
    }

    fn publish(
        &mut self,
        root: &Path,
        data: &Path,
        folders: &[String],
        preview: bool,
    ) -> io::Result<ResultFile> {
        let path = shared::folder(&self.uuid);
        let folder = Path::new(&path);
        let current = match portable::directory(root, folder) {
            Ok(dir) => publish::existing(&dir, "artist.jpg", covers::MAX_BYTES)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        self.observed.clone_from(&current);
        if current.is_some() && current == self.hash {
            return Ok(ResultFile::Matching);
        }
        // A recheck may acknowledge matching contents, never authorize
        // another replacement after the administrator saw a conflict.
        if self.conflict && self.hash.is_some() {
            return Ok(ResultFile::Conflict);
        }
        let Some(bytes) = self.source(root, data, folders) else {
            return Ok(ResultFile::Missing);
        };
        // Older selections predate the catalog's portrait hash.
        self.hash.get_or_insert_with(|| covers::hash(&bytes));
        if current == self.hash {
            return Ok(ResultFile::Matching);
        }
        if self.conflict || current != self.managed {
            return Ok(ResultFile::Conflict);
        }
        if preview {
            shared::writable(root, &self.uuid)?;
            return Ok(ResultFile::Available(bytes.len()));
        }
        shared::ensure(root, &self.uuid)?;
        publish::write(
            root,
            folder,
            publish::Target::Portrait,
            &bytes,
            self.managed.as_deref(),
        )?;
        Ok(ResultFile::Written)
    }

    async fn record(&self, db: &Db, result: &ResultFile) -> sqlx::Result<()> {
        let mut tx = db.begin_write().await?;
        let current = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM artist_profiles p JOIN artists r ON p.artist_id=r.id
                WHERE p.artist_id=?1 AND p.uuid=?2 AND r.image_ref=?3
                  AND (p.photo_ref IS NOT ?3 OR p.photo_hash IS NULL OR p.photo_hash=?4))",
        )
        .bind(self.id)
        .bind(&self.uuid)
        .bind(&self.reference)
        .bind(&self.hash)
        .fetch_one(&mut *tx)
        .await?;
        let saved = matches!(result, ResultFile::Written | ResultFile::Matching);
        if saved {
            // Remember a successful exchange even if another selection was
            // queued during I/O. Only retire the version we actually checked.
            let managed = matches!(result, ResultFile::Written)
                || (!self.conflict && self.managed == self.hash);
            sqlx::query(
                "INSERT INTO shared_portraits(artist_id,uuid,hash,managed)
                 SELECT artist_id,uuid,?3,?4 FROM artist_profiles WHERE artist_id=?1 AND uuid=?2
                 ON CONFLICT(artist_id) DO UPDATE SET hash=?3,managed=?4,stamp=NULL WHERE uuid=?2",
            )
            .bind(self.id)
            .bind(&self.uuid)
            .bind(&self.hash)
            .bind(if managed { self.hash.as_ref() } else { None })
            .execute(&mut *tx)
            .await?;
            if current {
                sqlx::query(
                    "UPDATE artist_profiles SET photo_ref=?,photo_hash=?,bound=1 WHERE artist_id=?",
                )
                .bind(&self.reference)
                .bind(&self.hash)
                .bind(self.id)
                .execute(&mut *tx)
                .await?;
                super::scan::reconcile(&mut tx, self.id).await?;
            }
        }
        if current {
            // Pin the bytes of a legacy archive on the first attempt so a
            // retry cannot silently switch to a different source.
            if !saved && self.hash.is_some() {
                sqlx::query(
                    "UPDATE artist_profiles SET photo_ref=?1,photo_hash=?2,photo_updated=NULL
                    WHERE artist_id=?3 AND (photo_ref IS NOT ?1 OR photo_hash IS NULL)",
                )
                .bind(&self.reference)
                .bind(&self.hash)
                .bind(self.id)
                .execute(&mut *tx)
                .await?;
            }
            let conflict = matches!(result, ResultFile::Conflict) || (self.conflict && !saved);
            let failure = match result {
                ResultFile::Failed(reason) => Some(*reason),
                ResultFile::Missing if self.pending => Some(Reason::Missing),
                _ => None,
            };
            sqlx::query(
                "INSERT INTO shared_portraits(artist_id,uuid,pending,conflict,failure,observed)
                 VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(artist_id) DO UPDATE
                 SET pending=?3,conflict=?4,failure=?5,observed=?6 WHERE uuid=?2",
            )
            .bind(self.id)
            .bind(&self.uuid)
            .bind(failure.is_some() && !conflict)
            .bind(conflict)
            .bind(failure.map(|reason| serde_json::json!(reason).to_string()))
            .bind(&self.observed)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await
    }
}

fn failure(error: &io::Error) -> ResultFile {
    if matches!(
        error.kind(),
        io::ErrorKind::AlreadyExists | io::ErrorKind::NotADirectory
    ) || error.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error())
    {
        ResultFile::Conflict
    } else {
        ResultFile::Failed(sync::reason(error))
    }
}

pub(crate) async fn publish_shared(
    db: &Db,
    root: &Path,
    data: &Path,
    id: i64,
    preview: bool,
) -> sqlx::Result<ResultFile> {
    let _guard = shared::lock(id).await;
    publish_locked(db, root, data, id, preview, false).await
}

async fn publish_locked(
    db: &Db,
    root: &Path,
    data: &Path,
    id: i64,
    preview: bool,
    queued_only: bool,
) -> sqlx::Result<ResultFile> {
    let permit = if preview {
        None
    } else {
        let Some(permit) = Category::ArtistPhotos.album_permit(db).await? else {
            return Ok(ResultFile::Missing);
        };
        Some(permit)
    };
    let Some(mut choice) = Choice::load(db, id).await? else {
        return Ok(ResultFile::Missing);
    };
    if choice.disputed {
        return Ok(ResultFile::Conflict);
    }
    if queued_only && !choice.pending && !choice.conflict {
        return Ok(ResultFile::Missing);
    }
    let folders = if let Some(hash) = &choice.hash {
        super::locations(db, id, hash).await?
    } else {
        Vec::new()
    };
    let (root, data) = (root.to_owned(), data.to_owned());
    let (choice, result, _permit) = tokio::task::spawn_blocking(move || {
        let result = choice
            .publish(&root, &data, &folders, preview)
            .unwrap_or_else(|e| failure(&e));
        (choice, result, permit)
    })
    .await
    .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    if !preview && (choice.pending || !matches!(result, ResultFile::Missing)) {
        choice.record(db, &result).await?;
    }
    Ok(result)
}

pub(crate) async fn propagate_shared(
    db: &Db,
    root: &Path,
    data: &Path,
    artist: Option<i64>,
    cancelled: &impl Fn() -> bool,
) -> sqlx::Result<()> {
    let ids = sqlx::query_scalar::<_, i64>(
        "SELECT artist_id FROM shared_portraits WHERE (pending OR conflict) AND (?1 IS NULL OR artist_id=?1)",
    )
    .bind(artist)
    .fetch_all(db.read())
    .await?;
    for id in ids {
        if cancelled() {
            break;
        }
        if !shared::mounted(db, root, id).await? {
            continue;
        }
        let _guard = shared::lock(id).await;
        publish_locked(db, root, data, id, false, true).await?;
    }
    Ok(())
}
