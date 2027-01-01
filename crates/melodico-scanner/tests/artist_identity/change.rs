use super::*;
use melodico_scanner::{covers, imports, portable, sync};

#[tokio::test]
async fn a_removed_portrait_only_refreshes_its_exact_album() {
    let lib = Lib::new().await;
    for (number, dir) in [(1, "A"), (2, "A2")] {
        add(&lib, dir, number);
        synthlib::image::write("#a02020", &lib.path(dir).join("artist.jpg")).unwrap();
    }
    lib.scan().await;
    let present = "SELECT count(*) FROM artist_copies WHERE photo_hash IS NOT NULL";
    assert_eq!(lib.count(present).await, 2);
    for dir in ["A", "A2"] {
        fs::remove_file(lib.path(dir).join("artist.jpg")).unwrap();
    }
    let scope = melodico_scanner::Scope::partial(["A/artist.jpg".to_owned()]);
    melodico_scanner::scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
        .await
        .unwrap();
    assert_eq!(lib.count(present).await, 1);
    assert_eq!(
        lib.count(
            "SELECT count(*) FROM artist_copies c JOIN albums a ON a.id=c.album_id
        WHERE a.title='A2' AND c.photo_hash IS NOT NULL"
        )
        .await,
        1
    );
    lib.scan().await;
    assert_eq!(lib.count(present).await, 0);
}

