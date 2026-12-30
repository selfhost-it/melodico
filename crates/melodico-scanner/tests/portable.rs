mod common;
use common::{Lib, tags};
use melodico_core::{
    collection::validate_album,
    library::albums::album,
    search::{Kind, matches},
};
use melodico_scanner::{
    fingerprint::fingerprint,
    portable::{self, State},
};
use serde_json::{Value, json};
use std::fs;
use synthlib::catalog::Tags;

fn document(album: Value, tracks: Value) -> Value {
    let mut doc = json!({"format":"melodico","schemaVersion":1,"type":"album"});
    doc["album"] = album;
    doc["tracks"] = tracks;
    doc
}

fn write(lib: &Lib, dir: &str, doc: &Value) {
    fs::write(lib.path(dir).join("melodico.json"), doc.to_string()).unwrap();
}

async fn state(lib: &Lib, album: i64) -> State {
    let mut tx = lib.db.read().acquire().await.unwrap();
    portable::load(&mut tx, album).await.unwrap().unwrap()
}

fn tagged() -> Tags {
    Tags {
        year: Some(1998),
        genre: Some("Original".into()),
        track: Some(2),
        ..tags("Audio", "Singer", "Record")
    }
}

#[tokio::test]
async fn offline_multidisc_compilation_reconstructs_search_and_credits_once() {
    let lib = Lib::new().await;
    lib.add("Set/CD1/01.flac", 300, 2, &tagged());
    lib.add("Set/Disc 2/01.flac", 420, 2, &tagged());
    let first = fingerprint(&lib.path("Set/CD1/01.flac")).unwrap();
    let second = fingerprint(&lib.path("Set/Disc 2/01.flac")).unwrap();
    let doc = document(
        json!({
            "title":{"value":"Anthology","source":"manual"},"year":{"value":1996,"source":"deezer"},
            "artists":{"value":["Collective"],"source":"manual"},
            "genres":{"value":["Electronic","Jazz","jazz"],"source":"manual"},
            "compilation":{"value":true,"source":"manual"}
        }),
        json!([
            {"path":"Disc 2/01.flac","fingerprint":second,
             "title":{"value":"Finale","source":"manual"},
             "artists":{"value":["Lead","Partner"],"source":"manual"},
             "guests":{"value":["Guest","GUEST","Lead"],"source":"manual"},
             "genres":{"value":["Instrumental","instrumental"],"source":"manual"},
             "trackGain":{"value":-4.0,"source":"manual"}},
            {"path":"CD1/01.flac","fingerprint":first,"number":{"value":1,"source":"deezer"}}
        ]),
    );
    write(&lib, "Set", &doc);
    write(
        &lib,
        "Set/CD1",
        &document(
            json!({"title":{"value":"Wrong","source":"manual"}}),
            json!([]),
        ),
    );
    lib.scan().await;
    let id = lib.count("SELECT id FROM albums").await;
    let page = album(&lib.db, 1, id).await.unwrap();
    assert_eq!(page.title, "Anthology");
    assert_eq!(page.artist.as_deref(), Some("Collective"));
    assert_eq!(page.year, Some(1996));
    assert_eq!(page.release_date, None);
    assert_eq!(page.genres[0].name, "Electronic");
    assert_eq!(page.genres.len(), 2);
    assert_eq!(page.disc_count, 2);
    let first = &page.discs[0].tracks[0];
    assert_eq!(first.title, "Audio");
    assert_eq!(first.number, Some(1));
    let second = &page.discs[1].tracks[0];
    assert_eq!(second.title, "Finale");
    assert_eq!(second.guests.len(), 1);
    assert_eq!(second.guests[0].name, "Guest");
    assert_eq!(second.artists.len(), 2);
    assert_eq!(second.genres.len(), 1);
    assert_eq!(second.replay_gain.track_gain, Some(-4.0));
    for (kind, q) in [
        (Kind::Track, "finale"),
        (Kind::Album, "anthology"),
        (Kind::Artist, "guest"),
    ] {
        assert_eq!(matches(&lib.db, kind, q).await.unwrap().len(), 1);
    }
    assert_eq!(lib.count("SELECT is_compilation FROM albums").await, 1);
    let before = state(&lib, id).await;
    validate_album(&before.visible).unwrap();
    assert_eq!(before.file, doc);
    assert_eq!(before.visible["tracks"][1]["path"], "Disc 2/01.flac");
    assert_eq!(before.tags["album"]["year"]["value"], 1998);
    lib.rename("Set", "Collection/Set");
    assert_eq!(lib.scan().await.moved, 2);
    assert_eq!(state(&lib, id).await, before);
    assert_eq!(lib.scan().await.unchanged, 2);
    assert_eq!(lib.count("SELECT COUNT(*) FROM album_documents").await, 1);
    assert_eq!(lib.count("SELECT COUNT(*) FROM tracks").await, 2);
}

