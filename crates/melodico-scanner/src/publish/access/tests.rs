use super::*;
use crate::covers;
use crate::publish::{FILE_NAME, Stage, Target, write};
use rustix::fs::{XattrFlags, fsetxattr};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tempfile::tempdir;

const DOC: &[u8] = include_bytes!("../../../../../docs/collection/examples/album.json");

const DEFAULT: &str = "system.posix_acl_default";

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o7777
}

// Linux POSIX ACL xattrs store a version and little-endian tag/permission/id
// entries. Use a named reader to exercise the distinction between group and mask.
fn install_acl(fd: &File, attribute: &str, named: bool) -> bool {
    let mut value = 2_u32.to_le_bytes().to_vec();
    let mut entry = |tag: u16, permissions: u16, id: u32| {
        value.extend(tag.to_le_bytes());
        value.extend(permissions.to_le_bytes());
        value.extend(id.to_le_bytes());
    };
    entry(1, 7, u32::MAX); // owner
    if named {
        entry(2, 4, 12_345);
    }
    entry(4, 0, u32::MAX); // owning group
    if named {
        entry(16, 4, u32::MAX); // mask
    }
    entry(32, 0, u32::MAX); // others
    match fsetxattr(fd, attribute, &value, XattrFlags::empty()) {
        Err(Errno::NOTSUP) => false,
        result => {
            result.unwrap();
            true
        }
    }
}

#[test]
fn replacing_a_personal_acl_with_group_access_is_refused() {
    let root = tempdir().unwrap();
    let path = root.path().join(FILE_NAME);
    fs::write(&path, DOC).unwrap();
    let file = File::open(&path).unwrap();
    if !install_acl(&file, ACCESS_ACL, true) {
        return;
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let acl = access_acl(&file).unwrap().unwrap();
    let result = write(
        root.path(),
        Path::new(""),
        Target::Metadata,
        include_bytes!("../../../../../docs/collection/examples/discs.json"),
        Some(&covers::hash(DOC)),
    );
    assert_eq!(result.unwrap_err().kind(), ErrorKind::PermissionDenied);
    assert_eq!(fs::read(&path).unwrap(), DOC);
    let after = File::open(&path).unwrap();
    assert_eq!(access_acl(&after).unwrap(), Some(acl));
    assert_eq!(mode(&path), 0o640);
}

#[test]
fn inherited_permissions_bound_both_creation_and_replacement() {
    for named in [true, false] {
        let root = tempdir().unwrap();
        let dir = File::open(root.path()).unwrap();
        if !install_acl(&dir, DEFAULT, named) {
            return;
        }
        let path = root.path().join(FILE_NAME);
        let save = |bytes: &[u8], expected: Option<&str>| {
            write(
                root.path(),
                Path::new(""),
                Target::Metadata,
                bytes,
                expected,
            )
            .unwrap()
        };
        let hash = save(DOC, None);
        let acl = access_acl(&File::open(&path).unwrap()).unwrap();
        assert_eq!(acl.is_some(), named);
        assert_eq!(mode(&path), if named { 0o640 } else { 0o600 });
        save(&[DOC, b"\n"].concat(), Some(&hash));
        assert_eq!(mode(&path), if named { 0o640 } else { 0o600 });
        assert_eq!(access_acl(&File::open(path).unwrap()).unwrap(), acl);
    }
}

#[test]
fn group_changes_cannot_turn_an_exclusion_into_a_grant() {
    for bits in [0o640, 0o604] {
        assert_eq!(restrict_group(bits, 1, 1), bits);
        assert_eq!(restrict_group(bits, 1, 2), 0o600);
    }
    for bits in [0o644, 0o600] {
        assert_eq!(restrict_group(bits, 1, 2), bits);
    }
}

#[test]
fn a_stale_group_during_publication_keeps_the_original() {
    for bits in [0o640, 0o604] {
        let root = tempdir().unwrap();
        let dir = File::open(root.path()).unwrap();
        let path = root.path().join(FILE_NAME);
        fs::write(&path, DOC).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(bits)).unwrap();
        let mut stage = Stage::create(&dir).unwrap();
        let next = [DOC, b"\n"].concat();
        let target = Target::Metadata;
        let mut required = stage
            .prepare(|staging_dir, file| {
                use std::io::Write;
                file.write_all(&next)?;
                target.set_document_mode(&dir, staging_dir, file, true)
            })
            .unwrap()
            .unwrap();
        assert_eq!(required.mode, bits);
        // Model the stale GID without requiring chgrp privileges in the test.
        required.gid ^= 1;
        let result = stage.commit(
            target,
            Some(&covers::hash(DOC)),
            &covers::hash(&next),
            Some(&required),
        );
        assert_eq!(result.unwrap_err().kind(), ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), DOC);
        assert_eq!(mode(&path), bits);
    }
}

#[test]
fn an_owner_exclusion_prevents_publishing_an_unreadable_document() {
    let root = tempdir().unwrap();
    let dir = File::open(root.path()).unwrap();
    let path = root.path().join(FILE_NAME);
    fs::write(&path, DOC).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o044)).unwrap();
    // Check preparation directly, before the baseline read. In a shared
    // folder the service may have read access through group or other bits.
    let staged = tempfile::tempfile_in(root.path()).unwrap();
    let before = staged.metadata().unwrap().mode();
    let result = DocumentAccess::stage(&dir, FILE_NAME, &staged, true, false);
    assert!(matches!(result, Err(error) if error.kind() == ErrorKind::PermissionDenied));
    assert_eq!(staged.metadata().unwrap().mode(), before);
    assert_eq!(mode(&path), 0o044);
}
