//! Offline album documents. All paths in these documents are relative to the album,
//! including the disc folder when present.

mod catalog;
mod lookup;
mod matching;
mod project;
mod protection;
mod reconcile;
mod retag;
mod state;
mod update;
pub use catalog::catalog;
pub use matching::{Associations, associate};
pub use project::project;
pub(crate) use reconcile::reconcile;
pub use state::{Patch, State, current, load, save};
pub(crate) use update::update;

use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path};

use melodico_core::collection::{self, FILE_NAME, MAX_BYTES};
use rustix::fs::{Mode, OFlags, open, openat};
use rustix::io::Errno;
use serde_json::Value;

/// Pin the album directory beneath the configured root. Only the root itself may be a link.
pub fn directory(root: &Path, relative: &Path) -> io::Result<File> {
    let flags = OFlags::CLOEXEC | OFlags::RDONLY | OFlags::DIRECTORY;
    let mut folder = open(root, flags, Mode::empty())?;
    for part in relative.components() {
        let Component::Normal(name) = part else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        folder = openat(&folder, name, flags | OFlags::NOFOLLOW, Mode::empty())?;
    }
    Ok(folder.into())
}

/// Missing means the album directory was opened and the document itself was absent.
#[derive(Debug)]
pub enum Document {
    Missing,
    Unreadable,
    Invalid(collection::Error),
    Valid { value: Value, hash: String },
}

/// Read and validate a regular file, without following a link or blocking on a FIFO.
pub fn read(folder: &File) -> Document {
    read_with(folder, collection::read_album)
}

pub(crate) fn read_with(
    folder: &File,
    decode: fn(&[u8]) -> Result<Value, collection::Error>,
) -> Document {
    read_named(folder, FILE_NAME, decode)
}

pub(crate) fn read_named(
    folder: &File,
    name: &str,
    decode: fn(&[u8]) -> Result<Value, collection::Error>,
) -> Document {
    use std::os::unix::fs::MetadataExt;
    let flags = OFlags::CLOEXEC | OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let file: File = match openat(folder, name, flags, Mode::empty()) {
        Err(Errno::NOENT) => return Document::Missing,
        Err(_) => return Document::Unreadable,
        Ok(fd) => fd.into(),
    };
    let mut bytes = Vec::new();
    if !file.metadata().is_ok_and(|m| m.is_file() && m.nlink() == 1)
        || file
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .is_err()
    {
        return Document::Unreadable;
    }
    match decode(&bytes) {
        Ok(value) => Document::Valid {
            value,
            hash: crate::covers::hash(&bytes),
        },
        Err(error) => Document::Invalid(error),
    }
}

#[cfg(test)]
mod tests;
