//! Audiobook discovery and reconciliation. The catalog belongs to its own root and never enters
//! the music tables. A guarded scan applies all book changes in a single transaction.

mod chapters;
mod metadata;
mod store;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

use melodico_core::db::Db;
use melodico_core::events::{Audience, Events};
use melodico_core::jobs::Job;

use crate::{Scope, changes::is_under, covers, guard, walk, write};
use metadata::{File, Metadata};

struct Book {
    folder: String,
    files: Vec<File>,
    meta: Metadata,
    cover: covers::Cover,
}

impl Book {
    fn signature(&self) -> Vec<&str> {
        let mut keys: Vec<_> = self
            .files
            .iter()
            .map(|file| file.fingerprint.as_str())
            .collect();
        keys.sort_unstable();
        keys
    }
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

fn probe_available(ffprobe: &Path) -> Result<(), String> {
    let status = Command::new(ffprobe)
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("cannot start audiobook ffprobe: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("audiobook ffprobe failed its availability check".to_owned())
    }
}

fn read(root: &Path, ffprobe: &Path, scope: &Scope, cancelled: impl Fn() -> bool) -> Catalog {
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
    for (folder, paths) in groups {
        if cancelled() {
            break;
        }
        if catalog.inaccessible(&folder) {
            continue;
        }
        let files = paths
            .into_iter()
            .map(|path| File::read(root, path, ffprobe))
            .collect::<Result<Vec<_>, _>>();
        match files {
            Ok(mut files) => {
                files.sort_by(File::order);
                let first = &files[0];
                let meta = metadata::book(first, &folder);
                let cover = covers::choose(root, &folder, Some(&first.path));
                catalog.books.push(Book {
                    folder,
                    files,
                    meta,
                    cover,
                });
            }
            Err(error) => {
                tracing::warn!(%error, "audiobook scan could not read a book");
                catalog.failures.insert(folder);
            }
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
    let root = root.clone();
    let ffprobe = ffprobe.clone();
    let stop = job.token();
    let walked = scope.clone();
    let catalog = tokio::task::spawn_blocking(move || {
        probe_available(&ffprobe)?;
        Ok::<_, String>(read(&root, &ffprobe, &walked, || stop.is_cancelled()))
    })
    .await
    .map_err(|error| error.to_string())??;
    if job.is_cancelled() {
        return Ok(());
    }
    let mut tx = db.begin_write().await.map_err(|error| error.to_string())?;
    let old = store::read(&mut tx)
        .await
        .map_err(|error| error.to_string())?;
    let protected: HashSet<_> = old
        .iter()
        .filter(|book| {
            catalog.inaccessible(&book.folder) || catalog.failures.contains(&book.folder)
        })
        .map(|book| book.folder.clone())
        .collect();
    let ids = store::plan(&old, &catalog.books, &protected, scope);
    let seen: HashSet<_> = ids.iter().flatten().copied().collect();
    let gone: Vec<_> = old
        .iter()
        .filter(|book| {
            book.present
                && scope.contains(&book.folder)
                && !seen.contains(&book.id)
                && !protected.contains(&book.folder)
        })
        .collect();
    let by_id: BTreeMap<_, _> = old.iter().map(|book| (book.id, book)).collect();
    let missing: usize = gone.iter().map(|b| b.files.len()).sum::<usize>()
        + ids
            .iter()
            .zip(&catalog.books)
            .filter_map(|(id, book)| {
                let previous = by_id.get(&(*id)?)?;
                previous.present.then(|| store::missing(previous, book))
            })
            .sum::<usize>();
    let present = old
        .iter()
        .filter(|b| b.present)
        .map(|b| b.files.len())
        .sum();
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
        missing,
        present,
    ) && (!catalog.root_readable || !confirmed)
    {
        // A full scan consumes its confirmation even when the root cannot be read.
        // No catalog rows have been written yet.
        tx.commit().await.map_err(|error| error.to_string())?;
        events.publish("audiobooks.unmounted", Audience::Admins, &refusal);
        return Err(format!("audiobook scan: {refusal}"));
    }
    // Free all moved path slots before applying any book, including simultaneous swaps.
    for (id, book) in ids.iter().zip(&catalog.books) {
        if let Some(previous) = id.and_then(|id| by_id.get(&id))
            && previous.folder != book.folder
        {
            store::mark_missing(&mut tx, previous.id)
                .await
                .map_err(|error| error.to_string())?;
        }
    }
    for book in gone {
        store::mark_missing(&mut tx, book.id)
            .await
            .map_err(|error| error.to_string())?;
    }
    for (id, book) in ids.into_iter().zip(&catalog.books) {
        if job.is_cancelled() {
            return Ok(());
        }
        store::save(&mut tx, id, book)
            .await
            .map_err(|error| error.to_string())?;
    }
    if job.is_cancelled() {
        return Ok(());
    }
    tx.commit().await.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests;
