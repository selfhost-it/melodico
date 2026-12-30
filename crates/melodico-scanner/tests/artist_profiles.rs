mod common;
use common::{Lib, tags};
use melodico_core::{
    collection,
    settings::{
        self,
        storage::{Category, Destination},
    },
};
use melodico_scanner::{artists, job};
use serde_json::{Value, json};
use std::fs;

async fn selected(lib: &Lib, artist: i64, provider: i64, stamp: &str) {
    let mut tx = lib.db.begin_write().await.unwrap();
    sqlx::query("UPDATE artists SET deezer_artist_id=? WHERE id=?")
        .bind(provider)
        .bind(artist)
        .execute(&mut *tx)
        .await
        .unwrap();
    artists::confirm(&mut tx, artist, stamp).await.unwrap();
    tx.commit().await.unwrap();
    artists::propagate(&lib.db, &lib.root, None, Some(artist), || false)
        .await
        .unwrap();
}

fn document(lib: &Lib, folder: &str) -> Value {
    collection::read_album(&fs::read(lib.path(folder).join(collection::FILE_NAME)).unwrap())
        .unwrap()
}

#[tokio::test]
async fn one_confirmed_edit_visits_only_main_albums_and_retries_the_same_version() {
    let lib = Lib::new().await;
    for (n, folder) in ["A", "B/Other", "Z", "R"].into_iter().enumerate() {
        lib.add(
            &format!("{folder}/1.flac"),
            440 + u32::try_from(n).unwrap(),
            1,
            &tags("Sea", "Paper Coast", folder),
        );
    }
    lib.add(
        "Guest/1.flac",
        550,
        1,
        &tags("Spring", "Else feat. Paper Coast", "Guest"),
    );
    let partial = json!({"format":"melodico","schemaVersion":2,"type":"album",
        "album":{"title":{"value":"Handwritten","source":"manual"},"updatedAt":"2021-01-01T00:00:00Z"}});
    for folder in ["A", "Z"] {
        fs::write(
            lib.path(folder).join(collection::FILE_NAME),
            partial.to_string(),
        )
        .unwrap();
    }
    lib.scan().await;
    let artist = lib
        .count("SELECT id FROM artists WHERE name='Paper Coast'")
        .await;
    let stamp = "2025-01-02T00:00:00Z";
    selected(&lib, artist, 66, stamp).await;
    assert_eq!(document(&lib, "A"), partial);
    assert!(!lib.path("B/Other/melodico.json").exists());
    settings::save(
        &lib.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    lib.rename("R", "../offline");
    let changed = lib.path("Z/melodico.json");
    fs::write(&changed, b"changed").unwrap();
    selected(&lib, artist, 67, stamp).await;
    let mut saved = document(&lib, "A");
    let profile = saved.as_object_mut().unwrap().remove("artist").unwrap();
    assert_eq!(saved, partial);
    assert_eq!(profile["deezerId"], json!({"value":67,"source":"deezer"}));
    assert_eq!(profile["updatedAt"], stamp);
    assert_eq!(profile, document(&lib, "B/Other")["artist"]);
    assert!(!lib.path("Guest/melodico.json").exists());
    assert_eq!(fs::read(&changed).unwrap(), b"changed");
    lib.rename("../offline", "R");
    job::retry_music(&lib.db, &lib.root, lib.data_dir(), || false)
        .await
        .unwrap();
    assert_eq!(profile, document(&lib, "R")["artist"]);
    assert_eq!(fs::read(changed).unwrap(), b"changed");
    lib.scan().await;
    selected(&lib, artist, 67, "2025-04-04T00:00:00Z").await;
    assert_eq!(profile, document(&lib, "A")["artist"]);
    assert_eq!(lib.count("SELECT count(*) FROM artist_updates").await, 0);
}

#[tokio::test]
async fn changing_one_namesake_cannot_update_another_namesake() {
    let lib = Lib::new().await;
    for (n, folder) in ["A", "B", "C"].into_iter().enumerate() {
        lib.add(
            &format!("{folder}/1.flac"),
            440 + u32::try_from(n).unwrap(),
            1,
            &tags("Sea", "Paper Coast", folder),
        );
        let id = if n == 2 {
            "02712537-abce-454a-a0ff-9abcdeffedcb"
        } else {
            "41e5cbaa-7032-48f6-85d5-de37d3816ecd"
        };
        let partial = json!({"format":"melodico","schemaVersion":2,"type":"album","album":{},
            "artist":{"id":id,"name":{"value":"Paper Coast","source":"tags"}}});
        fs::write(
            lib.path(folder).join(collection::FILE_NAME),
            partial.to_string(),
        )
        .unwrap();
    }
    lib.scan().await;
    let artist = lib
        .count("SELECT album_artist_id FROM albums WHERE title='A'")
        .await;
    assert_eq!(
        lib.count("SELECT album_artist_id FROM albums WHERE title='B'")
            .await,
        artist
    );
    assert_ne!(
        lib.count("SELECT album_artist_id FROM albums WHERE title='C'")
            .await,
        artist
    );
    let other = document(&lib, "C");
    settings::save(
        &lib.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    selected(&lib, artist, 67, "2025-01-02T00:00:00Z").await;
    assert_eq!(document(&lib, "A")["artist"]["deezerId"]["value"], 67);
    assert_eq!(document(&lib, "A")["artist"], document(&lib, "B")["artist"]);
    assert_eq!(document(&lib, "C"), other);
}

fn disk_profile(lib: &Lib, folder: &str, text: &str, stamp: Option<&str>) {
    let mut profile = json!({
        "name":{"value":"Paper Coast","source":"tags"},
        "id":"41e5cbaa-7032-48f6-85d5-de37d3816ecd",
        "deezerId":{"value":900,"source":"deezer"},
        "biography":{"value":text,"source":"manual"},
        "genres":{"value":["Folk","Ambient"],"source":"manual"}
    });
    if let Some(stamp) = stamp {
        profile["updatedAt"] = json!(stamp);
    }
    let doc =
        json!({"format":"melodico","schemaVersion":2,"type":"album","album":{},"artist":profile});
    fs::write(
        lib.path(folder).join(collection::FILE_NAME),
        doc.to_string(),
    )
    .unwrap();
}

async fn main(lib: &Lib) -> i64 {
    lib.count("SELECT id FROM artists WHERE album_count>0")
        .await
}

async fn issues(lib: &Lib) -> Vec<String> {
    use melodico_core::config::media::MediaRoot;
    use melodico_scanner::sync::issues::{Access, IssueState, list};
    let access = Access {
        root: MediaRoot::Music,
        reason: None,
    };
    list(&lib.db, &[access], IssueState::Open, 0, 50)
        .await
        .unwrap()
        .items
        .into_iter()
        .map(|issue| issue.kind)
        .collect()
}

#[tokio::test]
async fn offline_single_album_recovers_the_artist_and_a_move_preserves_guest_credits() {
    let lib = Lib::new().await;
    lib.add(
        "Alone/1.flac",
        440,
        1,
        &tags("Sea", "Paper Coast feat. Guest", "Home"),
    );
    disk_profile(&lib, "Alone", "A duo", Some("2025-01-02T03:04:05Z"));
    let original = document(&lib, "Alone");
    lib.scan().await;
    let id = main(&lib).await;
    let profile = melodico_core::library::artists::profile(&lib.db, id)
        .await
        .unwrap();
    assert_eq!(
        profile,
        (Some("A duo".into()), vec!["Folk".into(), "Ambient".into()])
    );
    assert_eq!(
        lib.count("SELECT deezer_artist_id FROM artists WHERE album_count>0")
            .await,
        900
    );
    lib.rename("Alone", "Nested/Moved");
    lib.scan().await;
    assert_eq!(id, main(&lib).await);
    assert_eq!(
        lib.count("SELECT count(*) FROM track_artists WHERE role='featured' AND name='Guest'")
            .await,
        1
    );
    assert_eq!(document(&lib, "Nested/Moved"), original);
    assert_eq!(issues(&lib).await, Vec::<String>::new());
}

#[tokio::test]
async fn newest_profile_is_independent_of_scan_order_and_unresolved_versions_are_reported() {
    for folders in [["A", "Z"], ["Z", "A"]] {
        let lib = Lib::new().await;
        for (i, folder) in folders.iter().enumerate() {
            lib.add(
                &format!("{folder}/1.flac"),
                440 + u32::try_from(i).unwrap(),
                1,
                &tags("Sea", "Paper Coast", folder),
            );
        }
        let stamp = "2025-03-01T10:02:04Z";
        disk_profile(&lib, folders[0], "Latest", Some(stamp));
        disk_profile(&lib, folders[1], "Early", Some("2025-03-01T10:02:03.999Z"));
        lib.scan().await;
        let id = main(&lib).await;
        assert_eq!(
            lib.count("SELECT count(*) FROM artists WHERE album_count>0")
                .await,
            1
        );
        assert_eq!(issues(&lib).await, Vec::<String>::new());
        for stamp in [Some(stamp), None] {
            disk_profile(&lib, folders[1], "Other", stamp);
            lib.scan().await;
            assert_eq!(issues(&lib).await, ["artist_profile", "artist_profile"]);
            let profile = melodico_core::library::artists::profile(&lib.db, id)
                .await
                .unwrap();
            assert_eq!(profile.0.as_deref(), Some("Latest"));
        }
        disk_profile(&lib, folders[1], "Latest", None);
        lib.scan().await;
        assert_eq!(issues(&lib).await, Vec::<String>::new());
    }
}

#[tokio::test]
async fn local_artist_change_conflicts_only_with_another_edit_to_the_same_field() {
    let lib = Lib::new().await;
    lib.add("Alone/1.flac", 440, 1, &tags("Sea", "Paper Coast", "Home"));
    disk_profile(&lib, "Alone", "A duo", Some("2025-01-02T03:04:05Z"));
    lib.scan().await;
    let id = main(&lib).await;
    selected(&lib, id, 901, "2025-02-01T10:00:00Z").await;
    let mut doc = document(&lib, "Alone");
    doc["artist"]["deezerId"]["value"] = json!(902);
    fs::write(lib.path("Alone/melodico.json"), doc.to_string()).unwrap();
    lib.scan().await;
    let album = lib.count("SELECT id FROM albums WHERE track_count>0").await;
    let state = melodico_scanner::sync::recovery::refresh(&lib.db, &lib.root, album)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(state.conflicts, ["/artist/deezerId"]);
    assert_eq!(state.visible["artist"]["deezerId"]["value"], 901);
    assert_eq!(state.alternatives["/artist/deezerId"]["value"], 902);
    assert_eq!(document(&lib, "Alone"), doc);
}

#[tokio::test]
async fn older_documents_with_distinct_provider_ids_keep_namesakes_separate() {
    let lib = Lib::new().await;
    for (folder, frequency) in [("A", 440_u32), ("B", 550)] {
        lib.add(
            &format!("{folder}/1.flac"),
            frequency,
            1,
            &tags("Sea", "Paper Coast", folder),
        );
        let doc = json!({"format":"melodico","schemaVersion":2,"type":"album","album":{},
            "artist":{"deezerId":{"source":"deezer","value":frequency}}});
        fs::write(
            lib.path(folder).join(collection::FILE_NAME),
            doc.to_string(),
        )
        .unwrap();
    }
    lib.scan().await;
    assert_eq!(
        lib.count("SELECT count(DISTINCT deezer_artist_id) FROM artists WHERE album_count>0")
            .await,
        2
    );
}

#[path = "artist_profiles/interruption.rs"]
mod interruption;
#[path = "artist_profiles/review.rs"]
mod review;
