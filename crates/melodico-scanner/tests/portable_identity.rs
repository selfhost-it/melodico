//! Exercise portable recording identity using actual files, tag changes and rescans.
mod common;

use common::{Lib, tags};
use lofty::prelude::{ItemKey, TagExt, TaggedFileExt};
use melodico_scanner::{
    fingerprint::fingerprint,
    portable::{self, State},
};
use serde_json::{Value, json};
use std::fs;
use synthlib::catalog::Tags;

fn tagged(number: u32) -> Tags {
    Tags {
        track: Some(number),
        ..tags(&format!("Song {number}"), "Artist", "Record")
    }
}

fn release(lib: &Lib, path: &str, id: &str) {
    let path = lib.path(path);
    let mut audio = lofty::read_from_path(&path).unwrap();
    let tag = audio.primary_tag_mut().unwrap();
    tag.insert_text(ItemKey::MusicBrainzReleaseId, id.into());
    tag.insert_text(ItemKey::MusicBrainzReleaseGroupId, "group".into());
    tag.save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
}

async fn read(lib: &Lib) -> State {
    let mut db = lib.db.read().acquire().await.unwrap();
    portable::load(&mut db, 1).await.unwrap().unwrap()
}

fn write(lib: &Lib, doc: &Value) {
    fs::write(lib.path("Set/melodico.json"), doc.to_string()).unwrap();
}

fn document(lib: &Lib) -> Value {
    let print = fingerprint(&lib.path("Set/1.flac")).unwrap();
    json!({"format":"melodico","schemaVersion":2,"type":"album",
        "album":{"title":{"value":"Record","source":"tags"}},
        "tracks":[{"path":"1.flac","fingerprint":print,"durationMs":2000,
            "title":{"value":"Song 1","source":"tags"},
            "artists":{"value":["Artist"],"source":"tags"},
            "number":{"value":1,"source":"tags"},
            "guests":{"value":["Guest"],"source":"manual"},
            "lyrics":{"synced":"1.lrc"}}]})
}

#[tokio::test]
async fn one_conflicting_release_blocks_reuse_even_among_three_matching_tracks() {
    let lib = Lib::new().await;
    for i in 1..=4 {
        let path = format!("Set/{i}.flac");
        lib.add(&path, 300 + 50 * i, 2, &tagged(i));
        release(&lib, &path, "original");
    }
    let mut doc = document(&lib);
    doc["album"]["musicBrainzRelease"] = json!({"value":"original","source":"tags"});
    doc["album"]["musicBrainzReleaseGroup"] = json!({"value":"group","source":"tags"});
    write(&lib, &doc);
    lib.scan().await;
    assert_eq!(
        read(&lib).await.visible["tracks"][0]["lyrics"]["synced"],
        "1.lrc"
    );
    fs::remove_file(lib.path("Set/1.flac")).unwrap();
    lib.add("Set/new.flac", 620, 2, &tagged(1));
    release(&lib, "Set/new.flac", "other");
    lib.scan().await;
    let state = read(&lib).await;
    assert_eq!(state.issue.as_deref(), Some("edition"));
    assert_eq!(state.file, doc);
    assert!(!state.changed);
    assert_eq!(state.visible["tracks"][0]["path"], "new.flac");
    assert!(state.visible["tracks"][0]["guests"].is_null());
    assert!(state.visible["tracks"][0]["lyrics"].is_null());
    assert_eq!(
        fs::read_to_string(lib.path("Set/melodico.json")).unwrap(),
        doc.to_string()
    );
}

async fn with_local_correction() -> (Lib, Value, i64) {
    let lib = Lib::new().await;
    for i in 1..=4 {
        lib.add(&format!("Set/{i}.flac"), 300 + 50 * i, 2, &tagged(i));
    }
    let doc = document(&lib);
    write(&lib, &doc);
    lib.scan().await;
    let id = lib.id("Set/1.flac").await;
    let mut state = read(&lib).await;
    let title = json!({"value":"Local","source":"manual"});
    state.local["tracks"][0]["title"] = title.clone();
    state.visible["tracks"][0]["title"] = title;
    let mut tx = lib.db.begin_write().await.unwrap();
    portable::project(&mut tx, 1, &state).await.unwrap();
    portable::save(&mut tx, 1, &state).await.unwrap();
    tx.commit().await.unwrap();
    (lib, doc, id)
}

