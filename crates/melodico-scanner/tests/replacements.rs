mod common;
use common::{Lib, tags};
use std::fs;
use synthlib::catalog::Tags;
use synthlib::format::{self, Tone};

#[tokio::test]
async fn mp3_to_flac_in_the_same_album_keeps_the_track_and_its_import() {
    let lib = Lib::new().await;
    let original = lib.path("Record/01.mp3");
    let tags = Tags {
        track: Some(1),
        disc: Some(1),
        ..tags("One", "Group", "Record")
    };
    fs::create_dir_all(original.parent().unwrap()).unwrap();
    let mp3 = format::by_name("mp3-cbr-320").unwrap();
    format::encode(
        mp3,
        Tone {
            frequency: 410,
            seconds: 2,
        },
        &original,
    )
    .unwrap();
    synthlib::tags::write(&original, &tags, None).unwrap();
    lib.scan().await;
    let track = lib.id("Record/01.mp3").await;
    lib.exec(
        r#"UPDATE tracks SET title = 'Correction', override_values = '{"title":"Correction"}'"#,
    )
    .await;
    fs::remove_file(original).unwrap();
    lib.add("Record/01.flac", 410, 2, &tags);
    assert_eq!(lib.scan().await.moved, 1);
    assert_eq!(track, lib.id("Record/01.flac").await);
    assert_eq!(
        lib.count("SELECT COUNT(*) FROM tracks WHERE title = 'Correction'")
            .await,
        1
    );
}

#[tokio::test]
async fn an_ambiguous_rename_never_transfers_local_metadata_to_either_copy() {
    let lib = Lib::new().await;
    for n in 0..4 {
        lib.add(
            &format!("A/{n}.flac"),
            410 + n,
            1,
            &tags("Title", "Artist", "Record"),
        );
    }
    lib.scan().await;
    let id = lib.id("A/0.flac").await;
    lib.exec(
        r#"UPDATE tracks SET override_values = '{"title":"Correction"}' WHERE path='A/0.flac'"#,
    )
    .await;
    lib.rename("A/0.flac", "A/renamed.flac");
    fs::copy(lib.path("A/renamed.flac"), lib.path("A/another.flac")).unwrap();
    let result = lib.scan().await;
    assert_eq!((result.added, result.missing, result.moved), (2, 1, 0));
    assert_ne!(id, lib.id("A/renamed.flac").await);
    assert_ne!(id, lib.id("A/another.flac").await);
    assert_eq!(
        lib.count("SELECT COUNT(*) FROM tracks WHERE title = 'Correction'")
            .await,
        0
    );
}

fn one() -> Tags {
    Tags {
        track: Some(1),
        disc: Some(1),
        ..tags("One", "Group", "Record")
    }
}

async fn read(lib: &Lib) -> melodico_scanner::portable::State {
    let mut db = lib.db.read().acquire().await.unwrap();
    melodico_scanner::portable::load(&mut db, 1)
        .await
        .unwrap()
        .unwrap()
}

async fn partial(lib: &Lib) -> melodico_scanner::Report {
    let scope = melodico_scanner::Scope::partial(["Record".to_owned()]);
    melodico_scanner::scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
        .await
        .unwrap()
}

async fn known() -> (Lib, i64) {
    use melodico_scanner::portable;
    use serde_json::json;
    let lib = Lib::new().await;
    for i in 2..=4 {
        lib.add(
            &format!("Record/{i}.flac"),
            410 + 50 * i,
            2,
            &Tags {
                track: Some(i),
                title: Some(format!("Song {i}")),
                ..one()
            },
        );
    }
    let path = lib.path("Record/01.mp3");
    format::encode(
        format::by_name("mp3-cbr-320").unwrap(),
        Tone {
            frequency: 410,
            seconds: 2,
        },
        &path,
    )
    .unwrap();
    synthlib::tags::write(&path, &one(), None).unwrap();
    lib.scan().await;
    let id = lib.id("Record/01.mp3").await;
    let mut doc = portable::current(lib.db.read().acquire().await.unwrap().as_mut(), 1)
        .await
        .unwrap()
        .visible;
    doc["tracks"][0]["guests"] = json!({"value":["Guest"],"source":"manual"});
    doc["tracks"][0]["lyrics"] = json!({"synced":"01.lrc"});
    fs::write(
        lib.path("Record/melodico.json"),
        melodico_core::collection::encode_album(&doc).unwrap(),
    )
    .unwrap();
    partial(&lib).await;
    let mut state = read(&lib).await;
    let title = json!({"value":"Local","source":"manual"});
    state.visible["tracks"][0]["title"] = title.clone();
    state.local["tracks"][0]["title"] = title;
    let mut tx = lib.db.begin_write().await.unwrap();
    portable::project(&mut tx, 1, &state).await.unwrap();
    portable::save(&mut tx, 1, &state).await.unwrap();
    tx.commit().await.unwrap();
    (lib, id)
}

