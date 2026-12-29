use super::{Line, MAX_BYTES, MAX_LINES, parse, valid_text};
use rustix::fs::{
    AtFlags, Mode, OFlags, RenameFlags, mkdirat, open, openat, renameat_with, statat, unlinkat,
};
use rustix::io::Errno;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

// The music root may be a symlink. The separate mirror must remain symlink-free
// after startup too, including every ancestor. Walk it by descriptor on each use.
fn mirror_root(root: &Path) -> io::Result<File> {
    let relative = root
        .strip_prefix("/")
        .map_err(|_| ErrorKind::InvalidInput)?;
    let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let mut folder = open("/", flags, Mode::empty())?;
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err(ErrorKind::InvalidInput.into());
        };
        folder = openat(&folder, name, flags, Mode::empty())?;
    }
    Ok(folder.into())
}

#[derive(Clone, Copy)]
enum Location {
    Music,
    MirrorRead,
    MirrorWrite,
}

/// Never follow links below either root, even when creating a mirrored folder.
fn directory<'a>(root: &Path, path: &'a Path, location: Location) -> io::Result<(File, &'a OsStr)> {
    if path
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(ErrorKind::InvalidInput.into());
    }
    let name = path.file_name().ok_or(ErrorKind::InvalidInput)?;
    let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
    let mut folder = match location {
        Location::Music => open(root, flags, Mode::empty())?,
        Location::MirrorRead | Location::MirrorWrite => mirror_root(root)?.into(),
    };
    for part in parent {
        let child = || openat(&folder, part, flags | OFlags::NOFOLLOW, Mode::empty());
        folder = match child() {
            Err(Errno::NOENT) if matches!(location, Location::MirrorWrite) => {
                match mkdirat(&folder, part, Mode::from_raw_mode(0o755)) {
                    Ok(()) | Err(Errno::EXIST) => {}
                    Err(err) => return Err(err.into()),
                }
                child()?
            }
            result => result?,
        };
    }
    Ok((folder.into(), name))
}

fn regular(folder: &File, name: &OsStr) -> io::Result<File> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file: File = openat(folder, name, flags, Mode::empty())?.into();
    if !file.metadata()?.is_file() {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(file)
}

/// Pin an existing regular audio file under the configured music folder.
pub fn open_audio(root: &Path, relative_audio: &Path) -> io::Result<File> {
    let (dir, name) = directory(root, relative_audio, Location::Music)?;
    regular(&dir, name)
}

/// Look for same-stem LRC first and then plain text. Recheck on each read
/// so a sidecar added between scans is visible immediately.
pub fn read_sidecar(root: &Path, relative_audio: &Path) -> Option<Vec<Line>> {
    read(root, relative_audio, Location::Music)
}

pub fn read_mirror(root: &Path, relative_audio: &Path) -> Option<Vec<Line>> {
    read(root, relative_audio, Location::MirrorRead)
}

fn read(root: &Path, relative_audio: &Path, location: Location) -> Option<Vec<Line>> {
    let (dir, name) = directory(root, relative_audio, location).ok()?;
    ["lrc", "txt"].into_iter().find_map(|ext| {
        let candidate = Path::new(name).with_extension(ext);
        let file = regular(&dir, candidate.as_os_str()).ok()?;
        let mut text = String::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_string(&mut text)
            .ok()?;
        let lines = parse(&text);
        (!lines.is_empty()).then_some(lines)
    })
}

/// Write a new sidecar, never replacing an existing transcript. Only an external
/// lyrics root may create intermediate folders. The root itself must exist.
pub fn write_sidecar(
    root: &Path,
    relative_audio: &Path,
    lines: &[Line],
    create_dirs: bool,
) -> io::Result<()> {
    let (extension, text) = encode(lines)?;
    let (dir, name) = directory(
        root,
        relative_audio,
        if create_dirs {
            Location::MirrorWrite
        } else {
            Location::Music
        },
    )?;
    for ext in ["lrc", "txt"] {
        let path = Path::new(name).with_extension(ext);
        match statat(&dir, &path, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => return Err(ErrorKind::AlreadyExists.into()),
            Err(Errno::NOENT) => {}
            Err(err) => return Err(err.into()),
        }
    }

    // Write in the destination directory. NOREPLACE protects a sidecar that
    // appeared after the existence check, even on a concurrent download.
    let id = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary = format!(".lyrics-{}-{id}.tmp", std::process::id());
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC | OFlags::NOFOLLOW;
    let mut file: File = openat(&dir, &temporary, flags, Mode::from_raw_mode(0o644))?.into();
    let target = Path::new(name).with_extension(extension);
    let result = file
        .write_all(&text)
        .and_then(|()| file.sync_all())
        .and_then(|()| {
            renameat_with(&dir, &temporary, &dir, target, RenameFlags::NOREPLACE)
                .map_err(Into::into)
        });
    if result.is_err() {
        let _ = unlinkat(&dir, &temporary, AtFlags::empty());
    }
    result
}

fn encode(lines: &[Line]) -> io::Result<(&'static str, Vec<u8>)> {
    let synced = lines
        .first()
        .ok_or(ErrorKind::InvalidInput)?
        .start
        .is_some();
    if lines.len() > MAX_LINES || lines.iter().all(|line| line.value.trim().is_empty()) {
        return Err(ErrorKind::InvalidInput.into());
    }
    let mut text = Vec::new();
    for line in lines {
        if line.start.is_some() != synced
            || !valid_text(&line.value)
            || line.value.contains(['\n', '\r'])
        {
            return Err(ErrorKind::InvalidInput.into());
        }
        if let Some(ms) = line.start {
            write!(
                text,
                "[{:02}:{:02}.{:03}]",
                ms / 60_000,
                (ms / 1000) % 60,
                ms % 1000
            )?;
        }
        writeln!(text, "{}", line.value)?;
        if text.len() > MAX_BYTES {
            return Err(ErrorKind::InvalidInput.into());
        }
    }
    Ok((if synced { "lrc" } else { "txt" }, text))
}