#[tokio::test]
async fn malformed_and_future_documents_never_partially_apply_or_stop_other_folders() {
    let lib = Lib::new().await;
    for dir in ["Future", "Broken", "Good"] {
        lib.add(&format!("{dir}/song.flac"), 440, 1, &tagged());
        let mut doc = document(
            json!({"title":{"value":"Imported","source":"manual"}}),
            json!([]),
        );
        match dir {
            "Future" => doc["schemaVersion"] = json!(999),
            "Broken" => doc["tracks"] = json!([{"path":"missing.flac"}]),
            _ => {}
        }
        write(&lib, dir, &doc);
    }
    assert_eq!(lib.scan().await.added, 3);
    assert_eq!(
        lib.count("SELECT COUNT(*) FROM albums WHERE title='Imported'")
            .await,
        1
    );
    assert_eq!(
        lib.count("SELECT COUNT(*) FROM albums WHERE title='Record'")
            .await,
        2
    );
    for issue in ["invalid", "future"] {
        let id = sqlx::query_scalar(
            "SELECT album_id FROM album_documents WHERE json_extract(state,'$.issue')=?",
        )
        .bind(issue)
        .fetch_one(lib.db.read())
        .await
        .unwrap();
        let bad = state(&lib, id).await;
        assert!(bad.file.is_null());
        if issue == "invalid" {
            assert!(bad.detail.unwrap().contains("/tracks/0/fingerprint"));
        }
    }
}

#[tokio::test]
async fn a_direct_edit_without_a_source_change_wins_before_new_audio_tags() {
    let lib = Lib::new().await;
    lib.add("Set/01.flac", 300, 2, &tagged());
    let print = fingerprint(&lib.path("Set/01.flac")).unwrap();
    let mut doc = document(
        json!({"year":{"value":1998,"source":"tags"},
           "genres":{"value":["Ambient"],"source":"manual"}}),
        json!([{"path":"01.flac","fingerprint":print,"title":{"value":"Audio","source":"tags"},
                    "number":{"value":2,"source":"tags"},"year":{"value":2000,"source":"deezer"}}]),
    );
    write(&lib, "Set", &doc);
    lib.scan().await;
    let id = lib.count("SELECT id FROM albums").await;
    doc["album"]["year"]["value"] = json!(1976);
    write(&lib, "Set", &doc);
    let changed = Tags {
        title: Some("New title".into()),
        year: Some(2022),
        genre: Some("Rock".into()),
        track: Some(6),
        ..tagged()
    };
    lib.retag("Set/01.flac", &changed);
    assert_eq!(lib.scan().await.changed, 1);
    let page = album(&lib.db, 1, id).await.unwrap();
    assert_eq!(page.year, Some(1976));
    assert_eq!(page.genres[0].name, "Ambient");
    let track = &page.discs[0].tracks[0];
    assert_eq!(track.number, Some(6));
    assert_eq!(track.year, Some(2000));
    assert_eq!(track.title, "New title");
    let after = state(&lib, id).await;
    assert_eq!(after.visible["album"]["year"]["source"], "manual");
    assert!(after.changed);
    assert_eq!(after.tags["album"]["year"]["value"], 2022);
    assert_eq!(after.file, doc);
    assert_eq!(lib.scan().await.unchanged, 1);
    assert_eq!(state(&lib, id).await, after);
}

#[tokio::test]
async fn unique_rename_keeps_the_correction_and_updates_only_the_internal_reference() {
    let lib = Lib::new().await;
    lib.add("Set/01.flac", 300, 2, &tagged());
    let print = fingerprint(&lib.path("Set/01.flac")).unwrap();
    let doc = document(
        json!({}),
        json!([{"path":"01.flac","fingerprint":print,
             "title":{"value":"New title","source":"manual"}}]),
    );
    write(&lib, "Set", &doc);
    lib.scan().await;
    let id = lib.count("SELECT id FROM albums").await;
    lib.rename("Set/01.flac", "Set/new.flac");
    assert_eq!(lib.scan().await.moved, 1);
    let next = state(&lib, id).await;
    assert_eq!(next.visible["tracks"][0]["title"]["value"], "New title");
    assert_eq!(next.visible["tracks"][0]["path"], "new.flac");
    assert!(next.changed);
    assert_eq!(
        fs::read_to_string(lib.path("Set/melodico.json")).unwrap(),
        doc.to_string()
    );
}