#[tokio::test]
async fn temporary_absence_retains_the_full_document_and_correction_after_restart() {
    let (mut lib, doc, id) = with_local_correction().await;
    lib.rename("Set/1.flac", "Set/1.backup");
    assert_eq!(lib.scan().await.missing, 1);
    let absent = read(&lib).await;
    assert!(absent.missing.contains(&id));
    assert_eq!(absent.ids[3], id);
    assert_eq!(absent.bindings[3], Some(0));
    assert_eq!(absent.local["tracks"][3]["title"]["value"], "Local");
    assert_eq!(lib.count("SELECT track_count FROM albums").await, 3);
    assert_eq!(absent.conflicts, [] as [String; 0]);
    assert_eq!(absent.issue, None);
    let bytes = melodico_core::collection::encode_album(&absent.visible).unwrap();
    let published = melodico_core::collection::read_album(&bytes).unwrap();
    assert_eq!(published["tracks"].as_array().unwrap().len(), 4);
    let missing = &published["tracks"][3];
    assert_eq!(missing["path"], "1.flac");
    assert_eq!(missing["title"]["value"], "Local");
    assert_eq!(missing["lyrics"]["synced"], "1.lrc");
    lib.db.close().await;
    lib.db = melodico_core::db::Db::open(lib.data_dir()).await.unwrap();
    lib.rename("Set/1.backup", "Set/1.flac");
    lib.scan().await;
    let back = read(&lib).await;
    assert_eq!(back.file, doc);
    assert_eq!(back.ids[0], id);
    assert_eq!(back.visible["tracks"][0]["title"]["value"], "Local");
    assert_eq!(
        lib.count("SELECT COUNT(*) FROM tracks WHERE title='Local' AND missing_since IS NULL")
            .await,
        1
    );
    assert_eq!(back.conflicts, [] as [String; 0]);
    assert!(back.missing.is_empty());
}

#[tokio::test]
async fn a_conflict_follows_the_unavailable_recording_until_actual_cleanup() {
    let (lib, mut doc, id) = with_local_correction().await;
    doc["tracks"][0]["title"]["value"] = json!("External");
    write(&lib, &doc);
    lib.scan().await;
    assert_eq!(read(&lib).await.conflicts, ["/tracks/0/title"]);
    lib.rename("Set/1.flac", "Set/1.backup");
    lib.scan().await;
    let absent = read(&lib).await;
    assert_eq!(absent.conflicts, ["/tracks/3/title"]);
    assert_eq!(absent.visible["tracks"][3]["title"]["value"], "Local");
    lib.rename("Set/1.backup", "Set/1.flac");
    lib.scan().await;
    assert_eq!(read(&lib).await.conflicts, ["/tracks/0/title"]);
    lib.rename("Set/1.flac", "Set/1.backup");
    lib.scan().await;
    lib.exec("INSERT INTO settings (key, value) VALUES ('scan.missing_days', '0')")
        .await;
    assert_eq!(lib.scan().await.removed, 1);
    let purged = read(&lib).await;
    assert!(!purged.ids.contains(&id));
    assert_eq!(purged.conflicts, [] as [String; 0]);
    assert!(purged.missing.is_empty());
    assert_eq!(purged.file, doc);
}

#[tokio::test]
async fn same_path_artist_and_duration_cannot_identify_a_different_recording() {
    let (lib, doc, id) = with_local_correction().await;
    fs::remove_file(lib.path("Set/1.flac")).unwrap();
    let replacement = Tags {
        track: Some(1),
        ..tags("Other song", "Artist", "Other record")
    };
    lib.add("Set/1.flac", 710, 2, &replacement);
    assert_eq!(lib.scan().await.changed, 1);
    // The album's majority title is still "Record". The individual album tag differs.
    let after = read(&lib).await;
    assert_eq!(after.tags["album"]["title"]["value"], "Record");
    assert_eq!(after.ids[0], id);
    assert_eq!(after.bindings[0], None);
    assert_eq!(after.issue.as_deref(), Some("ambiguous"));
    assert_eq!(after.file, doc);
    assert_eq!(after.visible["tracks"][0]["title"]["value"], "Other song");
    assert!(after.visible["tracks"][0]["guests"].is_null());
    assert!(after.visible["tracks"][0]["lyrics"].is_null());
    assert!(after.local["tracks"][0]["title"].is_null());
    assert_eq!(
        lib.count("SELECT COUNT(*) FROM tracks WHERE title='Local'")
            .await,
        0
    );
    // A reformat alone must not make the stale document eligible again.
    fs::write(
        lib.path("Set/melodico.json"),
        serde_json::to_vec_pretty(&doc).unwrap(),
    )
    .unwrap();
    lib.scan().await;
    let again = read(&lib).await;
    assert_eq!(again.issue, after.issue);
    assert_eq!(again.visible, after.visible);
}

#[tokio::test]
async fn a_different_album_tag_is_not_hidden_by_the_other_tracks() {
    let (lib, _, _) = with_local_correction().await;
    fs::remove_file(lib.path("Set/1.flac")).unwrap();
    let replacement = Tags {
        album: Some("Other record".into()),
        ..tagged(1)
    };
    lib.add("Set/1.flac", 790, 2, &replacement);
    lib.scan().await;
    let after = read(&lib).await;
    assert_eq!(after.bindings[0], None);
    assert_eq!(after.issue.as_deref(), Some("ambiguous"));
    assert!(after.visible["tracks"][0]["lyrics"].is_null());
}

