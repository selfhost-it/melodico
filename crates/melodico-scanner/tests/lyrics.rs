mod common;
#[path = "lyrics/queued.rs"]
mod queued;
#[path = "lyrics/review.rs"]
mod review;
#[path = "lyrics/selection.rs"]
mod selection;
use common::{Lib, tags};
use melodico_core::{
    library::lyrics::{self, ResultKind},
    settings,
};
use melodico_scanner::lyrics::{export, flush, issues, parse, retry};
use serde_json::{Value, json};
use std::fs;

const AUDIO: &str = "Collection/CD1/01.flac";

async fn setup(metadata: bool) -> (Lib, i64) {
    let lib = Lib::new().await;
    lib.add(AUDIO, 330, 2, &tags("Example", "Test", "Collection"));
    lib.scan().await;
    settings::save(
        &lib.db,
        &[
            ("storage.music.lyrics", json!("album").to_string()),
            (
                "storage.music.metadata",
                json!(if metadata { "album" } else { "data" }).to_string(),
            ),
        ],
    )
    .await
    .unwrap();
    let id = lib.id(AUDIO).await;
    (lib, id)
}

async fn cache(lib: &Lib, id: i64, body: Option<&str>, pending: bool) {
    let source = lyrics::source(&lib.db, id).await.unwrap();
    let encoded = body.map(|text| serde_json::to_string(&parse(text)).unwrap());
    let kind = encoded
        .as_deref()
        .map_or(ResultKind::Instrumental, ResultKind::Found);
    assert!(
        lyrics::store(&lib.db, id, &source, kind, pending, None)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn portable_reference_has_its_own_date_and_preserves_disc_paths() {
    let (lib, id) = setup(true).await;
    cache(&lib, id, Some("[00:01.123]Sample"), true).await;
    assert!(flush(&lib.db, &lib.root, id).await.unwrap());
    let doc = fs::read_to_string(lib.path("Collection/melodico.json")).unwrap();
    let value: Value = serde_json::from_str(&doc).unwrap();
    let track = &value["tracks"][0];
    assert!(track["updatedAt"].is_null());
    let lyrics = &track["lyrics"];
    let stamp = lyrics["updatedAt"].as_str().unwrap();
    assert!(stamp.ends_with('Z'));
    assert_eq!(lyrics["durationMs"], 2000);
    assert_eq!(lyrics["synced"], "CD1/01.lrc");
    assert_eq!(lyrics["source"], "lrclib");
    assert_eq!(lyrics["sha256"].as_str().unwrap().len(), 64);
    assert!(!doc.contains("Sample"));
    let file = lib.path("Collection/CD1/01.lrc");
    assert_eq!(fs::read_to_string(&file).unwrap(), "[00:01.123]Sample\n");
    fs::remove_file(file).unwrap();
    assert!(export(&lib.db, &lib.root, id).await.unwrap());
    assert_eq!(
        fs::read_to_string(lib.path("Collection/melodico.json")).unwrap(),
        doc
    );
    assert!(!export(&lib.db, &lib.root, id).await.unwrap());
}

#[tokio::test]
async fn failed_creation_does_not_replace_an_unexpected_file_on_retry() {
    for change in [true, false] {
        let (lib, id) = setup(false).await;
        cache(&lib, id, Some("Sample"), true).await;
        lib.rename(AUDIO, "Collection/disabled");
        assert!(!flush(&lib.db, &lib.root, id).await.unwrap());
        let failures = issues(&lib.db).await.unwrap();
        assert_eq!(failures.len(), 1);
        assert!(failures[0].failure.is_some());
        assert_eq!(failures[0].folder.to_str(), Some("Collection/CD1"));
        assert!(lyrics::source(&lib.db, id).await.unwrap().body.is_some());
        lib.rename("Collection/disabled", AUDIO);
        let sidecar = lib.path(AUDIO).with_extension("txt");
        if change {
            fs::write(&sidecar, "Personal").unwrap();
        }
        let (a, b) = tokio::join!(retry(&lib.db, &lib.root), retry(&lib.db, &lib.root));
        a.unwrap();
        b.unwrap();
        let problems = issues(&lib.db).await.unwrap();
        if change {
            assert_eq!(problems[0].kind, "lyrics_changed");
            assert_eq!(fs::read_to_string(sidecar).unwrap(), "Personal");
        } else {
            assert!(problems.is_empty());
            assert_eq!(fs::read_to_string(sidecar).unwrap(), "Sample\n");
        }
        assert!(!lib.path("Collection/melodico.json").exists());
    }
}

#[tokio::test]
async fn empty_index_recovers_a_portable_instrumental_only_for_the_exact_recording() {
    let (lib, id) = setup(true).await;
    cache(&lib, id, None, true).await;
    assert!(flush(&lib.db, &lib.root, id).await.unwrap());
    assert!(!lib.path(AUDIO).with_extension("txt").exists());
    assert!(!lib.path(AUDIO).with_extension("lrc").exists());
    let other = Lib::new().await;
    let destination = other.path(AUDIO);
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    fs::copy(lib.path(AUDIO), &destination).unwrap();
    fs::copy(
        lib.path("Collection/melodico.json"),
        other.path("Collection/melodico.json"),
    )
    .unwrap();
    other.scan().await;
    let id = other.id(AUDIO).await;
    let old = lyrics::source(&other.db, id).await.unwrap();
    assert!(old.instrumental);
    // A watcher revisiting just this disc must still find the album's
    // declaration even though no LRC or plain text file exists.
    other.exec("DELETE FROM track_lyrics").await;
    for (folder, expected) in [("Collection/CD10", false), ("Collection/CD1", true)] {
        let scope = melodico_scanner::Scope::partial([folder.to_owned()]);
        melodico_scanner::scan_with(&other.db, &other.events, &other.root, &scope, None, &())
            .await
            .unwrap();
        assert_eq!(
            lyrics::source(&other.db, id).await.unwrap().instrumental,
            expected
        );
    }
    fs::remove_file(destination).unwrap();
    other.add(AUDIO, 620, 2, &tags("Example", "Test", "Collection"));
    other.retag(AUDIO, &tags("Example", "Test", "Collection"));
    other.scan().await;
    let current = lyrics::source(&other.db, id).await.unwrap();
    assert_ne!(current.fingerprint, old.fingerprint);
    assert!(!current.instrumental);
}

#[tokio::test]
async fn local_lines_and_their_attribution_survive_moving_only_the_album() {
    for (text, ext) in [("[00:00.329]A", "lrc"), ("A\n\nB", "txt")] {
        let (lib, id) = setup(true).await;
        cache(&lib, id, Some(text), true).await;
        assert!(flush(&lib.db, &lib.root, id).await.unwrap());
        let original = lyrics::source(&lib.db, id).await.unwrap();
        let other = Lib::new().await;
        let destination = other.path(AUDIO);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(lib.path(AUDIO), &destination).unwrap();
        fs::copy(
            lib.path(AUDIO).with_extension(ext),
            destination.with_extension(ext),
        )
        .unwrap();
        fs::copy(
            lib.path("Collection/melodico.json"),
            other.path("Collection/melodico.json"),
        )
        .unwrap();
        other.scan().await;
        let id = other.id(AUDIO).await;
        let copy = lyrics::source(&other.db, id).await.unwrap();
        assert_eq!(copy.origin.as_deref(), Some("lrclib"));
        assert_eq!(copy.body, original.body);
        assert_eq!(copy.updated_at, original.updated_at);
        fs::write(destination.with_extension(ext), "Manual").unwrap();
        let scope = melodico_scanner::Scope::partial(["Collection/CD1".to_owned()]);
        melodico_scanner::scan_with(&other.db, &other.events, &other.root, &scope, None, &())
            .await
            .unwrap();
        let edited = lyrics::source(&other.db, id).await.unwrap();
        assert_eq!(edited.origin.as_deref(), Some("album"));
        assert_ne!(edited.body, original.body);
        assert_eq!(other.scan().await.unchanged, 1);
        assert_eq!(
            lyrics::source(&other.db, id).await.unwrap().updated_at,
            edited.updated_at
        );
    }
}

#[tokio::test]
async fn duration_checks_use_the_original_timing_even_when_the_filename_is_unchanged() {
    let (lib, id) = setup(false).await;
    let path = lib.path(AUDIO).with_extension("lrc");
    fs::write(&path, "[00:00.123]Timed").unwrap();
    lib.scan().await;
    let original = lyrics::source(&lib.db, id).await.unwrap();
    assert_eq!(original.recorded_ms, Some(2000));
    fs::remove_file(lib.path(AUDIO)).unwrap();
    lib.add(AUDIO, 550, 4, &tags("Example", "Test", "Collection"));
    lib.scan().await;
    let updated = lyrics::source(&lib.db, id).await.unwrap();
    assert_eq!(updated.body, original.body);
    assert_eq!(updated.recorded_ms, original.recorded_ms);
    assert_eq!(issues(&lib.db).await.unwrap()[0].kind, "lyrics_timing");
    for delta in [-1001_i64, -1000, -999, 0, 999, 1000, 1001] {
        sqlx::query("UPDATE tracks SET duration_ms=? WHERE id=?")
            .bind(2000 + delta)
            .bind(id)
            .execute(lib.db.write())
            .await
            .unwrap();
        let problems = issues(&lib.db).await.unwrap();
        assert_eq!(problems.len(), usize::from(delta.unsigned_abs() > 1000));
    }
    assert_eq!(fs::read_to_string(path).unwrap(), "[00:00.123]Timed");
    cache(&lib, id, Some("Plain"), false).await;
    lib.exec("UPDATE tracks SET duration_ms=6000").await;
    assert!(issues(&lib.db).await.unwrap().is_empty());
}

#[tokio::test]
async fn repeated_legacy_recovery_is_offline_and_preserves_a_manual_edit() {
    use melodico_scanner::lyrics::recover_legacy;
    for cached in [false, true] {
        let (lib, id) = setup(false).await;
        if cached {
            cache(&lib, id, Some("Earlier"), false).await;
        }
        let legacy = tempfile::tempdir().unwrap();
        let file = legacy.path().join(AUDIO).with_extension("txt");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "Personal").unwrap();
        let run = || recover_legacy(&lib.db, &lib.root, legacy.path(), || false);
        run().await.unwrap();
        let before = lyrics::source(&lib.db, id).await.unwrap();
        assert_eq!(before.origin.as_deref(), Some("external"));
        assert!(before.body.unwrap().contains("Personal"));
        run().await.unwrap();
        assert_eq!(
            lyrics::source(&lib.db, id).await.unwrap().updated_at,
            before.updated_at
        );
        assert_eq!(lib.count("SELECT count(*) FROM track_lyrics").await, 1);
        assert_eq!(fs::read_to_string(&file).unwrap(), "Personal");
        assert!(!lib.path(AUDIO).with_extension("txt").exists());
        fs::remove_file(&file).unwrap();
        run().await.unwrap();
        assert_eq!(
            lyrics::source(&lib.db, id).await.unwrap().updated_at,
            before.updated_at
        );
    }
}

#[tokio::test]
async fn ambiguous_names_do_not_bind_a_transcript_to_two_recordings() {
    let (lib, id) = setup(false).await;
    fs::copy(lib.path(AUDIO), lib.path("Collection/CD1/01.FLAC")).unwrap();
    fs::write(lib.path(AUDIO).with_extension("txt"), "Ambiguous").unwrap();
    lib.scan().await;
    assert!(lyrics::source(&lib.db, id).await.unwrap().ambiguous);
    assert_eq!(issues(&lib.db).await.unwrap().len(), 2);
    lib.rename("Collection/CD1/01.FLAC", "Collection/CD1/02.flac");
    lib.scan().await;
    assert!(!lyrics::source(&lib.db, id).await.unwrap().ambiguous);
}

#[tokio::test]
async fn pending_text_and_its_original_timestamp_survive_a_restart() {
    let (mut lib, id) = setup(false).await;
    cache(&lib, id, Some("Offline marker"), true).await;
    lib.rename(AUDIO, "Collection/disabled");
    assert!(!flush(&lib.db, &lib.root, id).await.unwrap());
    let before = lyrics::source(&lib.db, id).await.unwrap();
    lib.db.close().await;
    lib.db = melodico_core::db::Db::open(lib.data_dir()).await.unwrap();
    let after = lyrics::source(&lib.db, id).await.unwrap();
    assert_eq!(before.updated_at, after.updated_at);
    assert_eq!(before.body, after.body);
    assert_eq!(issues(&lib.db).await.unwrap().len(), 1);
    lib.rename("Collection/disabled", AUDIO);
    retry(&lib.db, &lib.root).await.unwrap();
    assert_eq!(
        fs::read_to_string(lib.path(AUDIO).with_extension("txt")).unwrap(),
        "Offline marker\n"
    );
    assert!(issues(&lib.db).await.unwrap().is_empty());
}

#[tokio::test]
async fn scans_do_not_undo_the_pending_reference_after_the_file_was_saved() {
    use melodico_scanner::portable;
    let (lib, id) = setup(true).await;
    cache(&lib, id, Some("Earlier"), true).await;
    assert!(flush(&lib.db, &lib.root, id).await.unwrap());
    let album = lyrics::source(&lib.db, id).await.unwrap().album_id;
    let mut tx = lib.db.begin_write().await.unwrap();
    let mut state = portable::current(&mut tx, album).await.unwrap();
    let hash = "a".repeat(64);
    state.visible["tracks"][0]["lyrics"]["sha256"] = json!(hash);
    state.pending = true;
    portable::save(&mut tx, album, &state).await.unwrap();
    tx.commit().await.unwrap();
    lib.scan().await;
    let state = portable::current(lib.db.read().acquire().await.unwrap().as_mut(), album)
        .await
        .unwrap();
    assert_eq!(state.visible["tracks"][0]["lyrics"]["sha256"], hash);
}

#[tokio::test]
async fn exporting_an_instrumental_needs_both_destinations_and_is_idempotent() {
    let (lib, id) = setup(false).await;
    cache(&lib, id, None, false).await;
    assert!(!export(&lib.db, &lib.root, id).await.unwrap());
    assert!(!lib.path("Collection/melodico.json").exists());
    settings::save(
        &lib.db,
        &[("storage.music.metadata", json!("album").to_string())],
    )
    .await
    .unwrap();
    assert!(export(&lib.db, &lib.root, id).await.unwrap());
    assert!(!export(&lib.db, &lib.root, id).await.unwrap());
}

#[tokio::test]
async fn bulk_warnings_match_individual_path_ownership_checks() {
    let lib = Lib::new().await;
    for (n, title) in ["01", "02", "03", "04", "05"].iter().enumerate() {
        let hz = 300 + 20 * u32::try_from(n).unwrap();
        lib.add(
            &format!("Set/{title}.flac"),
            hz,
            1,
            &tags(title, "Test", "Set"),
        );
    }
    lib.scan().await;
    lib.exec(
        r"
      INSERT INTO album_documents(album_id,state) SELECT id,'{}' FROM albums;
      INSERT INTO track_lyrics(track_id,fingerprint,preferred_path)
        SELECT id,fingerprint,'Set/02.lrc' FROM tracks WHERE path='Set/01.flac';
      INSERT INTO lyrics_references(album_id,path,track_id)
        SELECT album_id,'03.txt',id FROM tracks WHERE path='Set/01.flac';
      UPDATE tracks SET path='Set/04.ogg' WHERE path='Set/05.flac';
    ",
    )
    .await;
    for count in [4, 2] {
        let expected = sqlx::query_scalar::<_, i64>("SELECT id FROM lyrics_ambiguous ORDER BY id")
            .fetch_all(lib.db.read())
            .await
            .unwrap();
        let mut actual: Vec<_> = issues(&lib.db)
            .await
            .unwrap()
            .into_iter()
            .filter(|item| item.kind == "lyrics_ambiguous")
            .map(|item| item.track)
            .collect();
        actual.sort_unstable();
        assert_eq!(expected.len(), count);
        assert_eq!(actual, expected);
        lib.exec("UPDATE tracks SET missing_since=1 WHERE path='Set/04.ogg'")
            .await;
    }
}
