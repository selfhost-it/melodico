mod common;
use common::{Lib, tags};
use lofty::prelude::{ItemKey, TagExt, TaggedFileExt};
use melodico_core::{config::media::MediaRoot, db::Db, library::albums::album};
use melodico_scanner::sync::issues::{self, Access, IssueState};
use serde_json::json;
use std::fs;

const ALLOWED: &[Access] = &[Access {
    root: MediaRoot::Music,
    reason: None,
}];

fn recording(lib: &Lib, hz: u32) {
    let mut tag = tags("Audio", "Singer", "Record");
    tag.track = Some(1);
    lib.add("Set/new.flac", hz, 2, &tag);
}

fn music(lib: &Lib, release: &str, hz: u32) {
    recording(lib, hz);
    let path = lib.path("Set/new.flac");
    let mut tagged = lofty::read_from_path(&path).unwrap();
    let tag = tagged.primary_tag_mut().unwrap();
    tag.insert_text(ItemKey::MusicBrainzReleaseId, release.into());
    tag.save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
}

fn document(lib: &Lib, year: i64) -> String {
    let doc = json!({"format":"melodico","schemaVersion":1,"type":"album",
        "album":{"year":{"value":year,"source":"manual"},"musicBrainzRelease":{"value":"original","source":"tags"}}});
    fs::write(lib.path("Set/melodico.json"), doc.to_string()).unwrap();
    doc.to_string()
}

async fn warning(lib: &Lib) -> i64 {
    let list = issues::list(&lib.db, ALLOWED, IssueState::Open, 0, 20)
        .await
        .unwrap();
    assert_eq!(list.open, 1);
    let row = &list.items[0];
    assert_eq!(row.kind, "edition");
    assert_eq!(serde_json::to_value(&row.after).unwrap()["tracks"], 1);
    row.id
}

#[tokio::test]
async fn ignore_survives_restart_but_confirmation_is_bound_to_the_actual_document_and_recordings() {
    let mut lib = Lib::new().await;
    music(&lib, "another", 310);
    document(&lib, 1928);
    lib.scan().await;
    let id = warning(&lib).await;
    assert!(issues::ignore(&lib.db, ALLOWED, id).await.unwrap());
    lib.db.close().await;
    lib.db = Db::open(lib.data_dir()).await.unwrap();
    let list = issues::list(&lib.db, ALLOWED, IssueState::Ignored, 0, 20)
        .await
        .unwrap();
    assert_eq!(list.open, 0);
    assert_eq!(list.items[0].id, id);
    assert_eq!(album(&lib.db, 1, 1).await.unwrap().year, None);
    let changed = document(&lib, 1934);
    assert!(
        !issues::recheck(&lib.db, ALLOWED, id, Some(&lib.root), None, true)
            .await
            .unwrap()
    );
    let latest = warning(&lib).await;
    assert_ne!(latest, id);
    assert_eq!(album(&lib.db, 1, 1).await.unwrap().year, None);
    assert!(
        issues::recheck(&lib.db, ALLOWED, latest, Some(&lib.root), None, true)
            .await
            .unwrap()
    );
    assert_eq!(album(&lib.db, 1, 1).await.unwrap().year, Some(1934));
    lib.scan().await;
    assert_eq!(album(&lib.db, 1, 1).await.unwrap().year, Some(1934));
    assert_eq!(
        fs::read_to_string(lib.path("Set/melodico.json")).unwrap(),
        changed
    );
    assert_eq!(
        issues::list(&lib.db, ALLOWED, IssueState::Open, 0, 20)
            .await
            .unwrap()
            .open,
        0
    );
    music(&lib, "third", 390);
    lib.scan().await;
    let new = warning(&lib).await;
    // The disk can also change before the file watcher runs.
    music(&lib, "fourth", 480);
    assert!(
        !issues::recheck(&lib.db, ALLOWED, new, Some(&lib.root), None, true)
            .await
            .unwrap()
    );
    assert_eq!(album(&lib.db, 1, 1).await.unwrap().year, None);
}

#[tokio::test]
async fn absent_release_ids_do_not_imply_a_different_edition() {
    for (audio_id, file_id) in [(true, false), (false, true), (false, false)] {
        let lib = Lib::new().await;
        recording(&lib, 298);
        let fingerprint =
            melodico_scanner::fingerprint::fingerprint(&lib.path("Set/new.flac")).unwrap();
        fs::remove_file(lib.path("Set/new.flac")).unwrap();
        if audio_id {
            music(&lib, "original", 345);
        } else {
            recording(&lib, 345);
        }
        let mut doc: serde_json::Value = serde_json::from_str(&document(&lib, 1990)).unwrap();
        doc["album"]["title"] = json!({"source":"tags","value":"Record"});
        doc["tracks"] = json!([{"path":"previous.flac","fingerprint":fingerprint,"durationMs":2000,
            "number":{"value":1,"source":"tags"}, "title":{"value":"Audio","source":"tags"},
            "artists":{"value":["Singer"],"source":"tags"},
            "guests":{"value":["Soloist"],"source":"manual"}}]);
        if !file_id {
            doc["album"]
                .as_object_mut()
                .unwrap()
                .remove("musicBrainzRelease");
        }
        let path = lib.path("Set/melodico.json");
        fs::write(&path, doc.to_string()).unwrap();
        for _ in 0..2 {
            lib.scan().await;
            let page = album(&lib.db, 1, 1).await.unwrap();
            assert_eq!(page.year, Some(1990));
            assert_eq!(page.discs[0].tracks[0].guests[0].name, "Soloist");
            let list = issues::list(&lib.db, ALLOWED, IssueState::Open, 0, 20)
                .await
                .unwrap();
            assert_eq!(list.open, 0, "audio={audio_id}, document={file_id}");
            assert_eq!(fs::read_to_string(&path).unwrap(), doc.to_string());
        }
    }
}
