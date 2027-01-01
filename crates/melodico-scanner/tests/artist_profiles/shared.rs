use super::*;
use melodico_scanner::transfer::{self, Outcome, Part};
use std::os::unix::fs::{PermissionsExt, symlink};

const UUID: &str = "41e5cbaa-7032-48f6-85d5-de37d3816ecd";

async fn pair() -> Lib {
    let lib = Lib::new().await;
    for (n, folder) in (1..).zip(["Left", "Right"]) {
        lib.add(
            &format!("{folder}/1.flac"),
            440 + n,
            1,
            &tags("Sea", "Paper Coast", folder),
        );
        disk_profile(&lib, folder, "A duo", Some("2020-03-03T00:00:00Z"));
    }
    lib.scan().await;
    lib
}

async fn enable(lib: &Lib) {
    settings::save(
        &lib.db,
        &[Category::ArtistMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn copy_existing_once_and_restore_from_stable_links() {
    let lib = pair().await;
    let id = main(&lib).await;
    let selection = [Category::ArtistMetadata];
    let path = shared_path(&lib, id).await;
    let estimate = transfer::preview(&lib.db, &lib.root, lib.data_dir(), &selection)
        .await
        .unwrap();
    assert_eq!(estimate[0].counts.available, 1);
    assert!(!path.exists());
    enable(&lib).await;
    let items = transfer::items(lib.db.read().acquire().await.unwrap().as_mut(), &selection)
        .await
        .unwrap();
    assert_eq!(items.len(), 1);
    let item = items[0];
    assert_eq!(item.part, Part::ArtistProfile);
    sqlx::query(
        "INSERT INTO collection_failures(album_id,kind,item_id,reason,revision,conflict,categories)
        VALUES(?,'artist_metadata',?,'io','',0,'[\"artist_metadata\"]')",
    )
    .bind(item.album)
    .bind(id)
    .execute(lib.db.write())
    .await
    .unwrap();
    assert_eq!(
        transfer::copy(&lib.db, &lib.root, lib.data_dir(), item, true)
            .await
            .unwrap(),
        Outcome::Written
    );
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o644
    );
    assert_eq!(shared(&lib, id).await["biography"]["value"], "A duo");
    let estimate = transfer::preview(&lib.db, &lib.root, lib.data_dir(), &selection)
        .await
        .unwrap();
    assert_eq!(estimate[0].counts.matching, 1);
    let fresh = Lib::new().await;
    for folder in ["Left", "Right"] {
        let mut doc = document(&lib, folder);
        assert_eq!(doc["artist"]["biography"]["value"], "A duo");
        doc["artist"] = json!({"id":UUID});
        let dest = fresh.path(folder);
        fs::create_dir_all(&dest).unwrap();
        fs::copy(lib.path(folder).join("1.flac"), dest.join("1.flac")).unwrap();
        fs::write(dest.join("melodico.json"), doc.to_string()).unwrap();
    }
    let dir = fresh.path(".melodico/artists").join(UUID);
    fs::create_dir_all(&dir).unwrap();
    fs::copy(path, dir.join("artist.json")).unwrap();
    partial(&fresh, &["Left", "Right"]).await;
    let restored = main(&fresh).await;
    let profile = melodico_core::library::artists::profile(&fresh.db, restored)
        .await
        .unwrap();
    assert_eq!(profile.0.as_deref(), Some("A duo"));
    assert_eq!(
        fresh
            .count("SELECT count(*) FROM artists WHERE album_count>0")
            .await,
        1
    );
    assert_eq!(issues(&fresh).await, Vec::<String>::new());
}

#[tokio::test]
async fn concurrent_edit_and_removed_file_are_not_overwritten() {
    let lib = pair().await;
    let id = main(&lib).await;
    enable(&lib).await;
    selected(&lib, id, 901, "2024-01-03T00:00:00Z").await;
    let path = shared_path(&lib, id).await;
    let previous = fs::read(&path).unwrap();
    let mut external = shared(&lib, id).await;
    external["biography"]["value"] = json!("Hand edited");
    let bytes = collection::encode_artist(&external).unwrap();
    fs::write(&path, &bytes).unwrap();
    selected(&lib, id, 902, "2024-02-02T00:00:00Z").await;
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(issues(&lib).await, ["shared_profile"]);
    fs::write(&path, &previous).unwrap();
    lib.scan().await;
    job::retry_music(&lib.db, &lib.root, lib.data_dir(), || false)
        .await
        .unwrap();
    assert_eq!(shared(&lib, id).await["deezerId"]["value"], 902);
    fs::remove_file(&path).unwrap();
    lib.scan().await;
    assert_eq!(issues(&lib).await, ["shared_profile"]);
    assert!(!path.exists());
}

#[tokio::test]
async fn refuses_redirects_and_unknown_versions_and_respects_disabled_destination() {
    let lib = pair().await;
    let id = main(&lib).await;
    enable(&lib).await;
    let outside = tempfile::tempdir().unwrap();
    let link = lib.path(".melodico");
    symlink(outside.path(), &link).unwrap();
    selected(&lib, id, 901, "2024-01-03T00:00:00Z").await;
    assert_eq!(outside.path().read_dir().unwrap().count(), 0);
    settings::save(
        &lib.db,
        &[Category::ArtistMetadata.setting(Destination::Data)],
    )
    .await
    .unwrap();
    fs::remove_file(link).unwrap();
    job::retry_music(&lib.db, &lib.root, lib.data_dir(), || false)
        .await
        .unwrap();
    let path = shared_path(&lib, id).await;
    assert!(!path.exists());
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let doc = json!({"format":"melodico","schemaVersion":8,"type":"artist","artist":{"id":UUID}});
    fs::write(&path, doc.to_string()).unwrap();
    lib.scan().await;
    assert_eq!(issues(&lib).await, ["shared_profile"]);
    assert_eq!(fs::read_to_string(path).unwrap(), doc.to_string());
}

async fn partial(lib: &Lib, paths: &[&str]) {
    let scope = melodico_scanner::Scope::partial(paths.iter().map(|p| (*p).to_owned()));
    melodico_scanner::scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_volume_must_be_present_on_every_retry() {
    let lib = pair().await;
    let id = main(&lib).await;
    enable(&lib).await;
    let hidden = lib.path(".melodico");
    fs::create_dir(&hidden).unwrap();
    fs::set_permissions(&hidden, fs::Permissions::from_mode(0o000)).unwrap();
    selected(&lib, id, 901, "2024-01-03T00:00:00Z").await;
    lib.scan().await;
    assert_eq!(
        lib.count("SELECT count(*) FROM shared_profiles WHERE pending AND NOT conflict")
            .await,
        1
    );
    fs::set_permissions(&hidden, fs::Permissions::from_mode(0o700)).unwrap();
    let away = lib.root.with_file_name("offline");
    fs::rename(&lib.root, &away).unwrap();
    fs::create_dir(&lib.root).unwrap();
    job::retry_music(&lib.db, &lib.root, lib.data_dir(), || false)
        .await
        .unwrap();
    assert!(!hidden.exists());
    fs::remove_dir(&lib.root).unwrap();
    fs::rename(away, &lib.root).unwrap();
    lib.scan().await;
    job::retry_music(&lib.db, &lib.root, lib.data_dir(), || false)
        .await
        .unwrap();
    assert_eq!(shared(&lib, id).await["deezerId"]["value"], 901);
    assert_eq!(
        fs::metadata(hidden).unwrap().permissions().mode() & 0o777,
        0o700
    );
}

#[tokio::test]
async fn pending_choice_does_not_prevent_reconciling_earlier_albums() {
    let lib = pair().await;
    let id = main(&lib).await;
    let stamp = Some("2020-03-03T00:00:00Z");
    disk_profile(&lib, "Right", "Different", stamp);
    lib.scan().await;
    assert_eq!(issues(&lib).await, ["artist_profile"]);
    enable(&lib).await;
    selected(&lib, id, 901, "2024-01-03T00:00:00Z").await;
    assert!(!shared_path(&lib, id).await.exists());
    disk_profile(&lib, "Right", "A duo", stamp);
    lib.scan().await;
    job::retry_music(&lib.db, &lib.root, lib.data_dir(), || false)
        .await
        .unwrap();
    assert_eq!(shared(&lib, id).await["deezerId"]["value"], 901);
    assert_eq!(issues(&lib).await, Vec::<String>::new());
}

#[tokio::test]
async fn direct_events_distinguish_provenance_and_new_competing_versions() {
    use melodico_core::config::media::MediaRoot;
    use melodico_scanner::sync::issues::{Access, ignore};
    let lib = pair().await;
    let id = main(&lib).await;
    enable(&lib).await;
    selected(&lib, id, 901, "2024-01-03T00:00:00Z").await;
    let path = shared_path(&lib, id).await;
    let event = format!(".melodico/artists/{UUID}/artist.json");
    let mut doc = shared(&lib, id).await;
    doc["deezerId"]["source"] = json!("manual");
    for provider in [901, 902, 903] {
        doc["deezerId"]["value"] = json!(provider);
        fs::write(&path, collection::encode_artist(&doc).unwrap()).unwrap();
        partial(&lib, &[&event]).await;
        if provider == 901 {
            assert_eq!(issues(&lib).await, Vec::<String>::new());
            continue;
        }
        assert_eq!(issues(&lib).await, ["shared_profile"]);
        let issue_id = lib
            .count("SELECT id FROM sync_issues WHERE resolved_at IS NULL")
            .await;
        assert!(
            ignore(
                &lib.db,
                &[Access {
                    root: MediaRoot::Music,
                    reason: None
                }],
                issue_id
            )
            .await
            .unwrap()
        );
        assert_eq!(issues(&lib).await, Vec::<String>::new());
        fs::write(&path, collection::encode_artist(&doc).unwrap()).unwrap();
        lib.scan().await;
        assert_eq!(issues(&lib).await, Vec::<String>::new());
    }
}

#[tokio::test]
async fn either_artist_destination_enables_root_alerts() {
    use melodico_core::config::media::{MediaRoot, Reason};
    use melodico_scanner::sync::issues::{Access, IssueState, list};
    let unavailable = Access {
        root: MediaRoot::Music,
        reason: Some(Reason::ReadOnlyMount),
    };
    for category in [Category::ArtistMetadata, Category::ArtistPhotos] {
        let lib = Lib::new().await;
        settings::save(&lib.db, &[category.setting(Destination::Album)])
            .await
            .unwrap();
        let result = list(&lib.db, &[unavailable], IssueState::Open, 0, 50)
            .await
            .unwrap();
        assert_eq!(result.items.len(), 1);
        assert_eq!(result.items[0].kind, "root");
    }
}

#[tokio::test]
async fn historical_copy_never_schedules_a_rewrite_of_a_personal_file() {
    let lib = pair().await;
    let id = main(&lib).await;
    let path = shared_path(&lib, id).await;
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut bytes = collection::encode_artist(&document(&lib, "Left")["artist"]).unwrap();
    bytes.extend_from_slice(b"  ");
    fs::write(&path, &bytes).unwrap();
    lib.scan().await;
    enable(&lib).await;
    let item = transfer::items(
        lib.db.read().acquire().await.unwrap().as_mut(),
        &[Category::ArtistMetadata],
    )
    .await
    .unwrap()[0];
    lib.exec("INSERT INTO collection_failures(album_id,kind,item_id,reason,revision,conflict,categories)
        SELECT min(id),'artist_metadata',album_artist_id,'io','',0,'[]' FROM albums WHERE track_count>0").await;
    assert_eq!(
        transfer::copy(&lib.db, &lib.root, lib.data_dir(), item, true)
            .await
            .unwrap(),
        Outcome::Failed(melodico_core::config::media::Reason::Io)
    );
    assert_eq!(issues(&lib).await, ["shared_profile"]);
    let failures = transfer::failures(&lib.db).await.unwrap();
    assert_eq!(failures[0].target.as_deref(), Some("artist.json"));
    assert_eq!(lib.root.join(&failures[0].folder), path.parent().unwrap());
    let before = lib
        .count("SELECT id FROM sync_issues WHERE resolved_at IS NULL")
        .await;
    // Force reinspection without changing the conflicting version.
    fs::write(&path, &bytes).unwrap();
    lib.scan().await;
    assert_eq!(issues(&lib).await, ["shared_profile"]);
    assert_eq!(
        lib.count("SELECT id FROM sync_issues WHERE resolved_at IS NULL")
            .await,
        before
    );
    job::retry_music(&lib.db, &lib.root, lib.data_dir(), || false)
        .await
        .unwrap();
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(
        lib.count("SELECT count(*) FROM shared_profiles WHERE pending")
            .await,
        0
    );
}

#[tokio::test]
async fn a_watcher_cannot_import_a_competing_biography_during_export() {
    let lib = pair().await;
    enable(&lib).await;
    let id = main(&lib).await;
    let path = shared_path(&lib, id).await;
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    lib.exec("INSERT INTO collection_failures(album_id,kind,item_id,reason,revision,conflict,categories)
        SELECT min(id),'artist_metadata',album_artist_id,'io','',0,'[]' FROM albums WHERE track_count>0").await;
    let mut profile = document(&lib, "Left")["artist"].clone();
    profile["biography"]["value"] = json!("Another description");
    let bytes = collection::encode_artist(&profile).unwrap();
    fs::write(&path, &bytes).unwrap();
    lib.scan().await;
    job::retry_music(&lib.db, &lib.root, lib.data_dir(), || false)
        .await
        .unwrap();
    let local = melodico_core::library::artists::profile(&lib.db, id)
        .await
        .unwrap();
    assert_eq!(local.0.as_deref(), Some("A duo"));
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(issues(&lib).await, ["shared_profile"]);
    assert_eq!(
        lib.count("SELECT count(*) FROM collection_failures WHERE conflict")
            .await,
        1
    );
}
