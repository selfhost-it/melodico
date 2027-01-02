//! Inspect pinned directories without write probes. Publication always checks again.
use super::{Finding, Item, Part};
use crate::{artists::portraits, covers, lyrics, portable, publish, sync};
use melodico_core::{collection, db::Db, library::lyrics::RECORDINGS};
use rustix::fs::{Access, AtFlags, StatVfsMountFlags, accessat, fstatvfs};
use std::path::{Path, PathBuf};

pub(super) struct Source {
    pub directory: PathBuf,
    pub(super) filename: String,
    pub bytes: Vec<u8>,
    pub(super) limit: u64,
    pub audio: Option<PathBuf>,
    pub lines: Vec<lyrics::Line>,
}

impl Source {
    pub fn check(&self, root: &Path, book: bool) -> Finding {
        let Ok(dir) = portable::directory(root, &self.directory) else {
            return Finding::Denied(self.bytes.len());
        };
        let reference = if book {
            crate::book_sync::write::check_reference
        } else {
            covers::portable::check_reference
        };
        if self.filename == "cover.jpg"
            && let Err(error) = reference(&dir)
        {
            return if error.kind() == std::io::ErrorKind::AlreadyExists {
                Finding::Conflict
            } else {
                Finding::Denied(self.bytes.len())
            };
        }
        if let Some(audio) = &self.audio
            && let Some(local) = lyrics::sidecar(root, audio)
        {
            return if local.revision.split_once(':').is_some_and(|(ext, h)| {
                audio.with_extension(ext).file_name() == Some(self.filename.as_ref())
                    && h == covers::hash(&self.bytes)
            }) {
                Finding::Matching
            } else {
                Finding::Conflict
            };
        }
        match publish::existing(&dir, &self.filename, self.limit) {
            Ok(Some(h)) if h == covers::hash(&self.bytes) => Finding::Matching,
            Ok(Some(_)) => Finding::Conflict,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::AlreadyExists) => Finding::Conflict,
            Err(_) => Finding::Denied(0),
            Ok(None)
                if accessat(
                    &dir,
                    ".",
                    Access::WRITE_OK | Access::EXEC_OK,
                    AtFlags::EACCESS,
                )
                .is_ok()
                    && fstatvfs(&dir)
                        .is_ok_and(|s| !s.f_flag.contains(StatVfsMountFlags::RDONLY)) =>
            {
                Finding::Available(self.bytes.len())
            }
            Ok(None) => Finding::Denied(self.bytes.len()),
        }
    }
}

pub(super) fn artwork(data: &Path, part: Part, reference: &str) -> std::io::Result<Vec<u8>> {
    if reference.is_empty() || !reference.bytes().all(|b| b.is_ascii_digit()) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let folder = if part == Part::Portrait {
        "artists"
    } else {
        "covers"
    };
    covers::read(
        Some(data),
        data,
        "folder",
        &format!("deezer/{folder}/{reference}.jpg"),
    )
}

