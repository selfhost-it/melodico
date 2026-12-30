use super::*;
use melodico_scanner::lyrics::selected;
use std::path::Path;

const DOCUMENT: &str = "Collection/melodico.json";

async fn earlier_version() -> (Lib, i64) {
    let (lib, id) = setup(true).await;
    cache(&lib, id, Some("[00:01]Earlier"), true).await;
    assert!(flush(&lib.db, &lib.root, id).await.unwrap());
    (lib, id)
}

async fn confirm(lib: &Lib, id: i64, text: &str, album: bool) -> lyrics::Source {
    let before = lyrics::source(&lib.db, id).await.unwrap();
    let file = selected(
        &lib.root,
        Path::new(AUDIO),
        before.preferred_path.as_deref().map(Path::new),
    )
    .unwrap();
    let body = serde_json::to_string(&parse(text)).unwrap();
    assert!(
        lyrics::store(
            &lib.db,
            id,
            &before,
            ResultKind::Found(&body),
            album,
            Some(&file.revision)
        )
        .await
        .unwrap()
    );
    if album {
        assert!(flush(&lib.db, &lib.root, id).await.unwrap());
    }
    lyrics::source(&lib.db, id).await.unwrap()
}

#[tokio::test]
async fn the_earlier_document_cannot_undo_a_confirmed_plain_file() {
    let (lib, id) = earlier_version().await;
    let document = fs::read(lib.path(DOCUMENT)).unwrap();
    settings::save(
        &lib.db,
        &[("storage.music.metadata", json!("data").to_string())],
    )
    .await
    .unwrap();
    let saved = confirm(&lib, id, "Preferred", true).await;
    let txt = lib.path(AUDIO).with_extension("txt");
    assert_eq!(fs::read_to_string(&txt).unwrap(), "Preferred\n");
    for _ in 0..2 {
        lib.scan().await;
        let scanned = lyrics::source(&lib.db, id).await.unwrap();
        assert_eq!(scanned.body, saved.body);
        assert_eq!(scanned.origin, saved.origin);
        assert_eq!(scanned.updated_at, saved.updated_at);
        assert_eq!(
            scanned.preferred_path.as_deref(),
            Some("Collection/CD1/01.txt")
        );
    }
    fs::write(&txt, "Correction").unwrap();
    for _ in 0..2 {
        lib.scan().await;
        let edited = lyrics::source(&lib.db, id).await.unwrap();
        assert!(edited.body.unwrap().contains("Correction"));
        assert_eq!(edited.origin.as_deref(), Some("album"));
    }
    assert_eq!(fs::read(lib.path(DOCUMENT)).unwrap(), document);
    assert_eq!(
        fs::read_to_string(lib.path(AUDIO).with_extension("lrc")).unwrap(),
        "[00:01.000]Earlier\n"
    );
}

#[tokio::test]
async fn a_newer_dated_document_can_change_the_preferred_filename() {
    let (lib, id) = earlier_version().await;
    settings::save(
        &lib.db,
        &[("storage.music.metadata", json!("data").to_string())],
    )
    .await
    .unwrap();
    confirm(&lib, id, "Preferred", true).await;
    // Simulate an older server copy. Include different fractional precision.
    lib.exec("UPDATE track_lyrics SET updated_at='2001-01-01T10:00:00Z'")
        .await;
    let path = lib.path(DOCUMENT);
    let mut doc: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    doc["tracks"][0]["lyrics"]["updatedAt"] = json!("2001-01-01T10:00:00.001Z");
    fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
    let audio = fs::File::open(lib.path(AUDIO)).unwrap();
    let modified = audio.metadata().unwrap().modified().unwrap();
    audio
        .set_modified(modified + std::time::Duration::from_secs(5))
        .unwrap();
    lib.scan().await;
    let current = lyrics::source(&lib.db, id).await.unwrap();
    assert_eq!(
        current.preferred_path.as_deref(),
        Some("Collection/CD1/01.lrc")
    );
    assert_eq!(
        current.updated_at.as_deref(),
        Some("2001-01-01T10:00:00.001Z")
    );
    assert!(current.body.unwrap().contains("Earlier"));
}

#[tokio::test]
async fn renaming_after_confirmation_retains_the_database_copy_and_tracks_later_edits() {
    for scan_first in [false, true] {
        let (lib, id) = earlier_version().await;
        if scan_first {
            lib.scan().await;
        }
        settings::save(
            &lib.db,
            &[("storage.music.lyrics", json!("data").to_string())],
        )
        .await
        .unwrap();
        let confirmed = confirm(&lib, id, "[00:02]Confirmed", false).await;
        let new = "Collection/CD1/02.flac";
        lib.rename(AUDIO, new);
        for _ in 0..2 {
            lib.scan().await;
            let stored = lyrics::source(&lib.db, id).await.unwrap();
            assert_eq!(stored.body, confirmed.body);
            assert_eq!(stored.updated_at, confirmed.updated_at);
            assert_eq!(
                stored.preferred_path.as_deref(),
                Some("Collection/CD1/01.lrc")
            );
            assert!(stored.baseline.is_some());
            assert_eq!(
                lib.count("SELECT replace_confirmed FROM track_lyrics")
                    .await,
                0
            );
        }
        fs::write(lib.path(AUDIO).with_extension("lrc"), "[00:01]Correction").unwrap();
        lib.scan().await;
        let corrected = lyrics::source(&lib.db, id).await.unwrap();
        assert_eq!(corrected.origin.as_deref(), Some("album"));
        assert!(corrected.body.unwrap().contains("Correction"));
        assert!(!lib.path(new).with_extension("lrc").exists());
    }
}

