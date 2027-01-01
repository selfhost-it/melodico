use crate::portable::{self, Document};
use rustix::fs::{
    Access, AtFlags, Dir, Mode, OFlags, RenameFlags, StatVfsMountFlags, accessat, fchmod, fstatvfs,
    mkdirat, openat, renameat_with, unlinkat,
};
use rustix::io::Errno;
use std::{fs::File, io, path::Path};

const BASE: &str = ".melodico/artists";

pub(crate) fn folder(uuid: &str) -> String {
    format!("{BASE}/{uuid}")
}

// Do not admit arbitrary hidden files (including our staging area) to
// watcher scans. Only an identity or one of its public files is relevant.
pub(crate) fn event(relative: &str) -> Option<String> {
    if matches!(relative, ".melodico" | BASE) {
        return Some(BASE.to_owned());
    }
    let rest = relative.strip_prefix(".melodico/artists/")?;
    let (uuid, leaf) = rest.split_once('/').unwrap_or((rest, ""));
    (valid(uuid) && matches!(leaf, "" | "artist.json" | "artist.jpg")).then(|| folder(uuid))
}

fn valid(uuid: &str) -> bool {
    uuid.len() == 36
        && uuid.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_digit() || matches!(b, b'a'..=b'f')
            }
        })
}

pub(crate) fn directories(root: &Path) -> io::Result<Vec<String>> {
    let dir = match portable::directory(root, Path::new(BASE)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        other => other?,
    };
    let mut uuids = Vec::new();
    for entry in Dir::read_from(&dir)? {
        let entry = entry?;
        if let Ok(name) = entry.file_name().to_str()
            && valid(name)
        {
            uuids.push(name.to_owned());
        }
    }
    Ok(uuids)
}

// Only adjust a fresh, unpredictable staging directory. Never chmod a
// pre-existing component, including one created by a concurrent publisher.
fn create_dir(parent: &File, name: &str, flags: OFlags) -> io::Result<()> {
    use crate::publish::has_acl;
    use std::os::unix::fs::MetadataExt;
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| io::ErrorKind::Other)?;
    let temp = format!(".melodico-{}.tmp", hex::encode(random));
    mkdirat(parent, &temp, Mode::from_raw_mode(0o755))?;
    let result = (|| -> io::Result<()> {
        let dir: File = openat(parent, &temp, flags, Mode::empty())?.into();
        if !has_acl(&dir, "system.posix_acl_default")? && !has_acl(&dir, "system.posix_acl_access")?
        {
            let setgid = dir.metadata()?.mode() & 0o2000;
            fchmod(&dir, Mode::from_raw_mode(0o755 | setgid))?;
        }
        renameat_with(parent, &temp, parent, name, RenameFlags::NOREPLACE)?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = unlinkat(parent, &temp, AtFlags::REMOVEDIR);
        if e.kind() != io::ErrorKind::AlreadyExists {
            return Err(e);
        }
    }
    parent.sync_all()
}

fn parent(root: &Path, uuid: &str, create: bool) -> io::Result<File> {
    if !valid(uuid) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut dir = portable::directory(root, Path::new(""))?;
    let flags = OFlags::CLOEXEC | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY;
    for name in [".melodico", "artists", uuid] {
        let fd = match openat(&dir, name, flags, Mode::empty()) {
            Err(Errno::NOENT) if !create => break,
            Err(Errno::NOENT) => {
                create_dir(&dir, name, flags)?;
                openat(&dir, name, flags, Mode::empty())?
            }
            result => result?,
        };
        dir = fd.into();
    }
    Ok(dir)
}

pub(crate) fn writable(root: &Path, uuid: &str) -> io::Result<()> {
    let dir = parent(root, uuid, false)?;
    accessat(
        &dir,
        ".",
        Access::WRITE_OK | Access::EXEC_OK,
        AtFlags::EACCESS,
    )?;
    if fstatvfs(&dir)?.f_flag.contains(StatVfsMountFlags::RDONLY) {
        return Err(Errno::ROFS.into());
    }
    Ok(())
}

pub(crate) fn ensure(root: &Path, uuid: &str) -> io::Result<()> {
    parent(root, uuid, true).map(drop)
}

pub(super) fn read(root: &Path, uuid: &str) -> io::Result<Document> {
    if !valid(uuid) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let dir = match portable::directory(root, Path::new(&folder(uuid))) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Document::Missing),
        result => result?,
    };
    Ok(portable::read_named(
        &dir,
        "artist.json",
        melodico_core::collection::read_artist,
    ))
}

// Fingerprint competing bytes independently from the approved baseline.
pub(super) fn competing(root: &Path, uuid: &str) -> Option<String> {
    let dir = portable::directory(root, Path::new(&folder(uuid))).ok()?;
    crate::publish::existing(
        &dir,
        "artist.json",
        melodico_core::collection::MAX_BYTES as u64,
    )
    .ok()
    .flatten()
}
