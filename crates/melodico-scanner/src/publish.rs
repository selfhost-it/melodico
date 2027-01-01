//! Atomic publication of one explicitly selected sidecar. All operations below
//! the configured root are relative to pinned directories, even on a retry.
use std::{
    fs::File,
    io::{self, ErrorKind, Read, Write},
    os::unix::fs::MetadataExt,
    path::Path,
    sync::Mutex,
};

use melodico_core::collection::{self, FILE_NAME};
use rustix::fs::{
    AtFlags, Mode, OFlags, RenameFlags, mkdirat, openat, renameat_with, statat, unlinkat,
};
use rustix::io::Errno;

use crate::{covers, portable};

// Serialize exchanges within this server. Shared collections support one writer.
static PUBLISH: Mutex<()> = Mutex::new(());

mod access;
use access::DocumentAccess;
pub(crate) use access::has_acl;

/// Restrict names so no caller can replace an audio track or arbitrary file.
#[derive(Clone, Copy, Debug)]
pub enum Target<'a> {
    Metadata,
    Artist,
    Book,
    Cover,
    BookCover,
    Portrait,
    Lyrics(&'a str),
}

impl<'a> Target<'a> {
    fn name(self) -> io::Result<&'a str> {
        Ok(match self {
            Self::Artist => "artist.json",
            Self::Metadata | Self::Book => FILE_NAME,
            Self::Cover | Self::BookCover => "cover.jpg",
            Self::Portrait => "artist.jpg",
            Self::Lyrics(s)
                if matches!(
                    Path::new(s).extension().and_then(|e| e.to_str()),
                    Some("lrc" | "txt")
                ) && !s.contains('/')
                    && !s.contains('\0') =>
            {
                s
            }
            Self::Lyrics(_) => return Err(ErrorKind::InvalidInput.into()),
        })
    }

    // A replacement may narrow access, but must never turn a private document
    // into a shared one. Check the same bits again around the atomic exchange.
    fn set_document_mode(
        self,
        folder: &File,
        staging_dir: &File,
        staged: &File,
        replacing: bool,
    ) -> io::Result<Option<DocumentAccess>> {
        if !matches!(
            self,
            Self::Metadata | Self::Book | Self::Artist | Self::Portrait
        ) {
            return Ok(None);
        }
        let inherited = has_acl(staging_dir, "system.posix_acl_default")?;
        DocumentAccess::stage(folder, self.name()?, staged, replacing, inherited)
    }

    fn max_bytes(self) -> u64 {
        match self {
            Self::Artist | Self::Metadata | Self::Book => collection::MAX_BYTES as u64,
            Self::Cover | Self::Portrait | Self::BookCover => covers::MAX_BYTES,
            Self::Lyrics(_) => 256 * 1024,
        }
    }
}

pub(crate) fn existing(folder: &File, name: &str, limit: u64) -> io::Result<Option<String>> {
    check_existing(folder, name, limit, None)
}

fn check_existing(
    folder: &File,
    name: &str,
    limit: u64,
    required: Option<&DocumentAccess>,
) -> io::Result<Option<String>> {
    let flags = OFlags::CLOEXEC | OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let input: File = match openat(folder, name, flags, Mode::empty()) {
        Err(Errno::NOENT) => return Ok(None),
        result => result?.into(),
    };
    let meta = input.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 || meta.len() > limit {
        return Err(ErrorKind::AlreadyExists.into());
    }
    if let Some(access) = required {
        access.check(&input, &meta)?;
    }
    let mut bytes = Vec::new();
    input.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(ErrorKind::AlreadyExists.into());
    }
    Ok(Some(covers::hash(&bytes)))
}

/// A private staging directory on the destination filesystem. Only discard a
/// moved file once we have compared it with the version we intended to replace.
struct Stage<'a> {
    parent: &'a File,
    dir: File,
    name: String,
    discard: bool,
}

impl<'a> Stage<'a> {
    fn create(parent: &'a File) -> io::Result<Self> {
        loop {
            let mut random = [0; 16];
            getrandom::fill(&mut random).map_err(|_| ErrorKind::Other)?;
            let name = format!(".melodico-{}.tmp", hex::encode(random));
            match mkdirat(parent, &name, Mode::from_raw_mode(0o700)) {
                Err(Errno::EXIST) => continue,
                result => result?,
            }
            let flags = OFlags::CLOEXEC | OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW;
            let dir = openat(parent, &name, flags, Mode::empty())?.into();
            return Ok(Self {
                parent,
                dir,
                name,
                discard: false,
            });
        }
    }

    fn prepare<T>(
        &mut self,
        write: impl FnOnce(&File, &mut File) -> io::Result<T>,
    ) -> io::Result<T> {
        let flags =
            OFlags::CLOEXEC | OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW;
        let mut output: File = openat(&self.dir, "new", flags, Mode::from_raw_mode(0o644))?.into();
        self.discard = true;
        let result = write(&self.dir, &mut output)?;
        output.sync_all()?;
        Ok(result)
    }