#[tokio::test]
async fn renaming_an_album_keeps_the_selected_transcript() {
    use std::os::unix::fs::PermissionsExt;
    let (writer, id) = earlier_version().await;
    let choice = confirm(&writer, id, "Preferred", true).await;
    let reader = Lib::new().await;
    fs::create_dir_all(reader.path("Collection/CD1")).unwrap();
    for path in [
        DOCUMENT,
        AUDIO,
        "Collection/CD1/01.txt",
        "Collection/CD1/01.lrc",
    ] {
        fs::copy(writer.path(path), reader.path(path)).unwrap();
        fs::set_permissions(reader.path(path), fs::Permissions::from_mode(0o444)).unwrap();
    }
    reader.scan().await;
    let id = reader.id(AUDIO).await;
    let before = lyrics::source(&reader.db, id).await.unwrap();
    assert_eq!(before.body, choice.body);
    assert_eq!(
        before.preferred_path.as_deref(),
        Some("Collection/CD1/01.txt")
    );
    reader.rename("Collection", "Moved");
    assert_eq!(reader.scan().await.moved, 1);
    let after = lyrics::source(&reader.db, id).await.unwrap();
    assert_eq!(after.body, choice.body);
    assert_eq!(after.origin, choice.origin);
    assert_eq!(after.updated_at, choice.updated_at);
    assert_eq!(after.preferred_path.as_deref(), Some("Moved/CD1/01.txt"));
    reader.rename("Moved/CD1/01.flac", "Moved/CD1/02.flac");
    assert_eq!(reader.scan().await.moved, 1);
    let renamed = lyrics::source(&reader.db, id).await.unwrap();
    assert_eq!(renamed.preferred_path, after.preferred_path);
    assert_eq!(renamed.body, choice.body);
    assert_eq!(renamed.updated_at, choice.updated_at);
}

#[tokio::test]
async fn a_reused_audio_name_cannot_borrow_another_tracks_transcript() {
    let (writer, id) = earlier_version().await;
    let choice = lyrics::source(&writer.db, id).await.unwrap();
    let renamed = "Collection/CD1/02.flac";
    writer.rename(AUDIO, renamed);
    writer.scan().await;
    let value: Value = serde_json::from_slice(&fs::read(writer.path(DOCUMENT)).unwrap()).unwrap();
    assert_eq!(value["tracks"][0]["path"], "CD1/02.flac");
    assert_eq!(value["tracks"][0]["lyrics"]["synced"], "CD1/01.lrc");
    let reader = Lib::new().await;
    reader.add(AUDIO, 620, 2, &tags("Other", "New", "Different album"));
    for path in [DOCUMENT, renamed, "Collection/CD1/01.lrc"] {
        fs::copy(writer.path(path), reader.path(path)).unwrap();
    }
    reader.scan().await;
    let track = reader.id(renamed).await;
    let other = reader.id(AUDIO).await;
    let matching = lyrics::source(&reader.db, track).await.unwrap();
    let wrong = lyrics::source(&reader.db, other).await.unwrap();
    assert_eq!(matching.body, choice.body);
    assert!(!matching.ambiguous);
    assert!(wrong.body.is_none());
    assert!(wrong.ambiguous);
    let problems = issues(&reader.db).await.unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].track, other);
    assert_eq!(problems[0].kind, "lyrics_ambiguous");

    // Neither a retry nor an explicit export may publish under this name.
    settings::save(
        &reader.db,
        &[("storage.music.lyrics", json!("album").to_string())],
    )
    .await
    .unwrap();
    cache(&reader, other, Some("Queued"), true).await;
    retry(&reader.db, &reader.root).await.unwrap();
    let reserved = reader.path(AUDIO).with_extension("lrc");
    assert_eq!(
        fs::read_to_string(&reserved).unwrap(),
        "[00:01.000]Earlier\n"
    );
    fs::remove_file(reserved).unwrap();
    cache(&reader, other, Some("Stored"), false).await;
    assert!(!export(&reader.db, &reader.root, other).await.unwrap());
    assert!(!reader.path(AUDIO).with_extension("txt").exists());
    reader.rename(AUDIO, "Collection/CD1/03.flac");
    reader.scan().await;
    assert!(!lyrics::source(&reader.db, other).await.unwrap().ambiguous);
    assert!(export(&reader.db, &reader.root, other).await.unwrap());
    assert_eq!(
        fs::read_to_string(reader.path("Collection/CD1/03.txt")).unwrap(),
        "Stored\n"
    );
}

#[tokio::test]
async fn a_selection_also_reserves_its_filename_without_an_album_document() {
    let (lib, id) = setup(false).await;
    fs::write(lib.path(AUDIO).with_extension("lrc"), "[00:01]Earlier").unwrap();
    let choice = confirm(&lib, id, "Preferred", true).await;
    let renamed = "Collection/CD1/02.flac";
    lib.rename(AUDIO, renamed);
    lib.scan().await;
    fs::remove_file(lib.path(AUDIO).with_extension("lrc")).unwrap();
    lib.add(AUDIO, 620, 2, &tags("Other", "New", "Collection"));
    lib.scan().await;
    assert!(!lib.path(DOCUMENT).exists());
    let original = lyrics::source(&lib.db, id).await.unwrap();
    assert_eq!(original.body, choice.body);
    assert!(!original.ambiguous);
    let incoming = lyrics::source(&lib.db, lib.id(AUDIO).await).await.unwrap();
    assert!(incoming.ambiguous);
    assert!(incoming.body.is_none());
}

#[path = "renumbering.rs"]
mod renumbering;