#[tokio::test]
async fn importing_another_artist_detaches_both_the_tag_mbid_and_the_existing_photo() {
    for managed in [false, true] {
        let lib = Lib::new().await;
        add(&lib, "A", 1);
        let path = lib.path("A/1.flac");
        let mut audio = lofty::read_from_path(&path).unwrap();
        let tag = audio.primary_tag_mut().unwrap();
        tag.insert_text(ItemKey::MusicBrainzReleaseArtistId, A.into());
        tag.save_to_path(&path, lofty::config::WriteOptions::default())
            .unwrap();
        let jpg = lib.path("A/artist.jpg");
        synthlib::image::write("#a02020", &jpg).unwrap();
        let original = fs::read(&jpg).unwrap();
        doc(
            &lib,
            "A",
            &json!({"biography":{"source":"manual","value":"First artist"},"photo":{"path":"artist.jpg","sha256":covers::hash(&original),"updatedAt":"2020-03-03T00:00:00Z"}}),
            &json!({}),
        );
        lib.scan().await;
        let before = artist(&lib, "A").await;
        let album = lib.count("SELECT id FROM albums WHERE track_count>0").await;
        settings::save(
            &lib.db,
            &[
                Category::MusicMetadata.setting(Destination::Album),
                Category::ArtistPhotos.setting(Destination::Album),
            ],
        )
        .await
        .unwrap();
        let mut tx = lib.db.begin_write().await.unwrap();
        if managed {
            sqlx::query("UPDATE artist_copies SET managed=photo_hash")
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        let state = portable::current(&mut tx, album).await.unwrap();
        let request = imports::Import {
            album_id: album,
            deezer_album_id: 2,
            artist: Some(imports::Artist {
                name: "Blue Harbour".into(),
                deezer_id: 900,
                picture: false,
            }),
            mapping: "[]".into(),
            ..Default::default()
        };
        imports::apply(&mut tx, &request).await.unwrap();
        sync::imported(
            &mut tx,
            album,
            state,
            "2023-01-03T00:00:00Z",
            Some(&request),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        sync::flush(&lib.db, &lib.root, album).await.unwrap();
        let next = artist(&lib, "A").await;
        assert_ne!(before, next);
        let saved =
            melodico_core::collection::read_album(&fs::read(lib.path("A/melodico.json")).unwrap())
                .unwrap();
        assert_eq!(saved["album"]["artists"]["value"][0], "Blue Harbour");
        assert!(saved["artist"].get("photo").is_none());
        assert!(saved["artist"].get("biography").is_none());
        assert!(saved["artist"].get("musicBrainzArtist").is_none());
        assert!(saved["album"].get("musicBrainzArtists").is_none());
        assert_eq!(saved["unassignedArtistPhoto"], covers::hash(&original));
        lib.scan().await;
        assert_eq!(artist(&lib, "A").await, next);
        assert!(
            melodico_core::library::artists::image_ref(&lib.db, next)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            lib.count("SELECT count(*) FROM artist_copies WHERE photo_conflict")
                .await,
            1
        );
        verify_offline(&lib).await;
        select_new_portrait(&lib, next).await;
        let uuid = saved["artist"]["id"].as_str().unwrap();
        assert_eq!(fs::read(jpg).unwrap(), original);
        assert_eq!(
            fs::read(lib.path(".melodico/artists").join(uuid).join("artist.jpg")).unwrap(),
            fs::read(lib.data_dir().join("deezer/artists/900.jpg")).unwrap()
        );
    }
}

pub(super) async fn select_new_portrait(lib: &Lib, next: i64) {
    let data = lib.data_dir().join("deezer/artists");
    fs::create_dir_all(&data).unwrap();
    let archive = data.join("900.jpg");
    synthlib::image::write("#20a020", &archive).unwrap();
    let changed = fs::read(archive).unwrap();
    let mut tx = lib.db.begin_write().await.unwrap();
    sqlx::query("UPDATE artists SET image_ref='900' WHERE id=?")
        .bind(next)
        .execute(&mut *tx)
        .await
        .unwrap();
    artists::portraits::select(
        &mut tx,
        next,
        900,
        &covers::hash(&changed),
        "2024-01-03T00:00:00Z",
        None,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    artists::propagate(&lib.db, &lib.root, Some(lib.data_dir()), None, || false)
        .await
        .unwrap();
}

async fn verify_offline(lib: &Lib) {
    let offline = Lib::new().await;
    fs::create_dir_all(offline.path("A")).unwrap();
    for file in ["1.flac", "artist.jpg", "melodico.json"] {
        let path = format!("A/{file}");
        fs::copy(lib.path(&path), offline.path(&path)).unwrap();
    }
    offline.scan().await;
    assert_eq!(
        offline
            .count("SELECT count(*) FROM artist_copies WHERE photo_conflict")
            .await,
        1
    );
    assert!(
        melodico_core::library::artists::image_ref(&offline.db, artist(&offline, "A").await)
            .await
            .unwrap()
            .is_none()
    );
    add(&offline, "Unrelated", 2);
    fs::copy(
        lib.path("A/artist.jpg"),
        offline.path("Unrelated/artist.jpg"),
    )
    .unwrap();
    offline.scan().await;
    assert!(
        melodico_core::library::artists::image_ref(
            &offline.db,
            artist(&offline, "Unrelated").await
        )
        .await
        .unwrap()
        .is_some()
    );
    let replacement = offline.path("A/artist.jpg");
    synthlib::image::write("#2030a0", &replacement).unwrap();
    offline.scan().await;
    assert_eq!(
        offline
            .count("SELECT count(*) FROM artist_copies WHERE photo_conflict")
            .await,
        0
    );
    let reference =
        melodico_core::library::artists::image_ref(&offline.db, artist(&offline, "A").await)
            .await
            .unwrap();
    assert_eq!(
        reference,
        Some(format!(
            "local-{}",
            covers::hash(&fs::read(replacement).unwrap())
        ))
    );
}

#[tokio::test]
async fn a_catalog_only_credit_survives_scanning_and_retains_the_detached_photo_on_export() {
    for previous_doc in [false, true] {
        let lib = Lib::new().await;
        add(&lib, "A", 1);
        let jpg = lib.path("A/artist.jpg");
        synthlib::image::write("#a02020", &jpg).unwrap();
        let original = covers::hash(&fs::read(&jpg).unwrap());
        if previous_doc {
            previous_credit(&lib, &original);
        }
        lib.scan().await;
        let album = lib.count("SELECT id FROM albums WHERE title='A'").await;
        let request = imports::Import {
            album_id: album,
            deezer_album_id: 2,
            artist: Some(imports::Artist {
                name: "Blue Harbour".into(),
                deezer_id: 900,
                picture: false,
            }),
            mapping: "[]".into(),
            ..Default::default()
        };
        let mut tx = lib.db.begin_write().await.unwrap();
        let state = portable::current(&mut tx, album).await.unwrap();
        imports::apply(&mut tx, &request).await.unwrap();
        sync::imported(
            &mut tx,
            album,
            state,
            "2023-01-03T00:00:00Z",
            Some(&request),
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();
        let after = artist(&lib, "A").await;
        if previous_doc {
            let scope = melodico_scanner::Scope::partial(["A/artist.jpg".into()]);
            melodico_scanner::scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
                .await
                .unwrap();
            assert!(
                melodico_core::library::artists::profile(&lib.db, after)
                    .await
                    .unwrap()
                    .0
                    .is_none()
            );
            assert_eq!(
                lib.count(
                    "SELECT count(*) FROM artist_copies c JOIN albums a ON a.id=c.album_id
                WHERE a.title='A' AND (c.profile IS NOT NULL OR c.profile_conflict)"
                )
                .await,
                0
            );
        }
        lib.scan().await;
        assert_eq!(artist(&lib, "A").await, after);
        assert!(
            melodico_core::library::artists::image_ref(&lib.db, after)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            lib.count("SELECT count(*) FROM artist_copies WHERE photo_conflict")
                .await,
            1
        );
        settings::save(
            &lib.db,
            &[Category::MusicMetadata.setting(Destination::Album)],
        )
        .await
        .unwrap();
        let mut tx = lib.db.begin_write().await.unwrap();
        let mut state = portable::current(&mut tx, album).await.unwrap();
        assert_eq!(
            state.visible["album"]["artists"]["value"][0],
            "Blue Harbour"
        );
        assert_eq!(state.visible["unassignedArtistPhoto"], original);
        assert!(state.visible["artist"].get("biography").is_none());
        assert!(state.visible["artist"].get("photo").is_none());
        // A confirmed full save, including a previous document if it existed.
        state.pending = true;
        portable::save(&mut tx, album, &state).await.unwrap();
        tx.commit().await.unwrap();
        sync::flush(&lib.db, &lib.root, album).await.unwrap();
        verify_offline(&lib).await;
    }
}

fn previous_credit(lib: &Lib, hash: &str) {
    // Keep the former artist in the library after changing just A.
    add(lib, "Other", 2);
    let mut profile = json!({"id":A,"name":{"source":"tags","value":"Paper Coast"},
        "biography":{"source":"manual","value":"First artist"}});
    doc(lib, "Other", &profile, &json!({}));
    profile["photo"] =
        json!({"path":"artist.jpg","sha256":hash,"updatedAt":"2020-03-03T00:00:00Z"});
    doc(lib, "A", &profile, &json!({}));
}

#[tokio::test]
async fn changing_the_year_keeps_the_track_credit_after_an_album_artist_override() {
    let lib = Lib::new().await;
    add(&lib, "A", 1);
    let path = lib.path("A/1.flac");
    let mut audio = lofty::read_from_path(&path).unwrap();
    let tag = audio.primary_tag_mut().unwrap();
    tag.insert_text(ItemKey::MusicBrainzReleaseArtistId, A.into());
    tag.save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    lib.scan().await;
    let tagged = artist(&lib, "A").await;
    let mut fields = json!({"artists":{"source":"manual","value":["New Artist"]}});
    doc(&lib, "A", &json!({}), &fields);
    lib.scan().await;
    let primary = "SELECT artist_id FROM track_artists WHERE role='primary'";
    let id = lib.count(primary).await;
    assert_ne!(artist(&lib, "A").await, tagged);
    assert_ne!(id, artist(&lib, "A").await);
    fields["year"] = json!({"source":"manual","value":2001});
    doc(&lib, "A", &json!({}), &fields);
    lib.scan().await;
    assert_eq!(lib.count(primary).await, id);
}