#[tokio::test]
async fn growing_the_tag_block_can_change_title_and_position_without_losing_credits() {
    let lib = Lib::new().await;
    lib.add("Set/1.flac", 350, 2, &tagged(1));
    let doc = document(&lib);
    write(&lib, &doc);
    lib.scan().await;
    let changed = Tags {
        title: Some("New title".into()),
        // Make the edit exceed any padding before the FLAC frames.
        genre: Some("Soundtrack".repeat(2200)),
        ..tagged(4)
    };
    lib.retag("Set/1.flac", &changed);
    let print = fingerprint(&lib.path("Set/1.flac")).unwrap();
    assert_ne!(print, doc["tracks"][0]["fingerprint"].as_str().unwrap());
    assert_eq!(lib.scan().await.changed, 1);
    let after = read(&lib).await;
    assert_eq!(after.bindings[0], Some(0));
    assert_eq!(after.issue, None);
    let item = &after.visible["tracks"][0];
    assert_eq!(item["title"]["value"], "New title");
    assert_eq!(item["number"]["value"], 4);
    assert_eq!(item["guests"]["value"][0], "Guest");
    assert_eq!(item["lyrics"]["synced"], "1.lrc");
}

async fn mixed_release() -> Lib {
    let lib = Lib::new().await;
    for i in 1..=3 {
        let path = format!("Set/{i}.flac");
        lib.add(&path, 310 + 50 * i, 2, &tagged(i));
        release(&lib, &path, if i == 3 { "minority" } else { "main" });
    }
    lib.scan().await;
    let mut tx = lib.db.begin_write().await.unwrap();
    let mut state = portable::current(&mut tx, 1).await.unwrap();
    assert_eq!(
        state.visible["album"]["musicBrainzRelease"]["value"],
        "main"
    );
    state.visible["album"]["year"] = json!({"value":1977,"source":"manual"});
    state.visible["tracks"][2]["guests"] = json!({"value":["Guest"],"source":"manual"});
    state.file = state.visible.clone();
    state.bindings = (0..state.ids.len()).map(Some).collect();
    portable::project(&mut tx, 1, &state).await.unwrap();
    portable::save(&mut tx, 1, &state).await.unwrap();
    tx.commit().await.unwrap();
    let bytes = melodico_core::collection::encode_album(&state.visible).unwrap();
    fs::write(lib.path("Set/melodico.json"), bytes).unwrap();
    lib.scan().await;
    let after = read(&lib).await;
    assert_eq!(after.issue, None);
    assert_eq!(after.visible, state.visible);
    assert_eq!(lib.count("SELECT year FROM albums").await, 1977);
    lib
}

#[tokio::test]
async fn a_mixed_release_compilation_round_trips_its_own_document() {
    let lib = mixed_release().await;
    lib.rename("Set/3.flac", "Set/renamed.flac");
    lib.scan().await;
    let renamed = read(&lib).await;
    assert_eq!(renamed.issue, None);
    assert_eq!(renamed.visible["tracks"][2]["guests"]["value"][0], "Guest");
    assert_eq!(renamed.visible["album"]["year"]["value"], 1977);
}

fn enlarge_tags(lib: &Lib, edition: &str) {
    let changed = Tags {
        genre: Some("Soundtrack".repeat(2200)),
        ..tagged(3)
    };
    lib.retag("Set/3.flac", &changed);
    release(lib, "Set/3.flac", edition);
}

#[tokio::test]
async fn verified_retags_keep_the_individual_edition_across_document_reads() {
    let mut lib = mixed_release().await;
    let doc = read(&lib).await.file;
    enlarge_tags(&lib, "minority");
    assert_eq!(lib.scan().await.changed, 1);
    let after = read(&lib).await;
    assert_ne!(
        after.tags["tracks"][2]["fingerprint"],
        doc["tracks"][2]["fingerprint"]
    );
    assert_eq!(after.track_releases[2].as_deref(), Some("minority"));
    assert_eq!(after.issue, None);
    assert_eq!(after.visible["tracks"][2]["guests"]["value"][0], "Guest");
    assert_eq!(lib.count("SELECT year FROM albums").await, 1977);

    lib.db.close().await;
    lib.db = melodico_core::db::Db::open(lib.data_dir()).await.unwrap();
    fs::write(
        lib.path("Set/melodico.json"),
        serde_json::to_vec_pretty(&doc).unwrap(),
    )
    .unwrap();
    lib.scan().await;
    let again = read(&lib).await;
    assert_eq!(again.issue, None);
    assert_eq!(again.visible, after.visible);

    // The same tags and duration cannot extend the previous verification to new audio.
    fs::remove_file(lib.path("Set/3.flac")).unwrap();
    lib.add("Set/3.flac", 820, 2, &tagged(3));
    release(&lib, "Set/3.flac", "minority");
    lib.scan().await;
    let replaced = read(&lib).await;
    assert_eq!(replaced.issue.as_deref(), Some("edition"));
    assert!(replaced.visible["tracks"][2]["guests"].is_null());
}

#[tokio::test]
async fn verified_audio_cannot_override_a_changed_individual_release() {
    let lib = mixed_release().await;
    enlarge_tags(&lib, "another");
    lib.scan().await;
    let changed = read(&lib).await;
    assert_eq!(changed.track_releases[2].as_deref(), Some("another"));
    assert_eq!(changed.issue.as_deref(), Some("edition"));
}
