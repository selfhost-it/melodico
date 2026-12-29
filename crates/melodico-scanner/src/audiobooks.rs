//! Audiobook discovery and reconciliation. The catalog belongs to its own root and never enters
//! the music tables. A guarded scan applies all book changes in a single transaction.

mod cache;
mod chapters;
mod identity;
mod metadata;
mod store;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Instant;

use melodico_core::db::Db;
use melodico_core::events::{Audience, Events};
use melodico_core::jobs::Job;

use crate::{Scope, changes::is_under, covers, guard, walk, write};
use cache::Cache;
use metadata::{File, Metadata};

struct Book {
    folder: String,
    files: Vec<File>,
    meta: Metadata,
    cover: covers::Cover,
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
    let walk = walk::walk_audiobooks(root, scope);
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
            });
        }
    }
    catalog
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
    let approved = guard::Root::Audiobooks.approved(db, job).await?;
    let start = Instant::now();
    let root = root.clone();
    let ffprobe = ffprobe.clone();
    let stop = job.token();
    let walked = scope.clone();
    let mut cache = Cache::load(db, scope).await.map_err(|e| e.to_string())?;
    let catalog = tokio::task::spawn_blocking(move || {
        probe_available(&ffprobe, &mut cache)?;
        Ok::<_, String>(read(&root, &ffprobe, &walked, cache, || {
            stop.is_cancelled()
        }))
    })
    .await
    .map_err(|error| error.to_string())??;
    if job.is_cancelled() {
        return Ok(());
    }
    let read_us = start.elapsed().as_micros();
    let mut tx = db.begin_write().await.map_err(|error| error.to_string())?;
    let writer = Instant::now();
    let before = change_count(&mut tx).await;
    let old = store::read(&mut tx)
        .await
        .map_err(|error| error.to_string())?;
    let matching = Instant::now();
    let plan = identity::plan(&old, &catalog, scope);
    let match_us = matching.elapsed().as_micros();
    let confirmed = allow_confirmation
        && guard::take_confirmation_for(&mut tx, guard::CONFIRM_AUDIOBOOK_REMOVAL)
            .await
            .map_err(|error| error.to_string())?;
    if let Some(refusal) = guard::check(
        catalog.root_readable,
        if scope.is_full() || catalog.empty_root {
            catalog.files
        } else {
            catalog.files.max(1)
        },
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
        guard::Root::Audiobooks.record(db, job, refusal).await?;
        events.publish("audiobooks.unmounted", Audience::Admins, &refusal);
        return Err("the audiobook folder seems empty or not mounted".to_owned());
    }
    for id in plan.release {
        store::mark_missing(&mut tx, id)
            .await
            .map_err(|error| error.to_string())?;
    }
    for (matched, book) in plan.matches.into_iter().zip(&catalog.books) {
        if job.is_cancelled() {
            return Ok(());
        }
        store::save(&mut tx, matched, book)
            .await
            .map_err(|error| error.to_string())?;
    }
    if job.is_cancelled() {
        return Ok(());
    }
    let changes = change_count(&mut tx).await - before;
    tx.commit().await.map_err(|error| error.to_string())?;
    tracing::debug!(%read_us, %match_us, writer_us = %writer.elapsed().as_micros(), changes, "audiobook scan");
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
