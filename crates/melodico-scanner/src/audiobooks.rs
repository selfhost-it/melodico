//! Audiobook discovery and reconciliation. The catalog belongs to its own root and never enters
//! the music tables. A guarded scan applies all book changes in a single transaction.

mod cache;
mod chapters;
mod identity;
mod metadata;
pub(crate) mod portable;
mod store;
pub(crate) use store::project_timeline;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Instant;

use melodico_core::db::Db;
use melodico_core::events::{Audience, Events};
use melodico_core::jobs::Job;
use melodico_core::metrics::LibraryKind::Audiobook;

use crate::{Scope, changes::is_under, covers, guard, portable::Document, walk, write};
use cache::Cache;
use metadata::{File, Metadata};

struct Book {
    folder: String,
    files: Vec<File>,
    meta: Metadata,
    cover: covers::Cover,
    portable_chapters: bool,
}

struct Catalog {
    files: usize,
    books: Vec<Book>,
    failures: HashSet<String>,
    unreadable: Vec<String>,
    empty_root: bool,
    root_readable: bool,
}

impl Catalog {
    fn inaccessible(&self, folder: &str) -> bool {
        self.unreadable.iter().any(|entry| {
            is_under(folder, entry)
                || (walk::is_audiobook_audio(entry) && write::dir_of(entry) == folder)
        })
    }
}

fn probe_available(ffprobe: &Path, cache: &mut Cache) -> Result<(), String> {
    let output = Command::new(ffprobe)
        .arg("-version")
        .stderr(Stdio::null())
        .output()
        .map_err(|error| format!("cannot start audiobook ffprobe: {error}"))?;
    if output.status.success() {
        cache.set_probe(&output.stdout);
        Ok(())
    } else {
        Err("audiobook ffprobe failed its availability check".to_owned())
    }
}

fn read(
    root: &Path,
    ffprobe: &Path,
    scope: &Scope,
    mut cache: Cache,
    cancelled: impl Fn() -> bool,
) -> Catalog {
    let walk = {
        let _walk = Audiobook.phase("walk");
        walk::walk_audiobooks(root, scope)
    };
    let _read = Audiobook.phase("read");
    let mut groups = BTreeMap::<String, Vec<String>>::new();
    let mut catalog = Catalog {
        files: walk.files.len(),
        books: Vec::new(),
        failures: HashSet::new(),
        root_readable: fs::read_dir(root).is_ok() && !walk.unreadable.iter().any(String::is_empty),
        unreadable: walk.unreadable,
        empty_root: walk.empty_root,
    };
    for file in walk.files {
        groups
            .entry(write::dir_of(&file.path).to_owned())
            .or_default()
            .push(file.path);
    }
    'books: for (folder, paths) in groups {
        if catalog.inaccessible(&folder) {
            continue;
        }
        let mut files = Vec::with_capacity(paths.len());
        let mut first = None;
        for path in paths {
            if cancelled() {
                return catalog;
            }
            let (file, meta) = match cache.read(root, path, ffprobe) {
                Ok(pair) => pair,
                Err(error) => {
                    tracing::warn!(%error, "audiobook scan could not read a book");
                    Audiobook.files("failed", 1);
                    catalog.failures.insert(folder);
                    continue 'books;
                }
            };
            // Only the first file in playback order supplies the book's tags.
            if first
                .as_ref()
                .is_none_or(|(index, _)| file.order(&files[*index]).is_lt())
            {
                first = Some((files.len(), meta));
            }
            files.push(file);
        }
        if let Some((_, meta)) = first {
            files.sort_by(File::order);
            // Every scan of the book chooses again, also after a file that could not be read.
            let (cover, _) = covers::choose(root, &folder, Some(&files[0].path));
            catalog.books.push(Book {
                folder,
                files,
                meta,
                cover,
                portable_chapters: false,
            });
        }
    }
    catalog
}

fn preferred_cover(root: &Path, book: &mut Book, path: &str) {
    if book
        .cover
        .reference
        .as_deref()
        .and_then(|p| p.rsplit('/').next())
        != Some(path)
    {
        book.cover = covers::choose_from(
            root,
            &book.folder,
            Some(&book.files[0].path),
            Some(path),
            false,
        )
        .0;
    }
}

