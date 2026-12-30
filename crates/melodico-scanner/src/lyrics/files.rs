use super::{Line, MAX_BYTES, MAX_LINES, parse, valid_text};
use crate::{
    covers,
    publish::{self, Target},
};
use rustix::fs::{AtFlags, Mode, OFlags, open, openat, statat};
use rustix::io::Errno;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Component, Path};

// The music root may be a symlink. The separate mirror must remain symlink-free
// after startup too, including every ancestor. Walk it by descriptor on each use.
pub(super) fn mirror_root(root: &Path) -> io::Result<File> {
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
}

/// Never follow links below either root.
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
        Location::MirrorRead => mirror_root(root)?.into(),
    };
    for part in parent {
        folder = openat(&folder, part, flags | OFlags::NOFOLLOW, Mode::empty())?;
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
    sidecar(root, relative_audio).map(|file| file.lines)
}

pub fn read_mirror(root: &Path, relative_audio: &Path) -> Option<Vec<Line>> {
    mirror_sidecar(root, relative_audio).map(|file| file.lines)
}

pub fn mirror_sidecar(root: &Path, audio: &Path) -> Option<Sidecar> {
    let mut file = read(root, audio, Location::MirrorRead)?;
    file.revision.insert_str(0, "external:");
    Some(file)
}

pub struct Sidecar {
    pub lines: Vec<Line>,
    /// Extension and digest of the original bytes, including whitespace and LRC headers.
    pub revision: String,
}

impl Sidecar {
    /// A rename can turn a same-name file into a linked reference or back.
    /// Ignore that distinction for reads only. Publication and preview checks
    /// compare the full revision, including the read-only marker.
    pub fn matches_baseline(&self, baseline: Option<&str>) -> bool {
        fn identity(revision: &str) -> &str {
            revision.strip_prefix("linked:").unwrap_or(revision)
        }
        baseline.is_some_and(|old| identity(old) == identity(&self.revision))
    }
}

pub fn sidecar(root: &Path, audio: &Path) -> Option<Sidecar> {
    read(root, audio, Location::Music)
}

/// A confirmed selection may coexist with the original LRC. A reference left
/// under an earlier audio filename is a read source only. Never reuse its
/// digest as permission to overwrite a file at the new location.
pub fn selected(root: &Path, audio: &Path, preferred: Option<&Path>) -> Option<Sidecar> {
    preferred
        .and_then(|path| explicit(root, audio, path))
        .or_else(|| sidecar(root, audio))
}

/// Read this reference only. A reserved basename must never be tried as a fallback.
pub fn explicit(root: &Path, audio: &Path, path: &Path) -> Option<Sidecar> {
    let mut file = referenced(root, path)?;
    if path.with_extension("") != audio.with_extension("") {
        file.revision.insert_str(0, "linked:");
    }
    Some(file)
}

fn read(root: &Path, relative_audio: &Path, location: Location) -> Option<Sidecar> {
    let (dir, name) = directory(root, relative_audio, location).ok()?;
    ["lrc", "txt"].into_iter().find_map(|ext| {
        let candidate = Path::new(name).with_extension(ext);
        parse_file(&dir, candidate.as_os_str(), ext)
    })
}

fn referenced(root: &Path, path: &Path) -> Option<Sidecar> {
    let ext = path.extension()?.to_str()?;
    if !matches!(ext, "lrc" | "txt")
        || path
            .iter()
            .any(|name| name.as_encoded_bytes().starts_with(b"."))
    {
        return None;
    }
    let (dir, name) = directory(root, path, Location::Music).ok()?;
    parse_file(&dir, name, ext)
}

fn parse_file(dir: &File, name: &OsStr, ext: &str) -> Option<Sidecar> {
    let file = regular(dir, name).ok()?;
    let mut text = String::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .ok()?;
    let lines = parse(&text);
    (!lines.is_empty()).then(|| Sidecar {
        lines,
        revision: format!("{ext}:{}", covers::hash(text.as_bytes())),
    })
}

/// Add a new sidecar in an existing music folder, preserving any local transcript.
pub fn write_sidecar(root: &Path, relative_audio: &Path, lines: &[Line]) -> io::Result<()> {
    publish_sidecar(root, relative_audio, lines, None).map(|_| ())
}

/// Only the visible file shown for confirmation may be replaced. If the result
/// uses a different extension, create that file only and retain the original.
pub(super) fn publish_sidecar(
    root: &Path,
    audio: &Path,
    lines: &[Line],
    baseline: Option<&str>,
) -> io::Result<String> {
    let (extension, text) = encode(lines)?;
    let (dir, name) = directory(root, audio, Location::Music)?;
    let target = Path::new(name).with_extension(extension);
    let name = target.to_str().ok_or(ErrorKind::InvalidInput)?;
    let next = covers::hash(&text);
    if let Some(revision) = baseline {
        let (ext, _) = revision.split_once(':').ok_or(ErrorKind::InvalidInput)?;
        let current =
            referenced(root, &audio.with_extension(ext)).ok_or(ErrorKind::AlreadyExists)?;
        if revision != current.revision {
            return Err(ErrorKind::AlreadyExists.into());
        }
    } else {
        for ext in ["lrc", "txt"] {
            let path = target.with_extension(ext);
            match statat(&dir, &path, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(_) => return Err(ErrorKind::AlreadyExists.into()),
                Err(Errno::NOENT) => {}
                Err(err) => return Err(err.into()),
            }
        }
    }
    let expected = baseline
        .and_then(|s| s.split_once(':'))
        .and_then(|(ext, hash)| (ext == extension).then_some(hash));
    publish::write(
        root,
        audio.parent().ok_or(ErrorKind::InvalidInput)?,
        Target::Lyrics(name),
        &text,
        expected,
    )?;
    Ok(next)
}

pub fn encode(lines: &[Line]) -> io::Result<(&'static str, Vec<u8>)> {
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