async fn image(
    db: &Db,
    root: Option<&Path>,
    data: &Path,
    item: Item,
    directory: PathBuf,
) -> sqlx::Result<Result<Source, Finding>> {
    let (reference, hash, issue, pending) = sqlx::query_as::<_,(String, Option<String>,bool,bool)>(
        "SELECT CASE WHEN ?1 THEN r.image_ref ELSE json_extract(a.override_values,'$.cover_ref') END,
                CASE WHEN NOT ?1 THEN json_extract(a.override_values,'$.cover_hash')
                     WHEN r.image_ref LIKE 'local-%' THEN substr(r.image_ref,7)
                     ELSE (SELECT photo_hash FROM artist_profiles WHERE artist_id=r.id AND photo_ref=r.image_ref) END,
                json_extract(d.state,'$.issue') IS 'edition' OR
                    (NOT ?1 AND coalesce(json_extract(d.state,'$.cover.conflict'),0)),
                CASE WHEN ?1 THEN EXISTS(SELECT 1 FROM artist_updates WHERE album_id=a.id AND portrait)
                     ELSE coalesce(json_extract(d.state,'$.cover.pending'),0) END
          FROM albums a LEFT JOIN artists r ON r.id=a.album_artist_id
          LEFT JOIN album_documents d ON d.album_id=a.id
          WHERE a.id=?2 AND a.track_count>0 AND ((?1 AND r.id=?3 AND r.image_ref IS NOT NULL)
             OR (NOT ?1 AND json_extract(a.override_values,'$.cover_source')='deezer'))",
    ).bind(item.part == Part::Portrait).bind(item.album).bind(item.id).fetch_one(db.read()).await?;
    if issue {
        return Ok(Err(Finding::Conflict));
    }
    if pending {
        return Ok(Err(Finding::Pending));
    }
    let local = if item.part == Part::Portrait
        && let Some(hash) = reference.strip_prefix("local-")
    {
        let Some(root) = root else {
            return Ok(Err(Finding::Missing));
        };
        Some((
            root.to_owned(),
            portraits::locations(db, item.id, hash).await?,
            hash.to_owned(),
        ))
    } else {
        None
    };
    let data = data.to_owned();
    blocking(move || {
        let photo = if let Some((root, folders, hash)) = local {
            portraits::local(&root, &folders, &hash)
        } else {
            artwork(&data, item.part, &reference)
        };
        let Ok(bytes) = photo else {
            return Err(Finding::Missing);
        };
        if bytes.is_empty() || hash.is_some_and(|h| h != covers::hash(&bytes)) {
            return Err(Finding::Missing);
        }
        Ok(Source {
            directory,
            filename: if item.part == Part::Cover {
                "cover.jpg"
            } else {
                "artist.jpg"
            }
            .into(),
            bytes,
            limit: covers::MAX_BYTES,
            audio: None,
            lines: Vec::new(),
        })
    })
    .await
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> sqlx::Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))
}

async fn text(db: &Db, item: Item) -> sqlx::Result<Result<Source, Finding>> {
    static TEXT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        format!(
            "{RECORDINGS}
         SELECT t.path, l.body, l.pending, l.issue IS NOT NULL AND l.issue<>'lyrics_pending'
            OR s.disputed OR EXISTS (SELECT 1 FROM lyrics_ambiguous a WHERE a.id=t.id)
            OR (abs(t.duration_ms-coalesce(l.duration_ms,t.duration_ms))>1000
                AND json_extract(l.body,'$[0].start') IS NOT NULL)
         FROM selected s JOIN tracks t ON t.id=s.id JOIN track_lyrics l ON l.track_id=t.id
         WHERE t.album_id=? AND t.fingerprint=l.fingerprint
            AND l.body IS NOT NULL AND l.retry_at IS NULL"
        )
    });
    let (path, body, pending, conflict) =
        sqlx::query_as::<_, (String, String, bool, bool)>(TEXT.as_str())
            .bind(item.id)
            .bind(item.id)
            .bind(1)
            .bind(item.album)
            .fetch_one(db.read())
            .await?;
    if conflict {
        return Ok(Err(Finding::Conflict));
    }
    if pending {
        return Ok(Err(Finding::Pending));
    }
    let Ok(lines) = serde_json::from_str::<Vec<lyrics::Line>>(&body) else {
        return Ok(Err(Finding::Missing));
    };
    let Ok((extension, bytes)) = lyrics::encode(&lines) else {
        return Ok(Err(Finding::Missing));
    };
    let audio = PathBuf::from(path);
    let Some(directory) = audio.parent() else {
        return Ok(Err(Finding::Missing));
    };
    let Some(filename) = audio
        .with_extension(extension)
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_owned)
    else {
        return Ok(Err(Finding::Missing));
    };
    Ok(Ok(Source {
        directory: directory.to_owned(),
        filename,
        bytes,
        limit: 256 * 1024,
        audio: Some(audio),
        lines,
    }))
}

