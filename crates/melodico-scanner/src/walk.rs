//! The walk of the music folder: every audio file, with its size and modification time.
//! Hidden files and folders, NAS and trash folders and links to folders are skipped; so is a name
//! that is not UTF-8, with a warning. A link to a file is followed.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use jwalk::{DirEntry, WalkDirGeneric};

use crate::issues::{Category, Issues, Phase};
use crate::scope::Scope;

/// The extensions of audio files, in lowercase.
pub const EXTENSIONS: [&str; 12] = [
    "flac", "m4a", "mp3", "aac", "opus", "ogg", "oga", "wav", "aif", "aiff", "wv", "ape",
];

/// Folders of copies, thumbnails and deleted files, never music. Hidden names (`.Trash-1000`,
/// `.DS_Store`, `._x.flac`) are skipped too.
pub(crate) const SKIPPED_DIRS: [&str; 3] = ["@eaDir", "$RECYCLE.BIN", "lost+found"];

/// An audio file of the music folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Relative to the music folder, with `/` between components.
    pub path: String,
    pub size: u64,
    /// Seconds since the Unix epoch.
    pub mtime: i64,
}

/// What the walk found.
#[derive(Debug, Default)]
pub struct Walk {
    pub files: Vec<Found>,
    /// Folders where a document was seen. Never follow it during the walk.
    pub(crate) documents: Vec<String>,
    pub(crate) portraits: Vec<String>,
    pub(crate) issues: Issues,
    /// Files and folders that could not be read, relative to the music folder (`""` is the folder
    /// itself): what they hold is not missing.
    pub unreadable: Vec<String>,
    /// The music folder holds nothing at all: an unmounted disk, for a partial walk.
    pub empty_root: bool,
    /// Folders with possible sidecars. Keep the regular audio walk free of extra stat calls.
    pub(crate) lyrics: std::collections::BTreeSet<String>,
}

/// What a walk shares while it runs: the files found so far, and a stop asked for.
#[derive(Debug, Default)]
pub struct Tally {
    pub found: AtomicUsize,
    pub stop: AtomicBool,
}

/// The size and time of a file, or why they could not be read.
type Stat = Option<Result<(u64, i64), ErrorKind>>;
type Walker = WalkDirGeneric<((), Stat)>;

/// Walks `root` with one thread per core. A file or folder that cannot be read is
/// listed in `Walk::unreadable`; the walk goes on.
pub fn walk(root: &Path) -> Walk {
    walk_from(root, root, &Tally::default())
}

/// Walks selected audiobook folders, accepting M4B in addition to the audio extensions.
pub(crate) fn walk_audiobooks(root: &Path, scope: &Scope) -> Walk {
    walk_scope_matching(root, scope, &Tally::default(), is_audiobook_audio)
}

/// Walks the folders of `scope` in `root`, counting the files in `tally`; it stops early when
/// `tally.stop` is set. A folder of a partial scope that does not exist, or that the walk of the
/// whole music folder would skip (hidden, a link…), holds no file.
pub fn walk_scope(root: &Path, scope: &Scope, tally: &Tally) -> Walk {
    walk_scope_matching(root, scope, tally, is_audio)
}

fn walk_scope_matching(
    root: &Path,
    scope: &Scope,
    tally: &Tally,
    accepts: fn(&str) -> bool,
) -> Walk {
    let Scope::Partial(folders) = scope else {
        return walk_matching(root, root, tally, accepts);
    };
    let mut walk = Walk::default();
    match fs::read_dir(root).and_then(|mut entries| entries.next().transpose()) {
        Err(e) => {
            walk.issues.record("", Phase::Walk, e.kind().into());
            tracing::warn!("scan: cannot read the root folder");
            walk.unreadable.push(String::new());
            return walk;
        }
        Ok(None) => {
            walk.empty_root = true;
            return walk;
        }
        Ok(Some(_)) => {}
    }
    for folder in folders {
        match walkable(root, folder) {
            Ok(true) => {
                let part = walk_matching(root, &root.join(folder), tally, accepts);
                walk.issues.extend(&part.issues);
                walk.files.extend(part.files);
                walk.documents.extend(part.documents);
                walk.portraits.extend(part.portraits);
                walk.unreadable.extend(part.unreadable);
                walk.lyrics.extend(part.lyrics);
            }
            Ok(false) => {}
            Err(e) => {
                walk.issues.record(folder, Phase::Walk, e.kind().into());
                tracing::warn!(path = ?folder, kind = ?e.kind(), "scan: cannot read a folder");
                walk.unreadable.push(folder.clone());
            }
        }
    }
    walk
}

