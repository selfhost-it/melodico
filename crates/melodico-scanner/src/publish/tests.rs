use super::*;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use tempfile::tempdir;

const DOC: &[u8] = include_bytes!("../../../../docs/collection/examples/album.json");

#[test]
fn two_writers_cannot_clobber_a_new_file() {
    let root = tempdir().unwrap();
    let save = || write(root.path(), Path::new(""), Target::Metadata, DOC, None);
    std::thread::scope(|s| {
        let a = s.spawn(save);
        let b = s.spawn(save);
        let results = [a.join().unwrap(), b.join().unwrap()];
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    });
    let target = root.path().join(FILE_NAME);
    assert_eq!(fs::read(&target).unwrap(), DOC);
    fs::write(&target, b"external edit").unwrap();
    assert_eq!(
        write(
            root.path(),
            Path::new(""),
            Target::Metadata,
            DOC,
            Some(&covers::hash(DOC))
        )
        .unwrap_err()
        .kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(target).unwrap(), b"external edit");
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn full_disk_and_interrupted_staging_preserve_the_previous_document() {
    let root = tempdir().unwrap();
    let dir = File::open(root.path()).unwrap();
    let target = root.path().join(FILE_NAME);
    fs::write(&target, DOC).unwrap();
    for fail in [true, false] {
        let mut stage = Stage::create(&dir).unwrap();
        let result = stage.prepare(|_, f| {
            f.write_all(b"partial bytes")?;
            if fail {
                return Err(Errno::NOSPC.into());
            }
            Ok(())
        });
        assert_eq!(result.is_err(), fail);
        drop(stage);
        assert_eq!(fs::read(&target).unwrap(), DOC);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
    let next = include_bytes!("../../../../docs/collection/examples/discs.json");
    write(
        root.path(),
        Path::new(""),
        Target::Metadata,
        next,
        Some(&covers::hash(DOC)),
    )
    .unwrap();
    assert_eq!(fs::read(&target).unwrap(), next);
}

#[test]
fn refused_targets_and_invalid_documents_leave_audio_and_links_intact() {
    let root = tempdir().unwrap();
    let audio = root.path().join("song.flac");
    fs::write(&audio, b"audio").unwrap();
    symlink(&audio, root.path().join(FILE_NAME)).unwrap();
    symlink(root.path(), root.path().join("link")).unwrap();
    let save = |folder: &str, target, body: &[u8]| {
        write(root.path(), Path::new(folder), target, body, None)
    };
    assert!(save("", Target::Metadata, DOC).is_err());
    assert!(save("link", Target::Cover, b"picture").is_err());
    assert!(save("..", Target::Cover, b"picture").is_err());
    assert!(save("", Target::Lyrics("song.flac"), b"lyrics").is_err());
    assert!(save("", Target::Lyrics("../song.txt"), b"lyrics").is_err());
    assert!(save("", Target::Metadata, b"{}").is_err());
    assert_eq!(fs::read(audio).unwrap(), b"audio");
    assert!(root.path().join(FILE_NAME).is_symlink());
}

#[test]
fn an_existing_hard_link_is_not_a_managed_target() {
    let root = tempdir().unwrap();
    let source = root.path().join("original");
    fs::write(&source, DOC).unwrap();
    fs::hard_link(&source, root.path().join(FILE_NAME)).unwrap();
    let next = include_bytes!("../../../../docs/collection/examples/discs.json");
    assert!(
        write(
            root.path(),
            Path::new(""),
            Target::Metadata,
            next,
            Some(&covers::hash(DOC))
        )
        .is_err()
    );
    assert_eq!(fs::read(root.path().join(FILE_NAME)).unwrap(), DOC);
}

#[test]
fn undo_only_removes_the_expected_regular_cover() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let file = dir.join("cover.jpg");
    let other = dir.join("artist.jpg");
    let bytes = b"same bytes";
    let hash = covers::hash(bytes);
    let undo = || remove_cover(dir, Path::new(""), &hash);
    fs::write(&other, bytes).unwrap();
    symlink(&other, &file).unwrap();
    assert!(undo().is_err());
    assert!(file.is_symlink());
    fs::remove_file(&file).unwrap();
    fs::hard_link(&other, &file).unwrap();
    assert!(undo().is_err());
    assert!(file.exists());
    fs::remove_file(&file).unwrap();
    fs::write(&file, b"personal").unwrap();
    assert!(undo().is_err());
    assert_eq!(fs::read(&file).unwrap(), b"personal");
    fs::write(&file, bytes).unwrap();
    undo().unwrap();
    undo().unwrap();
    assert!(!file.exists());
    assert_eq!(fs::read(&other).unwrap(), bytes);
}

#[test]
fn rollback_retains_a_second_edit_in_the_recovery_directory() {
    let root = tempdir().unwrap();
    let dir = File::open(root.path()).unwrap();
    let mut stage = Stage::create(&dir).unwrap();
    stage.prepare(|_, f| f.write_all(b"first edit")).unwrap();
    stage.discard = false;
    let displaced = root.path().join(&stage.name).join("new");
    fs::write(root.path().join(FILE_NAME), b"second edit").unwrap();
    stage.rollback(FILE_NAME, 1024, &covers::hash(DOC)).unwrap();
    drop(stage);
    assert_eq!(
        fs::read(root.path().join(FILE_NAME)).unwrap(),
        b"first edit"
    );
    assert_eq!(fs::read(displaced).unwrap(), b"second edit");
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o7777
}

#[test]
fn document_modes_under_service_umask() {
    // Set the mask before the child starts, never in the shared test process.
    const CHILD: &str = "MELODICO_TEST_DOCUMENT_MODES";
    if std::env::var_os(CHILD).is_none() {
        let child = std::process::Command::new("sh")
            .args(["-c", r#"umask 077 && exec "$@""#, "sh"])
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "publish::tests::document_modes_under_service_umask",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&child.stdout);
        let err = String::from_utf8_lossy(&child.stderr);
        assert!(
            child.status.success() && out.contains("1 passed"),
            "{out}{err}"
        );
        return;
    }

    let book = include_bytes!("../../../../docs/collection/examples/audiobook.json");
    let profile=melodico_core::collection::encode_artist(&serde_json::json!({"id":"41e5cbaa-7032-48f6-85d5-de37d3816ecd","name":{"value":"Example","source":"tags"}})).unwrap();
    for (target, bytes) in [
        (Target::Metadata, DOC),
        (Target::Book, book.as_slice()),
        (Target::Artist, profile.as_slice()),
        (Target::Portrait, b"picture".as_slice()),
    ] {
        let root = tempdir().unwrap();
        let dir = root.path();
        let path = dir.join(target.name().unwrap());
        let save = |bytes: &[u8], expected: Option<&str>| {
            write(dir, Path::new(""), target, bytes, expected)
        };
        let hash = save(bytes, None).unwrap();
        let created = mode(&path);

        // A change in the serialized bytes exercises the exchange path.
        let updated = [bytes, b"\n"].concat();
        save(&updated, Some(&hash)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), updated);
        assert_eq!((created, mode(&path)), (0o644, 0o644));

        // Restricting one document must survive the next replacement.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        save(bytes, Some(&covers::hash(&updated))).unwrap();
        assert_eq!(mode(&path), 0o600);
    }

    let root = tempdir().unwrap();
    let dir = root.path();
    for target in [Target::Cover, Target::BookCover, Target::Lyrics("song.lrc")] {
        let path = dir.join(target.name().unwrap());
        write(dir, Path::new(""), target, b"example", None).unwrap();
        assert_eq!(mode(&path), 0o600);
        fs::remove_file(path).unwrap();
    }
    let private = dir.join("private");
    fs::write(&private, b"private").unwrap();
    assert_eq!(mode(&private), 0o600);
}

#[test]
fn replacing_a_document_keeps_narrower_modes_and_limits_write_access() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let path = dir.join(FILE_NAME);
    let next = include_bytes!("../../../../docs/collection/examples/discs.json");
    for (before, after) in [
        (0o600, 0o600),
        (0o640, 0o640),
        (0o666, 0o644),
        (0o444, 0o444),
    ] {
        fs::write(&path, DOC).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(before)).unwrap();
        write(
            dir,
            Path::new(""),
            Target::Metadata,
            next,
            Some(&covers::hash(DOC)),
        )
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), next);
        assert_eq!(mode(&path), after);
    }
}

#[test]
fn a_concurrent_permission_restriction_prevents_replacement() {
    let root = tempdir().unwrap();
    let dir = File::open(root.path()).unwrap();
    let path = root.path().join(FILE_NAME);
    fs::write(&path, DOC).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let target = Target::Metadata;
    let mut stage = Stage::create(&dir).unwrap();
    let next = include_bytes!("../../../../docs/collection/examples/discs.json");
    let required = stage
        .prepare(|staging_dir, file| {
            file.write_all(next)?;
            target.set_document_mode(&dir, staging_dir, file, true)
        })
        .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let result = stage.commit(
        target,
        Some(&covers::hash(DOC)),
        &covers::hash(next),
        required.as_ref(),
    );
    assert_eq!(result.unwrap_err().kind(), ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&path).unwrap(), DOC);
    assert_eq!(mode(&path), 0o600);
}