pub(super) async fn source(
    db: &Db,
    root: Option<&Path>,
    data: &Path,
    item: Item,
) -> sqlx::Result<Result<Source, Finding>> {
    let source = match item.part {
        Part::ArtistProfile | Part::ArtistPhoto => return Ok(Err(Finding::Missing)),
        Part::BookCover | Part::BookMetadata => {
            return super::books::source(db, data, item, false).await;
        }
        Part::Metadata => {
            let directory = sync::folder(db, item.album).await?;
            let state = portable::current(db.read().acquire().await?.as_mut(), item.album).await?;
            if !state.conflicts.is_empty() || state.issue.is_some() || state.keep_database {
                return Ok(Err(Finding::Conflict));
            }
            if state.pending {
                return Ok(Err(Finding::Pending));
            }
            let Ok(bytes) = collection::encode_album(&state.visible) else {
                return Ok(Err(Finding::Conflict));
            };
            Source {
                directory,
                filename: collection::FILE_NAME.into(),
                bytes,
                limit: collection::MAX_BYTES as u64,
                audio: None,
                lines: Vec::new(),
            }
        }
        Part::Lyrics => return text(db, item).await,
        Part::Cover | Part::Portrait => {
            let directory = sync::folder(db, item.album).await?;
            return image(db, root, data, item, directory).await;
        }
    };
    Ok(Ok(source))
}

pub(super) async fn check(db: &Db, root: &Path, data: &Path, item: Item) -> sqlx::Result<Finding> {
    if matches!(item.part, Part::ArtistProfile | Part::ArtistPhoto) {
        use crate::artists::shared::ResultFile;
        return Ok(match shared(db, root, data, item, true).await? {
            ResultFile::Available(n) => Finding::Available(n),
            ResultFile::Matching | ResultFile::Written => Finding::Matching,
            ResultFile::Conflict => Finding::Conflict,
            ResultFile::Missing => Finding::Missing,
            ResultFile::Failed(_) => Finding::Denied(0),
        });
    }
    let source = match source(db, Some(root), data, item).await? {
        Ok(source) => source,
        Err(finding) => return Ok(finding),
    };
    let root = root.to_owned();
    blocking(move || source.check(&root, item.part.is_book())).await
}

pub(super) async fn recordings(db: &Db, item: Item) -> sqlx::Result<Vec<(String, String)>> {
    if item.part.is_book() {
        return sqlx::query_as("SELECT path,fingerprint FROM audiobook_files WHERE book_id=?")
            .bind(item.id)
            .fetch_all(db.read())
            .await;
    }
    sqlx::query_as::<_, (String, String)>(
        "SELECT path,fingerprint FROM tracks WHERE album_id=? AND missing_since IS NULL
          AND (? IS NULL OR id=?) ORDER BY path",
    )
    .bind(item.album)
    .bind((item.part == Part::Lyrics).then_some(item.id))
    .bind(item.id)
    .fetch_all(db.read())
    .await
}

/// The scanner can index a linked recording. Publication needs a regular file
/// beneath the configured root. Check that access before presenting the estimate,
/// leaving audio sampling to the final identity check at publication.
pub(super) async fn estimate(
    db: &Db,
    root: &Path,
    data: &Path,
    item: Item,
    planned_cover: bool,
) -> sqlx::Result<Finding> {
    let finding = if planned_cover && item.part == Part::BookMetadata {
        let source = match super::books::source(db, data, item, true).await? {
            Ok(source) => source,
            Err(finding) => return Ok(finding),
        };
        let root = root.to_owned();
        blocking(move || source.check(&root, item.part.is_book())).await?
    } else {
        check(db, root, data, item).await?
    };
    let Finding::Available(size) = finding else {
        return Ok(finding);
    };
    let files = recordings(db, item).await?;
    let root = root.to_owned();
    blocking(move || {
        if files.is_empty()
            || files
                .iter()
                .any(|(path, _)| lyrics::open_audio(&root, Path::new(path)).is_err())
        {
            Finding::Denied(size)
        } else {
            finding
        }
    })
    .await
}

pub(super) async fn shared(
    db: &Db,
    root: &Path,
    data: &Path,
    item: Item,
    preview: bool,
) -> sqlx::Result<crate::artists::shared::ResultFile> {
    if item.part == Part::ArtistPhoto {
        portraits::publish_shared(db, root, data, item.id, preview).await
    } else {
        use crate::artists::shared::Action;
        crate::artists::shared::publish(
            db,
            root,
            item.id,
            if preview {
                Action::Preview
            } else {
                Action::Transfer
            },
        )
        .await
    }
}