async fn documents(
    db: &Db,
    mut catalog: Catalog,
    dir: Arc<Path>,
    matches: &[identity::Match<'_>],
) -> Result<(Catalog, Vec<Document>), String> {
    let ids = matches
        .iter()
        .map(|m| m.previous.map(|old| old.id))
        .collect::<Vec<_>>();
    let root = dir.clone();
    let (mut catalog, documents, failed) = tokio::task::spawn_blocking(move || {
        let mut failed = BTreeMap::new();
        let documents = catalog
            .books
            .iter_mut()
            .enumerate()
            .map(|(index, book)| {
                let doc = crate::book_sync::read(&root, Path::new(&book.folder));
                if let Document::Valid { value, .. } = &doc {
                    if let Some(path) = value["cover"]["path"].as_str() {
                        preferred_cover(&root, book, path);
                    }
                } else if let Some(id) = ids[index] {
                    failed.insert(id, index);
                }
                doc
            })
            .collect::<Vec<_>>();
        (catalog, documents, failed)
    })
    .await
    .map_err(|e| e.to_string())?;
    if failed.is_empty() {
        return Ok((catalog, documents));
    }
    // A rejected or removed document cannot revoke a previously valid image.
    // Re-open it through the regular bounded, no-link lookup before taking the writer.
    let known = sqlx::query_as::<_, (i64, String)>(
        "SELECT book_id, json_extract(state,'$.file.cover.path') AS preferred
         FROM book_documents WHERE book_id IN (SELECT value FROM json_each(?))
         AND preferred IS NOT NULL",
    )
    .bind(sqlx::types::Json(
        failed.keys().copied().collect::<Vec<_>>(),
    ))
    .fetch_all(db.read())
    .await
    .map_err(|e| e.to_string())?;
    if known.is_empty() {
        return Ok((catalog, documents));
    }
    tokio::task::spawn_blocking(move || {
        for (id, path) in known {
            preferred_cover(&dir, &mut catalog.books[failed[&id]], &path);
        }
        (catalog, documents)
    })
    .await
    .map_err(|e| e.to_string())
}

fn observe_root(catalog: &Catalog, scope: &Scope) -> usize {
    let observed_files = if scope.is_full() || catalog.empty_root {
        catalog.files
    } else {
        catalog.files.max(1)
    };
    Audiobook.access(if !catalog.root_readable {
        "unavailable"
    } else if observed_files == 0 {
        "empty"
    } else if !catalog.unreadable.is_empty() {
        "partial"
    } else {
        "accessible"
    });
    observed_files
}

async fn discover(
    db: &Db,
    root: Arc<Path>,
    ffprobe: Arc<Path>,
    scope: &Scope,
    job: &Job,
) -> Result<Catalog, String> {
    let stop = job.token();
    let walked = scope.clone();
    let mut cache = Cache::load(db, scope).await.map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || {
        probe_available(&ffprobe, &mut cache)?;
        Ok::<_, String>(read(&root, &ffprobe, &walked, cache, || {
            stop.is_cancelled()
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(super) async fn scan(
    db: &Db,
    events: &Events,
    root: &Arc<Path>,
    ffprobe: &Arc<Path>,
    scope: &Scope,
    allow_confirmation: bool,
    job: &Job,
) -> Result<(), String> {
    let timer = Audiobook.scan(scope.is_full());
    let approved = guard::Root::Audiobooks.approved(db, job).await?;
    let start = Instant::now();
    let media = root.clone();
    let catalog = discover(db, root.clone(), ffprobe.clone(), scope, job).await?;
    if job.is_cancelled() {
        timer.finish("cancelled");
        return Ok(());
    }
    let observed_files = observe_root(&catalog, scope);
    let read_us = start.elapsed().as_micros();
    let gate = crate::book_sync::GATE.lock().await;
    // The gate stabilizes recording identities while we match moved books and
    // verify their preferred images, leaving the database writer available.
    let old = {
        let mut reader = db.read().acquire().await.map_err(|e| e.to_string())?;
        store::read(&mut reader).await.map_err(|e| e.to_string())?
    };
    let matching = Instant::now();
    let plan = identity::plan(&old, &catalog, scope);
    let match_us = matching.elapsed().as_micros();
    let (catalog, documents) = documents(db, catalog, media.clone(), &plan.matches).await?;
    let mut tx = db.begin_write().await.map_err(|error| error.to_string())?;
    let write = Audiobook.phase("write");
    let writer = Instant::now();
    let before = change_count(&mut tx).await;
    let confirmed = allow_confirmation
        && guard::take_confirmation_for(&mut tx, guard::CONFIRM_AUDIOBOOK_REMOVAL)
            .await
            .map_err(|error| error.to_string())?;
    if let Some(refusal) = guard::check(
        catalog.root_readable,
        observed_files,
        plan.missing,
        plan.present,
    ) && (!catalog.root_readable
        || !approved.map_or(confirmed, |expected| {
            allow_confirmation && expected == refusal
        }))
    {
        // A full scan consumes its confirmation even when the root cannot be read.
        // No catalog rows have been written yet.
        tx.commit().await.map_err(|error| error.to_string())?;
        Audiobook.stopped(refusal.reason.label());
        timer.finish("guard");
        guard::Root::Audiobooks.record(db, job, refusal).await?;
        events.publish("audiobooks.unmounted", Audience::Admins, &refusal);
        return Err("the audiobook folder seems empty or not mounted".to_owned());
    }
    for id in plan.release {
        store::mark_missing(&mut tx, id)
            .await
            .map_err(|error| error.to_string())?;
    }
    let now = crate::book_sync::now(&mut tx)
        .await
        .map_err(|e| e.to_string())?;
    let mut queue = vec![];
    for ((matched, book), doc) in plan.matches.into_iter().zip(catalog.books).zip(documents) {
        if job.is_cancelled() {
            timer.finish("cancelled");
            return Ok(());
        }
        portable::save(&mut tx, matched, book, doc, &now, &mut queue)
            .await
            .map_err(|error| error.to_string())?;
    }
    if job.is_cancelled() {
        timer.finish("cancelled");
        return Ok(());
    }
    if scope.is_full() {
        crate::sync::issues::expire_resolved(&mut tx, "audiobooks")
            .await
            .map_err(|error| error.to_string())?;
    }
    let changes = change_count(&mut tx).await - before;
    tx.commit().await.map_err(|error| error.to_string())?;
    drop(write);
    Audiobook.files("missing", plan.missing);
    let publish = Audiobook.phase("publish");
    for id in queue {
        let _settings = db.transfer_gate.lock().await;
        crate::book_sync::flush(db, &media, id)
            .await
            .map_err(|e| e.to_string())?;
    }
    drop(gate);
    drop(publish);
    timer.finish("ok");
    tracing::debug!(%read_us, %match_us, writer_us = %writer.elapsed().as_micros(), changes, "audiobook scan");
    Audiobook.published(db).await;
    Ok(())
}

async fn change_count(db: &mut sqlx::SqliteConnection) -> i64 {
    if tracing::enabled!(tracing::Level::DEBUG) {
        sqlx::query_scalar("SELECT total_changes()")
            .fetch_one(db)
            .await
            .unwrap_or_default()
    } else {
        0
    }
}

#[cfg(test)]
mod tests;