    fn rollback(&mut self, name: &str, limit: u64, next: &str) -> io::Result<()> {
        renameat_with(&self.dir, "new", self.parent, name, RenameFlags::EXCHANGE)?;
        // A second editor may have replaced our publication since the check.
        // Leave any unknown displaced bytes in the private recovery directory.
        self.discard = existing(&self.dir, "new", limit)?.as_deref() == Some(next);
        Ok(())
    }

    fn commit(
        &mut self,
        target: Target<'_>,
        expected: Option<&str>,
        next: &str,
        required: Option<&DocumentAccess>,
    ) -> io::Result<()> {
        let name = target.name()?;
        let _guard = PUBLISH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let limit = target.max_bytes();
        let found = check_existing(self.parent, name, limit, required)?;
        if found.as_deref() != expected {
            return Err(ErrorKind::AlreadyExists.into());
        }
        if found.as_deref() == Some(next) {
            return Ok(());
        }
        if expected.is_none() {
            renameat_with(&self.dir, "new", self.parent, name, RenameFlags::NOREPLACE)?;
            self.discard = false;
        } else {
            // An exchange preserves a concurrent edit even in the final check/rename window.
            let exchange =
                || renameat_with(&self.dir, "new", self.parent, name, RenameFlags::EXCHANGE);
            exchange()?;
            self.discard = false;
            let displaced = check_existing(&self.dir, "new", limit, required);
            if !matches!(displaced, Ok(Some(ref hash)) if Some(hash.as_str()) == expected) {
                if existing(self.parent, name, limit)?.as_deref() == Some(next) {
                    self.rollback(name, limit, next)?;
                }
                return Err(ErrorKind::AlreadyExists.into());
            }
            self.discard = true;
        }
        self.parent.sync_all()
    }
}

impl Drop for Stage<'_> {
    fn drop(&mut self) {
        if self.discard {
            let _ = unlinkat(&self.dir, "new", AtFlags::empty());
        }
        if let (Ok(meta), Ok(stat)) = (
            self.dir.metadata(),
            statat(self.parent, &self.name, AtFlags::SYMLINK_NOFOLLOW),
        ) && meta.ino() == stat.st_ino
            && meta.dev() == stat.st_dev
        {
            let _ = unlinkat(self.parent, &self.name, AtFlags::REMOVEDIR);
        }
    }
}

/// Publish validated bytes to a managed location. A missing baseline means
/// create-only. Callers must check destination preferences before each attempt.
pub fn write(
    root: &Path,
    relative: &Path,
    target: Target<'_>,
    bytes: &[u8],
    expected: Option<&str>,
) -> io::Result<String> {
    use melodico_core::metrics::LibraryKind;
    let library = match target {
        Target::Book | Target::BookCover => LibraryKind::Audiobook,
        _ => LibraryKind::Music,
    };
    let result = write_file(root, relative, target, bytes, expected);
    library.collection_write(result.as_ref().err());
    result
}

fn write_file(
    root: &Path,
    relative: &Path,
    target: Target<'_>,
    bytes: &[u8],
    expected: Option<&str>,
) -> io::Result<String> {
    target.name()?;
    if bytes.is_empty() || bytes.len() as u64 > target.max_bytes() {
        return Err(ErrorKind::InvalidData.into());
    }
    if matches!(target, Target::Artist) {
        collection::read_artist(bytes).map_err(|_| ErrorKind::InvalidData)?;
    }
    if matches!(target, Target::Metadata) {
        collection::read_album(bytes).map_err(|_| ErrorKind::InvalidData)?;
    }
    if matches!(target, Target::Book) {
        collection::read_audiobook(bytes).map_err(|_| ErrorKind::InvalidData)?;
    }
    let folder = portable::directory(root, relative)?;
    let mut stage = Stage::create(&folder)?;
    let required = stage.prepare(|staging_dir, file| {
        file.write_all(bytes)?;
        target.set_document_mode(&folder, staging_dir, file, expected.is_some())
    })?;
    let hash = covers::hash(bytes);
    stage.commit(target, expected, &hash, required.as_ref())?;
    Ok(hash)
}

/// Undo only our own unchanged cover. Verify again after moving the file away
/// from the public name so a concurrent edit is never unlinked.
pub(crate) fn remove_cover(root: &Path, relative: &Path, hash: &str) -> io::Result<()> {
    let folder = portable::directory(root, relative)?;
    let _guard = PUBLISH
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let name = Target::Cover.name()?;
    let limit = Target::Cover.max_bytes();
    match existing(&folder, name, limit)? {
        None => return Ok(()),
        Some(found) if found != hash => return Err(ErrorKind::AlreadyExists.into()),
        _ => {}
    }
    let mut stage = Stage::create(&folder)?;
    renameat_with(&folder, name, &stage.dir, "new", RenameFlags::NOREPLACE)?;
    if !matches!(existing(&stage.dir, "new", limit), Ok(Some(found)) if found == hash) {
        renameat_with(&stage.dir, "new", &folder, name, RenameFlags::NOREPLACE)?;
        return Err(ErrorKind::AlreadyExists.into());
    }
    stage.discard = true;
    drop(stage);
    folder.sync_all()
}

#[cfg(test)]
mod tests;
