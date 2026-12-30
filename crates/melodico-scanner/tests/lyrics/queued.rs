use super::*;

#[tokio::test]
async fn disabling_lyrics_retracts_a_queued_instrumental_but_keeps_other_edits() {
    use melodico_scanner::{portable, sync};
    for independent in [false, true] {
        let (mut lib, id) = setup(true).await;
        cache(&lib, id, None, true).await;
        let album = lyrics::source(&lib.db, id).await.unwrap().album_id;
        if independent {
            let mut tx = lib.db.begin_write().await.unwrap();
            let mut state = portable::current(&mut tx, album).await.unwrap();
            state.pending = true;
            portable::save(&mut tx, album, &state).await.unwrap();
            tx.commit().await.unwrap();
        }
        let hidden = lib.data_dir().join("offline");
        fs::rename(lib.path("Collection"), &hidden).unwrap();
        flush(&lib.db, &lib.root, id).await.unwrap();
        assert_eq!(sync::recovery::pending(&lib.db).await.unwrap(), [album]);
        let stale = portable::current(lib.db.read().acquire().await.unwrap().as_mut(), album)
            .await
            .unwrap();
        settings::save(
            &lib.db,
            &[("storage.music.lyrics", json!("data").to_string())],
        )
        .await
        .unwrap();
        lib.db.close().await;
        lib.db = melodico_core::db::Db::open(lib.data_dir()).await.unwrap();
        fs::rename(&hidden, lib.path("Collection")).unwrap();
        let folder = settings::storage::Destination::Album;
        assert!(
            !sync::recovery::apply(&lib.db, &lib.root, album, stale, folder)
                .await
                .unwrap()
        );
        for pending in sync::recovery::pending(&lib.db).await.unwrap() {
            sync::recovery::retry(&lib.db, &lib.root, pending)
                .await
                .unwrap();
        }
        let path = lib.path("Collection/melodico.json");
        assert_eq!(path.exists(), independent);
        if independent {
            let document = melodico_core::collection::read_album(&fs::read(path).unwrap()).unwrap();
            assert!(document["tracks"][0]["lyrics"].is_null());
        }
        assert!(lyrics::source(&lib.db, id).await.unwrap().instrumental);
    }
}

#[tokio::test]
async fn a_successful_disc_probe_clears_the_access_warning_only() {
    use melodico_scanner::sync::recovery::clear_access_error;
    let (lib, id) = setup(false).await;
    cache(&lib, id, Some("Offline marker"), true).await;
    lib.rename(AUDIO, "Collection/disabled");
    assert!(!flush(&lib.db, &lib.root, id).await.unwrap());
    let failure = issues(&lib.db).await.unwrap().remove(0);
    assert!(failure.failure.is_some());
    clear_access_error(&lib.db, failure.album, std::path::Path::new("Collection"))
        .await
        .unwrap();
    assert!(issues(&lib.db).await.unwrap()[0].failure.is_some());
    clear_access_error(&lib.db, failure.album, &failure.folder)
        .await
        .unwrap();
    let pending = issues(&lib.db).await.unwrap().remove(0);
    assert!(pending.failure.is_none());
    assert_eq!(pending.kind, "lyrics_pending");
}

#[tokio::test]
async fn renaming_another_track_keeps_the_document_queued_when_lyrics_are_withdrawn() {
    use melodico_scanner::{portable, sync};
    let (lib, id) = setup(true).await;
    lib.add(
        "Collection/CD1/02.flac",
        445,
        2,
        &tags("Other", "Test", "Collection"),
    );
    lib.scan().await;
    let album = lyrics::source(&lib.db, id).await.unwrap().album_id;
    let mut tx = lib.db.begin_write().await.unwrap();
    let mut state = portable::current(&mut tx, album).await.unwrap();
    state.pending = true;
    portable::save(&mut tx, album, &state).await.unwrap();
    tx.commit().await.unwrap();
    sync::flush(&lib.db, &lib.root, album).await.unwrap();
    cache(&lib, id, None, true).await;
    let hidden = lib.data_dir().join("offline");
    fs::rename(lib.path("Collection"), &hidden).unwrap();
    flush(&lib.db, &lib.root, id).await.unwrap();
    fs::rename(hidden, lib.path("Collection")).unwrap();
    lib.rename("Collection/CD1/02.flac", "Collection/CD1/03.flac");
    lib.scan().await;
    settings::save(
        &lib.db,
        &[("storage.music.lyrics", json!("data").to_string())],
    )
    .await
    .unwrap();
    assert_eq!(sync::recovery::pending(&lib.db).await.unwrap(), [album]);
    sync::recovery::retry(&lib.db, &lib.root, album)
        .await
        .unwrap();
    let document = melodico_core::collection::read_album(
        &fs::read(lib.path("Collection/melodico.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(document["tracks"][1]["path"], "CD1/03.flac");
    assert!(document["tracks"][0]["lyrics"].is_null());
}
