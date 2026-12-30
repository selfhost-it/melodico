use super::*;
use melodico_scanner::lyrics::selected;
use std::path::Path;

#[tokio::test]
async fn confirmed_plain_choice_survives_transfer_and_subsequent_corrections() {
    let (lib, id) = setup(true).await;
    let original = lib.path(AUDIO).with_extension("lrc");
    fs::write(&original, "[00:02]Original").unwrap();
    lib.scan().await;
    let source = lyrics::source(&lib.db, id).await.unwrap();
    let timed = selected(&lib.root, Path::new(AUDIO), None).unwrap();
    let plain = serde_json::to_string(&parse("New text")).unwrap();
    assert!(
        lyrics::store(
            &lib.db,
            id,
            &source,
            ResultKind::Found(&plain),
            true,
            Some(&timed.revision)
        )
        .await
        .unwrap()
    );
    assert!(flush(&lib.db, &lib.root, id).await.unwrap());
    let saved = lyrics::source(&lib.db, id).await.unwrap();
    let copy = Lib::new().await;
    fs::create_dir_all(copy.path("Collection/CD1")).unwrap();
    for path in [
        AUDIO,
        "Collection/CD1/01.txt",
        "Collection/CD1/01.lrc",
        "Collection/melodico.json",
    ] {
        fs::copy(lib.path(path), copy.path(path)).unwrap();
    }
    for server in [&lib, &copy] {
        server.scan().await;
        let id = server.id(AUDIO).await;
        let current = lyrics::source(&server.db, id).await.unwrap();
        assert_eq!(current.body, Some(plain.clone()));
        assert_eq!(current.origin.as_deref(), Some("lrclib"));
        assert_eq!(current.updated_at, saved.updated_at);
        assert_eq!(
            current.preferred_path.as_deref(),
            Some("Collection/CD1/01.txt")
        );
        fs::write(server.path(AUDIO).with_extension("txt"), "Manual").unwrap();
        server.scan().await;
        let edited = lyrics::source(&server.db, id).await.unwrap();
        assert_eq!(edited.origin.as_deref(), Some("album"));
        assert!(edited.body.unwrap().contains("Manual"));
        assert_eq!(
            fs::read_to_string(server.path(AUDIO).with_extension("lrc")).unwrap(),
            "[00:02]Original"
        );
    }
}

#[tokio::test]
async fn an_unchanged_reference_after_rename_cannot_undo_a_database_confirmation() {
    let (lib, id) = setup(true).await;
    cache(&lib, id, Some("[00:01]Earlier"), true).await;
    assert!(flush(&lib.db, &lib.root, id).await.unwrap());
    let renamed = "Collection/CD1/02.flac";
    lib.rename(AUDIO, renamed);
    lib.scan().await;
    let source = lyrics::source(&lib.db, id).await.unwrap();
    assert_eq!(
        source.preferred_path.as_deref(),
        Some("Collection/CD1/01.lrc")
    );
    let linked = selected(
        &lib.root,
        Path::new(renamed),
        source.preferred_path.as_deref().map(Path::new),
    )
    .unwrap();
    assert!(linked.revision.starts_with("linked:"));
    let new = serde_json::to_string(&parse("[00:02]New")).unwrap();
    assert!(
        lyrics::store(
            &lib.db,
            id,
            &source,
            ResultKind::Found(&new),
            false,
            Some(&linked.revision)
        )
        .await
        .unwrap()
    );
    lib.scan().await;
    let confirmed = lyrics::source(&lib.db, id).await.unwrap();
    assert_eq!(confirmed.body, Some(new));
    fs::write(lib.path(AUDIO).with_extension("lrc"), "[00:01]Manual").unwrap();
    lib.scan().await;
    let edited = lyrics::source(&lib.db, id).await.unwrap();
    assert!(edited.body.unwrap().contains("Manual"));
}

#[tokio::test]
async fn name_collisions_follow_audio_changes_without_needing_a_text_file() {
    let (lib, id) = setup(false).await;
    let duplicate = "Collection/CD1/01.FLAC";
    let moved = "Collection/CD1/01.other.FLAC";
    fs::copy(lib.path(AUDIO), lib.path(duplicate)).unwrap();
    lib.scan().await;
    let other = lib.id(duplicate).await;
    assert!(lyrics::source(&lib.db, id).await.unwrap().ambiguous);
    assert!(lyrics::source(&lib.db, other).await.unwrap().ambiguous);
    assert_eq!(issues(&lib.db).await.unwrap().len(), 2);
    assert_eq!(lib.count("SELECT count(*) FROM track_lyrics").await, 0);
    lib.rename(duplicate, moved);
    lib.scan().await;
    assert_eq!(lib.id(moved).await, other);
    for track in [id, other] {
        let source = lyrics::source(&lib.db, track).await.unwrap();
        assert!(!source.ambiguous);
        assert!(source.searchable());
        assert!(!source.instrumental && !source.waiting);
    }
    assert!(issues(&lib.db).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_existing_pending_write_waits_for_a_unique_name() {
    let (lib, id) = setup(false).await;
    cache(&lib, id, Some("Pending"), true).await;
    let conflict = "Collection/CD1/01.FLAC";
    fs::copy(lib.path(AUDIO), lib.path(conflict)).unwrap();
    lib.scan().await;
    let file = lib.path(AUDIO).with_extension("txt");
    retry(&lib.db, &lib.root).await.unwrap();
    assert!(!file.exists());
    lib.rename(conflict, "Collection/CD1/02.flac");
    lib.scan().await;
    retry(&lib.db, &lib.root).await.unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), "Pending\n");
}