#[tokio::test]
async fn a_later_scan_matches_a_unique_replacement_to_the_retained_id() {
    let (lib, id) = known().await;
    fs::remove_file(lib.path("Record/01.mp3")).unwrap();
    assert_eq!(partial(&lib).await.missing, 1);
    let absent = read(&lib).await;
    assert!(absent.missing.contains(&id));
    assert_eq!(absent.local["tracks"][3]["title"]["value"], "Local");
    lib.add("Record/01.flac", 410, 2, &one());
    let report = partial(&lib).await;
    assert_eq!((report.added, report.moved), (0, 1));
    assert_eq!(lib.id("Record/01.flac").await, id);
    let state = read(&lib).await;
    assert!(state.missing.is_empty());
    assert_eq!(state.issue, None);
    assert_eq!(state.ids[0], id);
    assert_eq!(state.bindings[0], Some(0));
    assert_eq!(state.visible["tracks"][0]["path"], "01.flac");
    assert_eq!(state.visible["tracks"][0]["title"]["value"], "Local");
    assert_eq!(state.visible["tracks"][0]["guests"]["value"][0], "Guest");
    assert_eq!(state.visible["tracks"][0]["lyrics"]["synced"], "01.lrc");
    assert!(state.changed);
    assert_eq!(lib.count("SELECT COUNT(*) FROM tracks").await, 4);
    lib.scan().await;
    assert_eq!(read(&lib).await, state);
}

#[tokio::test]
async fn two_candidates_after_a_gap_in_the_album_stay_separate() {
    let (lib, id) = known().await;
    fs::remove_file(lib.path("Record/01.mp3")).unwrap();
    partial(&lib).await;
    lib.add("Record/01.flac", 410, 2, &one());
    lib.add("Record/other.flac", 420, 2, &one());
    let report = partial(&lib).await;
    assert_eq!((report.added, report.moved), (2, 0));
    let state = read(&lib).await;
    assert!(state.missing.contains(&id));
    assert_eq!(state.issue.as_deref(), Some("ambiguous"));
    for i in 0..2 {
        assert!(state.visible["tracks"][i]["lyrics"].is_null());
        assert_eq!(state.visible["tracks"][i]["title"]["value"], "One");
    }
}

#[tokio::test]
async fn the_original_and_an_existing_alternate_format_prevent_automatic_transfer() {
    let (lib, id) = known().await;
    lib.add("Record/01.flac", 410, 2, &one());
    let report = partial(&lib).await;
    assert_eq!((report.moved, report.added), (0, 1));
    assert_eq!(lib.id("Record/01.mp3").await, id);
    assert_ne!(lib.id("Record/01.flac").await, id);
    assert_eq!(
        lib.count("SELECT COUNT(*) FROM tracks WHERE title='Local' AND path='Record/01.mp3'")
            .await,
        1
    );
    fs::remove_file(lib.path("Record/01.mp3")).unwrap();
    partial(&lib).await;
    lib.add("Record/other.flac", 420, 2, &one());
    let report = partial(&lib).await;
    assert_eq!((report.moved, report.added), (0, 1));
    assert_ne!(lib.id("Record/other.flac").await, id);
    assert_eq!(read(&lib).await.issue.as_deref(), Some("ambiguous"));
}

#[tokio::test]
async fn an_existing_copy_also_blocks_a_replacement_within_one_scan() {
    let (lib, id) = known().await;
    lib.add("Record/copy.flac", 410, 2, &one());
    partial(&lib).await;
    fs::remove_file(lib.path("Record/01.mp3")).unwrap();
    lib.add("Record/alternate.flac", 430, 2, &one());
    let report = partial(&lib).await;
    assert_eq!((report.moved, report.added), (0, 1));
    assert_ne!(lib.id("Record/alternate.flac").await, id);
    assert_eq!(read(&lib).await.issue.as_deref(), Some("ambiguous"));
}