#[tokio::test]
async fn a_partial_document_uses_the_preexisting_database_per_field_then_audio_tags() {
    use melodico_scanner::imports::{Import, apply};
    let lib = Lib::new().await;
    lib.add("Set/01.flac", 300, 2, &tagged());
    lib.scan().await;
    let id = lib.count("SELECT id FROM albums").await;
    let import = Import {
        album_id: id,
        deezer_album_id: 1234,
        release_date: Some("1997".to_owned()),
        genres: Some(vec!["Folk".to_owned()]),
        mapping: "[]".into(),
        ..Import::default()
    };
    let mut tx = lib.db.begin_write().await.unwrap();
    apply(&mut tx, &import).await.unwrap();
    tx.commit().await.unwrap();
    let print = fingerprint(&lib.path("Set/01.flac")).unwrap();
    let doc = document(
        json!({"year":{"value":1996,"source":"tags"}}),
        json!([{"path":"01.flac","fingerprint":print,"number":{"value":3,"source":"manual"}}]),
    );
    write(&lib, "Set", &doc);
    lib.retag("Set/01.flac", &tagged());
    lib.scan().await;
    let page = album(&lib.db, 1, id).await.unwrap();
    assert_eq!(page.year, Some(1996));
    assert_eq!(page.release_date.as_deref(), Some("1997"));
    assert_eq!(page.genres[0].name, "Folk");
    let track = &page.discs[0].tracks[0];
    assert_eq!(track.title, "Audio");
    assert_eq!(track.number, Some(3));
    let after = state(&lib, id).await;
    assert_eq!(after.fallback["album"]["year"]["value"], 1997);
    assert_eq!(after.tags["album"]["year"]["value"], 1998);
    assert_eq!(after.visible["album"]["year"]["source"], "tags");
    assert_eq!(after.visible["album"]["genres"]["source"], "deezer");
    validate_album(&after.visible).unwrap();
    assert_eq!(lib.scan().await.unchanged, 1);
    assert_eq!(state(&lib, id).await, after);
}

#[tokio::test]
async fn a_new_release_id_prevents_old_edition_data_from_being_applied() {
    use lofty::prelude::{ItemKey, TagExt, TaggedFileExt};
    let lib = Lib::new().await;
    lib.add("Set/new.flac", 300, 2, &tagged());
    let path = lib.path("Set/new.flac");
    let mut tagged = lofty::read_from_path(&path).unwrap();
    let tag = tagged.primary_tag_mut().unwrap();
    tag.insert_text(ItemKey::MusicBrainzReleaseId, "new-edition".into());
    tag.insert_text(ItemKey::MusicBrainzReleaseGroupId, "family".into());
    tag.save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    let mut doc = document(
        json!({"year":{"value":1900,"source":"manual"},
         "title":{"value":"Record","source":"tags"},
         "musicBrainzRelease":{"value":"original","source":"tags"},
         "musicBrainzReleaseGroup":{"value":"family","source":"tags"}}),
        json!([{"path":"old.mp3","fingerprint":"100:0123456789abcdef0123456789abcdef",
            "durationMs":2000,"title":{"value":"Audio","source":"tags"},
            "artists":{"value":["Singer"],"source":"tags"},"number":{"value":2,"source":"tags"},
            "guests":{"value":["Wrong"],"source":"manual"}}]),
    );
    doc["cover"] = json!({"path":"cover.jpg"});
    let cover = lib.path("Set/cover.jpg");
    synthlib::image::write("#123456", &cover).unwrap();
    let original = fs::read(&cover).unwrap();
    write(&lib, "Set", &doc);
    lib.scan().await;
    let id = lib.count("SELECT id FROM albums").await;
    assert_eq!(state(&lib, id).await.issue.as_deref(), Some("edition"));
    let page = album(&lib.db, 1, id).await.unwrap();
    assert_eq!(page.year, Some(1998));
    assert!(page.cover_hash.is_none());
    assert_eq!(fs::read(&cover).unwrap(), original);
    // A prior server-side choice is specific to the old edition too.
    lib.exec(
        r#"UPDATE albums SET cover_source='deezer', cover_ref='8', cover_hash='old',
        override_values='{"cover_source":"deezer","cover_ref":"8","cover_hash":"old"}',
        file_values=json_remove(file_values,'$.cover_stamp')"#,
    )
    .await;
    lib.scan().await;
    assert!(album(&lib.db, 1, id).await.unwrap().cover_hash.is_none());
    assert_eq!(fs::read(&cover).unwrap(), original);
    assert_eq!(page.discs[0].tracks[0].guests, []);
    assert_eq!(
        fs::read_to_string(lib.path("Set/melodico.json")).unwrap(),
        doc.to_string()
    );
}

#[path = "portable/artwork.rs"]
mod artwork;
