//! What the profiles share: the audio file to write, the output folder check, and parallel work.

use std::fs;
use std::io;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::catalog::Tags;
use crate::format::{Format, Tone};

/// One audio file of a library.
#[derive(Debug, Clone)]
pub struct Job {
    /// Path relative to the library root.
    pub path: PathBuf,
    pub format: &'static Format,
    /// The audio of the file.
    pub tone: Tone,
    pub tags: Tags,
}

/// Fails unless `root` is missing or empty: a profile never mixes with other files.
pub(crate) fn ensure_empty(root: &Path) -> io::Result<()> {
    if fs::read_dir(root).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is not empty", root.display()),
        ));
    }
    Ok(())
}

pub(crate) fn create_parent(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(dir) => fs::create_dir_all(dir),
        None => Ok(()),
    }
}

/// Runs `work` on every item, one worker per core; the first error wins.
pub(crate) fn parallel<T: Sync>(
    items: &[T],
    work: impl Fn(&T) -> io::Result<()> + Sync,
) -> io::Result<()> {
    let next = AtomicUsize::new(0);
    let workers = thread::available_parallelism().map_or(4, NonZero::get);
    thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| -> io::Result<()> {
                    while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                        work(item)?;
                    }
                    Ok(())
                })
            })
            .collect();
        handles
            .into_iter()
            .try_for_each(|handle| handle.join().expect("a worker panicked"))
    })
}
