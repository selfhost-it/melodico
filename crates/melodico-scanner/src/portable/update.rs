//! Import after all audio batches have committed, once per whole album. Never scan
//! documents before the guard has accepted the walk.

use melodico_core::settings::storage::{Category, Destination};
use melodico_core::{collection::FILE_NAME, db::Db};
use rustix::fs::{Mode, OFlags, openat};
use rustix::io::Errno;
use std::{collections::BTreeSet, fs::File, io, os::unix::fs::MetadataExt, path::Path};

use super::{
    Document, catalog, directory, load, project, read, reconcile::reconcile, state::store,
};
use crate::{
    Scope, folders,
    progress::Observer,
    scan::{ScanError, blocking},
    write::dir_of,
};

struct Album {
    id: i64,
    path: String,
    known: Option<i64>,
    stamp: Option<String>,
}

/// New documents came from the walk. Include known ones in scope even when they are
/// missing, and check the parent for a partial scan limited to a single disc.
async fn select(
    db: &Db,
    scope: &Scope,
    mut documents: Vec<String>,
    touched: &BTreeSet<i64>,
) -> sqlx::Result<Vec<Album>> {
    if let Scope::Partial(paths) = scope {
        for path in paths {
            let name = folders::name(path);
            if name == FILE_NAME || folders::disc(name).is_some() {
                documents.push(dir_of(path).to_owned());
            }
        }
    }
    let paths = serde_json::json!(documents).to_string();
    let ids = serde_json::json!(touched).to_string();
    let scope = scope.folders_json();
    sqlx::query_as!(
        Album,
        r#"SELECT a.id AS "id!", f.path, d.album_id AS "known?: i64", d.stamp AS "stamp?"
           FROM albums a JOIN folders f ON a.folder_id = f.id
           LEFT JOIN album_documents d INDEXED BY album_stamps ON a.id = d.album_id
           WHERE a.track_count > 0 AND a.id IN (
             SELECT al.id FROM json_each(?1) p CROSS JOIN folders dir ON dir.path = p.value
             CROSS JOIN albums al ON al.folder_id = dir.id
             UNION ALL
             SELECT album_id FROM album_documents WHERE ?2 IS NULL
             UNION ALL
             SELECT al.id FROM json_each(?2) p CROSS JOIN folders dir
             CROSS JOIN albums al ON al.folder_id = dir.id
             CROSS JOIN album_documents doc ON doc.album_id = al.id
             WHERE dir.path = p.value OR (dir.path >= p.value || '/' AND dir.path < p.value || '0')
             UNION ALL
             SELECT album_id FROM album_documents WHERE album_id IN (SELECT value FROM json_each(?3))
           )"#,paths,scope,ids
    ).fetch_all(db.read()).await
}

/// Inspect the entry without reading the document or following a link. Include change
/// time and inode so in-place edits and atomic replacement both invalidate the stamp.
fn stamp(dir: &File) -> io::Result<String> {
    let flags = OFlags::PATH | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let file: File = match openat(dir, FILE_NAME, flags, Mode::empty()) {
        Err(Errno::NOENT) => return Ok("missing".to_owned()),
        Err(error) => return Err(error.into()),
        Ok(fd) => fd.into(),
    };
    let m = file.metadata()?;
    if !m.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(format!(
        "{}:{}:{}:{}.{}:{}.{}",
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec()
    ))
}

fn check(root: &Path, album: &Album) -> Option<(Document, Option<String>)> {
    let Ok(dir) = directory(root, Path::new(&album.path)) else {
        return album.known.map(|_| (Document::Unreadable, None));
    };
    let now = stamp(&dir).ok();
    if now.is_some() && now == album.stamp {
        return None;
    }
    match read(&dir) {
        Document::Missing if album.known.is_none() => None,
        Document::Unreadable => Some((Document::Unreadable, None)),
        doc => Some((doc, now)),
    }
}

pub(crate) async fn update(
    db: &Db,
    root: &Path,
    scope: &Scope,
    documents: Vec<String>,
    touched: &BTreeSet<i64>,
    observer: &dyn Observer,
) -> Result<(), ScanError> {
    let albums = select(db, scope, documents, touched).await?;
    for album in albums {
        if observer.cancelled() {
            break;
        }
        let folder_root = root.to_path_buf();
        let id = album.id;
        let _guard = crate::sync::lock(id).await;
        let dirty = album.stamp.is_none();
        let verify = dirty && album.known.is_some();
        let Some((document, stamp)) = blocking(move || check(&folder_root, &album)).await? else {
            continue;
        };
        let confirmed = if verify {
            super::retag::verify(db, root, id).await?
        } else {
            super::retag::Verified::new()
        };
        let mut tx = db.begin_write().await?;
        let old = load(&mut tx, id).await?;
        let (snapshot, unedited) = catalog::snapshot(&mut tx, id).await?;
        let mut next = reconcile(old.as_ref(), snapshot, document, &confirmed);
        crate::artists::recover::protect(&mut tx, id, old.as_ref(), &mut next).await?;
        let publish = next.changed
            && !next.pending
            && next.conflicts.is_empty()
            && next.issue.is_none()
            && !next.keep_database
            && Category::MusicMetadata.read(&mut tx).await? == Destination::Album;
        next.pending |= publish;
        if next.changed && next.pending {
            next.patch = crate::portable::Patch::Full;
            next.references.standalone = false;
        }
        if publish {
            next.repair_version = next.file["schemaVersion"].as_u64();
        }
        if dirty || old.as_ref().is_none_or(|last| last.visible != next.visible) {
            project::apply(&mut tx, id, &next, old.is_none() && unedited).await?;
        }
        crate::artists::recover::observe(&mut tx, id, &next).await?;
        store(&mut tx, id, &next, stamp.as_deref()).await?;
        tx.commit().await?;
        if publish {
            crate::sync::flush(db, root, id).await?;
        }
    }
    crate::artists::identity::rebind(db, observer).await?;
    Ok(())
}
