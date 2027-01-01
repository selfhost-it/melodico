use super::*;

#[tokio::test]
async fn choosing_a_provider_preserves_both_disputed_biographies_even_on_a_full_save() {
    let lib = Lib::new().await;
    for (n, album) in (1..).zip(["A", "B"]) {
        lib.add(
            &format!("{album}/1.flac"),
            440 + n,
            1,
            &tags("Sea", "Paper Coast", album),
        );
        disk_profile(&lib, album, album, Some("2020-03-03T00:00:00Z"));
    }
    lib.scan().await;
    settings::save(
        &lib.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    let id = main(&lib).await;
    selected(&lib, id, 901, "2024-01-03T00:00:00Z").await;
    assert_eq!(issues(&lib).await, ["artist_profile"]);
    for folder in ["A", "B"] {
        let album: i64 = sqlx::query_scalar(
            "SELECT a.id FROM albums a JOIN folders f ON a.folder_id=f.id WHERE f.path=?",
        )
        .bind(folder)
        .fetch_one(lib.db.read())
        .await
        .unwrap();
        let mut tx = lib.db.begin_write().await.unwrap();
        let before = melodico_scanner::portable::current(&mut tx, album)
            .await
            .unwrap();
        melodico_scanner::sync::imported(&mut tx, album, before, "2024-01-04T00:00:00Z", None)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        melodico_scanner::sync::flush(&lib.db, &lib.root, album)
            .await
            .unwrap();
        assert_eq!(
            document(&lib, folder)["artist"]["biography"]["value"],
            folder
        );
    }
}

#[tokio::test]
async fn first_export_reads_the_latest_profile_after_an_internal_album_save() {
    use melodico_scanner::portable;
    let lib = Lib::new().await;
    lib.add("One/1.flac", 440, 1, &tags("Sea", "Paper Coast", "One"));
    lib.scan().await;
    let id = main(&lib).await;
    let album = lib.count("SELECT id FROM albums WHERE track_count>0").await;
    selected(&lib, id, 900, "2024-01-03T00:00:00Z").await;
    let mut tx = lib.db.begin_write().await.unwrap();
    let before = portable::current(&mut tx, album).await.unwrap();
    assert!(before.visible["artist"].get("deezerId").is_none());
    portable::save(&mut tx, album, &before).await.unwrap();
    tx.commit().await.unwrap();
    settings::save(
        &lib.db,
        &[Category::ArtistMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    selected(&lib, id, 901, "2024-01-04T00:00:00Z").await;
    settings::save(
        &lib.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    let current = portable::current(lib.db.read().acquire().await.unwrap().as_mut(), album)
        .await
        .unwrap();
    assert_eq!(
        current.visible["artist"]["id"],
        before.visible["artist"]["id"]
    );
    let profile = shared(&lib, id).await;
    assert_eq!(current.visible["artist"], json!({"id":profile["id"]}));
    assert_eq!(profile["deezerId"]["value"], 901);
    assert_eq!(profile["updatedAt"], "2024-01-04T00:00:00Z");
}

#[tokio::test]
async fn retry_compares_a_concurrent_biography_even_without_an_album_edit() {
    use melodico_scanner::sync::recovery;
    for title in [false, true] {
        let lib = Lib::new().await;
        lib.add("A/1.flac", 440, 1, &tags("Sea", "Paper Coast", "A"));
        disk_profile(&lib, "A", "Before", Some("2020-03-03T00:00:00Z"));
        let portrait = lib.path("A/artist.jpg");
        synthlib::image::write("#a02020", &portrait).unwrap();
        lib.scan().await;
        settings::save(
            &lib.db,
            &[Category::MusicMetadata.setting(Destination::Album)],
        )
        .await
        .unwrap();
        let id = main(&lib).await;
        let album = lib.count("SELECT id FROM albums WHERE track_count>0").await;
        lib.rename("A", "../offline");
        selected(&lib, id, 901, "2024-01-03T00:00:00Z").await;
        legacy_pending(&lib, album).await;
        lib.rename("../offline", "A");
        let mut doc = document(&lib, "A");
        if title {
            doc["album"]["title"] = json!({"value":"External title","source":"manual"});
        }
        doc["artist"]["biography"]["value"] = json!("External text");
        fs::write(lib.path("A/melodico.json"), doc.to_string()).unwrap();
        recovery::retry(&lib.db, &lib.root, album).await.unwrap();
        let mut saved = recovery::refresh(&lib.db, &lib.root, album)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.issue, None);
        assert!(saved.conflicts.contains(&"/artist/biography".into()));
        assert_eq!(saved.conflicts.contains(&"/album/title".into()), title);
        assert_eq!(saved.visible["artist"]["biography"]["value"], "Before");
        assert_eq!(document(&lib, "A"), doc);
        for path in &saved.conflicts {
            let (parent, key) = path.rsplit_once('/').unwrap();
            saved.visible.pointer_mut(parent).unwrap()[key] = saved.alternatives[path].clone();
        }
        assert!(
            recovery::apply(&lib.db, &lib.root, album, saved, Destination::Album)
                .await
                .unwrap()
        );
        assert_eq!(
            lib.count(
                "SELECT count(*) FROM artist_copies
            WHERE json_extract(profile,'$.biography.value')='External text'"
            )
            .await,
            1
        );
        synthlib::image::write("#20a020", &portrait).unwrap();
        let scope = melodico_scanner::Scope::partial(["A/artist.jpg".into()]);
        melodico_scanner::scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
            .await
            .unwrap();
        assert_eq!(
            melodico_core::library::artists::profile(&lib.db, id)
                .await
                .unwrap()
                .0
                .as_deref(),
            Some("External text")
        );
        let hash = melodico_scanner::covers::hash(&fs::read(&portrait).unwrap());
        assert_eq!(
            melodico_core::library::artists::image_ref(&lib.db, id)
                .await
                .unwrap(),
            Some(format!("local-{hash}"))
        );
        let published = document(&lib, "A");
        assert_eq!(published["artist"]["biography"]["value"], "External text");
        assert_eq!(published["artist"]["deezerId"]["value"], 901);
        if title {
            assert_eq!(published["album"]["title"]["value"], "External title");
        }
    }
}

#[tokio::test]
async fn external_removal_of_ids_still_compares_the_local_provider_choice() {
    let lib = Lib::new().await;
    lib.add("A/1.flac", 440, 1, &tags("Sea", "Paper Coast", "A"));
    disk_profile(&lib, "A", "Before", Some("2020-03-03T00:00:00Z"));
    lib.scan().await;
    let id = main(&lib).await;
    let album = lib.count("SELECT id FROM albums WHERE track_count>0").await;
    selected(&lib, id, 901, "2024-01-03T00:00:00Z").await;
    let mut doc = document(&lib, "A");
    doc["artist"].as_object_mut().unwrap().remove("id");
    doc["artist"].as_object_mut().unwrap().remove("deezerId");
    fs::write(lib.path("A/melodico.json"), doc.to_string()).unwrap();
    lib.scan().await;
    let state = melodico_scanner::sync::recovery::refresh(&lib.db, &lib.root, album)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(state.conflicts, ["/artist/deezerId"]);
    assert_eq!(state.visible["artist"]["deezerId"]["value"], 901);
    assert_eq!(state.alternatives["/artist/deezerId"], Value::Null);
}

#[tokio::test]
async fn repeated_title_comparison_does_not_create_a_null_artist_in_a_partial_file() {
    use melodico_scanner::{portable, sync::recovery};
    let lib = Lib::new().await;
    lib.add("A/1.flac", 440, 1, &tags("Sea", "Paper Coast", "A"));
    let path = lib.path("A/melodico.json");
    let mut doc = json!({"format":"melodico","schemaVersion":2,"type":"album","album":{"title":{"value":"Before","source":"manual"}}});
    fs::write(&path, doc.to_string()).unwrap();
    lib.scan().await;
    settings::save(
        &lib.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    let album = lib.count("SELECT id FROM albums WHERE track_count>0").await;
    let mut tx = lib.db.begin_write().await.unwrap();
    let mut state = portable::load(&mut tx, album).await.unwrap().unwrap();
    state.local["album"]["title"] = state.visible["album"]["title"].clone();
    portable::save(&mut tx, album, &state).await.unwrap();
    tx.commit().await.unwrap();
    doc["album"]["title"]["value"] = json!("New title");
    fs::write(path, doc.to_string()).unwrap();
    for _ in 0..2 {
        state = recovery::refresh(&lib.db, &lib.root, album)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(state.conflicts, ["/album/title"]);
        assert!(state.visible.get("artist").is_none());
    }
    assert!(
        recovery::apply(&lib.db, &lib.root, album, state, Destination::Album)
            .await
            .unwrap()
    );
    assert!(document(&lib, "A").get("artist").is_none());
}

#[tokio::test]
async fn a_concurrent_uuid_change_is_not_resolvable_by_a_title_choice() {
    use melodico_scanner::sync::recovery;
    let lib = Lib::new().await;
    lib.add("A/1.flac", 440, 1, &tags("Sea", "Paper Coast", "A"));
    disk_profile(&lib, "A", "Before", Some("2020-03-03T00:00:00Z"));
    lib.scan().await;
    settings::save(
        &lib.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    let id = main(&lib).await;
    let album = lib.count("SELECT id FROM albums WHERE track_count>0").await;
    lib.rename("A", "../offline");
    selected(&lib, id, 901, "2024-01-03T00:00:00Z").await;
    legacy_pending(&lib, album).await;
    lib.rename("../offline", "A");
    let mut doc = document(&lib, "A");
    let original = doc["artist"]["id"].clone();
    doc["artist"]["id"] = json!("02712537-abce-454a-a0ff-9abcdeffedcb");
    doc["album"]["title"] = json!({"value":"External title","source":"manual"});
    fs::write(lib.path("A/melodico.json"), doc.to_string()).unwrap();
    for attempt in 0..3 {
        if attempt == 2 {
            lib.rename("A", "../offline");
            let offline = recovery::refresh(&lib.db, &lib.root, album)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(offline.issue.as_deref(), Some("unreadable"));
            legacy_pending(&lib, album).await;
            lib.rename("../offline", "A");
        }
        let saved = recovery::refresh(&lib.db, &lib.root, album)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.issue.as_deref(), Some("ambiguous"));
        assert_eq!(saved.visible["artist"]["id"], original);
        assert_eq!(document(&lib, "A"), doc);
    }
}

// A previous version may still have a queued, offline per-album edit.
// New artist choices no longer manufacture these snapshots.
async fn legacy_pending(lib: &Lib, album: i64) {
    let mut tx = lib.db.begin_write().await.unwrap();
    let mut state = melodico_scanner::portable::current(&mut tx, album)
        .await
        .unwrap();
    state.pending = true;
    state.patch = melodico_scanner::portable::Patch::Artist;
    state.visible["artist"]["deezerId"] = json!({"value":901,"source":"deezer"});
    state.visible["artist"]["updatedAt"] = json!("2024-01-03T00:00:00Z");
    melodico_scanner::portable::save(&mut tx, album, &state)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}