async fn fail_before_publication(lib: &Lib, id: i64) {
    lib.rename(AUDIO, "Collection/disabled");
    assert!(!flush(&lib.db, &lib.root, id).await.unwrap());
    lib.rename("Collection/disabled", AUDIO);
    assert_eq!(issues(&lib.db).await.unwrap()[0].kind, "lyrics_pending");
}

#[tokio::test]
async fn pending_lyrics_keep_original_timing_across_replacement_with_either_artist_tag() {
    for album_only in [false, true] {
        let (lib, id) = setup(false).await;
        let mut original = tags("Example", "Test", "Collection");
        if album_only {
            original.artist = None;
            original.album_artist = Some("Test".to_owned());
            lib.retag(AUDIO, &original);
            lib.scan().await;
        }
        cache(&lib, id, Some("[00:00.900]Pending"), true).await;
        fail_before_publication(&lib, id).await;
        let before = lyrics::source(&lib.db, id).await.unwrap();
        assert_eq!(before.artist.as_deref(), Some("Test"));
        fs::remove_file(lib.path(AUDIO)).unwrap();
        lib.add(AUDIO, 440, 4, &original);
        lib.scan().await;
        let after = lyrics::source(&lib.db, id).await.unwrap();
        assert_ne!(before.fingerprint, after.fingerprint);
        assert!(after.body.is_some());
        assert_eq!(before.body, after.body);
        assert_eq!(before.updated_at, after.updated_at);
        assert_eq!(after.recorded_ms, Some(2000));
        assert_eq!(after.duration_ms, 4000);
        retry(&lib.db, &lib.root).await.unwrap();
        assert_eq!(
            fs::read_to_string(lib.path(AUDIO).with_extension("lrc")).unwrap(),
            "[00:00.900]Pending\n"
        );
        assert_eq!(issues(&lib.db).await.unwrap()[0].kind, "lyrics_timing");
    }
}

#[tokio::test]
async fn a_pending_creation_follows_a_rename_of_the_same_recording() {
    let (lib, id) = setup(false).await;
    cache(&lib, id, Some("Plain"), true).await;
    fail_before_publication(&lib, id).await;
    let before = lyrics::source(&lib.db, id).await.unwrap();
    let renamed = "Collection/CD1/02.flac";
    lib.rename(AUDIO, renamed);
    lib.scan().await;
    let after = lyrics::source(&lib.db, id).await.unwrap();
    assert_eq!(after.path, renamed);
    assert_eq!(after.fingerprint, before.fingerprint);
    assert_eq!(after.body, before.body);
    retry(&lib.db, &lib.root).await.unwrap();
    assert_eq!(
        fs::read_to_string(lib.path(renamed).with_extension("txt")).unwrap(),
        "Plain\n"
    );
    assert!(!lib.path(AUDIO).with_extension("txt").exists());
    assert!(issues(&lib.db).await.unwrap().is_empty());
}

#[tokio::test]
async fn neither_a_move_nor_a_recording_change_transfers_permission_to_replace_a_file() {
    for renamed in [true, false] {
        let (lib, id) = setup(false).await;
        let old = lib.path(AUDIO).with_extension("txt");
        fs::write(&old, "Earlier").unwrap();
        lib.scan().await;
        let source = lyrics::source(&lib.db, id).await.unwrap();
        let file = selected(&lib.root, Path::new(AUDIO), None).unwrap();
        let approved = serde_json::to_string(&parse("Approved")).unwrap();
        assert!(
            lyrics::store(
                &lib.db,
                id,
                &source,
                ResultKind::Found(&approved),
                true,
                Some(&file.revision)
            )
            .await
            .unwrap()
        );
        fail_before_publication(&lib, id).await;
        let target = if renamed {
            let new = "Collection/CD1/02.flac";
            lib.rename(AUDIO, new);
            let target = lib.path(new).with_extension("txt");
            fs::copy(&old, &target).unwrap();
            target
        } else {
            fs::remove_file(lib.path(AUDIO)).unwrap();
            lib.add(AUDIO, 440, 4, &tags("Example", "Test", "Collection"));
            old
        };
        lib.scan().await;
        retry(&lib.db, &lib.root).await.unwrap();
        assert_eq!(fs::read_to_string(target).unwrap(), "Earlier");
        assert_eq!(
            lyrics::source(&lib.db, id).await.unwrap().body,
            Some(approved)
        );
        assert_eq!(issues(&lib.db).await.unwrap()[0].kind, "lyrics_changed");
    }
}