/// True if the walk of the whole music folder enters `folder`: each of its names is kept, and is a
/// folder, not a link. False if it does not exist.
fn walkable(root: &Path, folder: &str) -> std::io::Result<bool> {
    let mut path = root.to_path_buf();
    for name in folder.split('/') {
        if name.is_empty() || name.starts_with('.') || SKIPPED_DIRS.contains(&name) {
            return Ok(false);
        }
        path.push(name);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Ok(false),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

/// Walks `start`, a folder of `root`, with paths relative to `root`.
fn walk_from(root: &Path, start: &Path, tally: &Tally) -> Walk {
    walk_matching(root, start, tally, is_audio)
}

fn walk_matching(root: &Path, start: &Path, tally: &Tally, accepts: fn(&str) -> bool) -> Walk {
    let walker = entries(start, accepts);
    collect(root, tally, walker)
}

type Entry = Result<DirEntry<((), Stat)>, (usize, Option<PathBuf>, Option<ErrorKind>)>;

fn entries(start: &Path, accepts: fn(&str) -> bool) -> impl Iterator<Item = Entry> {
    let walker = Walker::new(start)
        .skip_hidden(false)
        .follow_links(false)
        .process_read_dir(move |depth, _, (), children| {
            // Without a depth, `children` holds the root itself: always kept.
            if depth.is_none() {
                return;
            }
            children.retain_mut(|child| match child {
                Ok(entry) => keep(entry, accepts),
                // Kept, so the walk reports it.
                Err(_) => true,
            });
        });
    walker.into_iter().map(|result| {
        result.map_err(|error| {
            (
                error.depth(),
                error.path().map(Path::to_path_buf),
                error.io_error().map(std::io::Error::kind),
            )
        })
    })
}

fn collect(root: &Path, tally: &Tally, walker: impl Iterator<Item = Entry>) -> Walk {
    let relative = |path: &Path| {
        path.strip_prefix(root)
            .ok()
            .and_then(Path::to_str)
            .map(str::to_owned)
    };
    let mut walk = Walk::default();
    let mut unreadable = |path: &Path, kind: Option<ErrorKind>| {
        let name = relative(path);
        tracing::warn!(path = ?name, ?kind, "scan: cannot read entry");
        walk.issues.record(
            name.as_deref().unwrap_or_default(),
            Phase::Walk,
            kind.map_or(Category::Unknown, Category::from),
        );
        walk.unreadable.extend(name);
    };
    // jwalk emits entries depth first. A failed read_dir item has only
    // the depth of the child. Keep its parent even after visiting a subtree.
    let mut folders: Vec<PathBuf> = Vec::new();
    let mut files = Vec::new();
    for entry in walker {
        if tally.stop.load(Ordering::Relaxed) {
            break;
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err((depth, path, kind)) => {
                let parent = depth.checked_sub(1).and_then(|i| folders.get(i));
                unreadable(
                    path.as_deref()
                        .or_else(|| parent.map(PathBuf::as_path))
                        .unwrap_or(root),
                    kind,
                );
                continue;
            }
        };
        let path = entry.path();
        if entry.depth > 0 && entry.file_name.to_str().is_none() {
            let parent = relative(entry.parent_path()).unwrap_or_default();
            walk.issues.record(&parent, Phase::Walk, Category::Name);
            continue;
        }
        if let Some(error) = &entry.read_children_error {
            unreadable(&path, error.io_error().map(std::io::Error::kind));
        }
        if entry.depth > 0 && entry.file_name == melodico_core::collection::FILE_NAME {
            walk.documents.extend(relative(entry.parent_path()));
        }
        if entry.depth > 0 && entry.file_name == "artist.jpg" {
            walk.portraits.extend(relative(entry.parent_path()));
        }
        match entry.client_state {
            Some(Ok((size, mtime))) => {
                files.extend(relative(&path).map(|path| Found { path, size, mtime }));
                tally.found.fetch_add(1, Ordering::Relaxed);
            }
            Some(Err(kind)) => unreadable(&path, Some(kind)),
            None if entry.file_type.is_file() && is_text(&path) => {
                walk.lyrics.extend(relative(entry.parent_path()));
            }
            None => {}
        }
        // jwalk follows a symlink used as the root, but labels it as a link.
        if entry.depth == 0 || entry.file_type.is_dir() {
            folders.truncate(entry.depth);
            folders.push(path);
        }
    }
    walk.files = files;
    walk
}

/// True if the walk keeps `entry`: a folder to enter, or an audio file, with its size and time.
fn keep(entry: &mut DirEntry<((), Stat)>, accepts: fn(&str) -> bool) -> bool {
    let Some(name) = entry.file_name.to_str() else {
        tracing::warn!("scan: skipped, the name is not UTF-8");
        // Preserve the parent for the report. Never descend into this entry.
        entry.read_children_path = None;
        return true;
    };
    if name.starts_with('.') {
        return false;
    }
    if entry.file_type.is_file() && is_text(Path::new(name)) {
        return true;
    }
    if entry.file_type.is_dir() {
        return !SKIPPED_DIRS.contains(&name);
    }
    if name == melodico_core::collection::FILE_NAME || name == "artist.jpg" {
        return true;
    }
    if !accepts(name) || !(entry.file_type.is_file() || entry.file_type.is_symlink()) {
        return false;
    }
    // Follows a link: a link to a folder is skipped, a link to a file is that file.
    entry.client_state = match fs::metadata(entry.path()) {
        Ok(meta) if meta.is_file() => Some(Ok((meta.len(), meta.mtime()))),
        Ok(_) => return false,
        Err(e) => Some(Err(e.kind())),
    };
    true
}

fn is_text(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|s| s.to_str()),
        Some("lrc" | "txt")
    )
}

/// Whether the file `name` is audio, by its extension.
pub(crate) fn is_audio(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Whether the scanner accepts this audio file in the audiobook library.
pub fn is_audiobook_audio(name: &str) -> bool {
    is_audio(name)
        || Path::new(name)
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("m4b"))
}

#[cfg(test)]
mod tests;
