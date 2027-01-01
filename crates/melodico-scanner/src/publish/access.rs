//! Keep a document within the collection and existing file permissions.
use std::{
    fs::{File, Metadata},
    io::{self, ErrorKind},
    os::unix::fs::MetadataExt,
};

use rustix::fs::{AtFlags, Mode, fchmod, fgetxattr, fgetxattr_query, statat};
use rustix::io::Errno;

const ACCESS_ACL: &str = "system.posix_acl_access";

fn acl_size(file: &File, name: &str) -> io::Result<Option<usize>> {
    match fgetxattr_query(file, name) {
        Ok(size) => Ok(Some(size)),
        Err(Errno::NODATA | Errno::NOTSUP) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn has_acl(dir: &File, name: &str) -> io::Result<bool> {
    Ok(acl_size(dir, name)?.is_some())
}

fn access_acl(file: &File) -> io::Result<Option<Vec<u8>>> {
    let Some(size) = acl_size(file, ACCESS_ACL)? else {
        return Ok(None);
    };
    let mut acl = vec![0; size];
    let len = fgetxattr(file, ACCESS_ACL, acl.as_mut_slice())?;
    acl.truncate(len);
    Ok(Some(acl))
}

// Group membership can grant read access (0640) or exclude a reader (0604).
// Changing the group in either case must not move that boundary.
fn restrict_group(mode: u32, staged_gid: u32, old_gid: u32) -> u32 {
    if staged_gid != old_gid && matches!(mode & 0o044, 0o040 | 0o004) {
        mode & !0o044
    } else {
        mode
    }
}

pub(super) struct DocumentAccess {
    mode: u32,
    uid: u32,
    gid: u32,
    acl: Option<Vec<u8>>,
}

impl DocumentAccess {
    pub(super) fn stage(
        folder: &File,
        name: &str,
        staged: &File,
        replacing: bool,
        inherited: bool,
    ) -> io::Result<Option<Self>> {
        let meta = staged.metadata()?;
        let mut mode = 0o644;
        // A default ACL can reduce to plain mode bits on a new file. The
        // staging directory retains the default even in that case.
        if inherited || has_acl(staged, ACCESS_ACL)? {
            mode &= meta.mode();
        }
        if replacing {
            let old = match statat(folder, name, AtFlags::SYMLINK_NOFOLLOW) {
                Err(Errno::NOENT) => return Err(ErrorKind::AlreadyExists.into()),
                result => result?,
            };
            mode = restrict_group(mode & old.st_mode, meta.gid(), old.st_gid);
        }
        // The service becomes the new owner. Group and other bits cannot
        // supply an owner's missing read permission after the exchange.
        if mode & 0o400 == 0 {
            return Err(Errno::ACCESS.into());
        }
        // Bypass the private service umask only on the staged descriptor.
        if meta.mode() & 0o777 != mode {
            fchmod(staged, Mode::from_raw_mode(mode))?;
        }
        if !replacing {
            return Ok(None);
        }
        Ok(Some(Self {
            mode,
            uid: meta.uid(),
            gid: meta.gid(),
            acl: access_acl(staged)?,
        }))
    }

    pub(super) fn check(&self, input: &File, meta: &Metadata) -> io::Result<()> {
        // With an ACL, the group bits are a mask. They cannot establish who
        // may read the file. Require the same entries and principal mapping.
        if self.acl != access_acl(input)?
            || (self.acl.is_some() && (self.uid != meta.uid() || self.gid != meta.gid()))
        {
            return Err(Errno::ACCESS.into());
        }
        if self.mode & !meta.mode() != 0
            || restrict_group(self.mode, self.gid, meta.gid()) != self.mode
        {
            return Err(ErrorKind::AlreadyExists.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
