//! Exercise the real scanner, persisted portable state and the administrative recheck.
mod common;
#[path = "recording_recovery/review.rs"]
mod review;

use common::{Lib, tags};
use lofty::prelude::{ItemKey, TagExt, TaggedFileExt};
use melodico_scanner::{
    portable::{self, State},
    sync,
};
use serde_json::json;
use std::fs;
use synthlib::catalog::Tags;

const FILE: &str = "Album/1.flac";
const DOC: &str = "Album/melodico.json";
const A: &str = "00000000-0000-4000-8000-000000000001";
const B: &str = "00000000-0000-4000-8000-000000000002";

async fn load(lib: &Lib) -> State {
    portable::load(lib.db.read().acquire().await.unwrap().as_mut(), 1)
        .await
        .unwrap()
        .unwrap()
}

async fn save(lib: &Lib, state: &State) {
    let mut tx = lib.db.begin_write().await.unwrap();
    portable::project(&mut tx, 1, state).await.unwrap();
    portable::save(&mut tx, 1, state).await.unwrap();
    tx.commit().await.unwrap();
}

fn track(title: &str) -> Tags {
    Tags {
        track: Some(1),
        ..tags(title, "Band", "Record")
    }
}

fn replace(lib: &Lib, hz: u32, title: &str, recording: Option<&str>) {
    let path = lib.path(FILE);
    let before = fs::metadata(&path).ok().and_then(|f| f.modified().ok());
    if path.exists() {
        fs::remove_file(&path).unwrap();
    }
    lib.add(FILE, hz, 2, &track(title));
    if let Some(recording) = recording {
        let mut audio = lofty::read_from_path(&path).unwrap();
        audio
            .primary_tag_mut()
            .unwrap()
            .insert_text(ItemKey::MusicBrainzRecordingId, recording.into());
        audio
            .primary_tag()
            .unwrap()
            .save_to_path(&path, lofty::config::WriteOptions::default())
            .unwrap();
    }
    if let Some(before) = before {
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(before + std::time::Duration::from_secs(5))
            .unwrap();
    }
}

async fn setup(title: &str, recording: Option<&str>, include_id: bool) -> Lib {
    let lib = Lib::new().await;
    replace(&lib, 300, title, recording);
    lib.scan().await;
    let mut doc = portable::current(lib.db.read().acquire().await.unwrap().as_mut(), 1)
        .await
        .unwrap()
        .visible;
    let entry = &mut doc["tracks"][0];
    entry["title"] = json!({"source":"manual","value":"Song"});
    entry["guests"] = json!({"source":"manual","value":["Guest"]});
    entry["lyrics"] = json!({"synced":"1.lrc"});
    if !include_id {
        entry
            .as_object_mut()
            .unwrap()
            .remove("musicBrainzRecording");
    }
    fs::write(
        lib.path(DOC),
        melodico_core::collection::encode_album(&doc).unwrap(),
    )
    .unwrap();
    lib.scan().await;
    let mut state = load(&lib).await;
    let year = json!({"source":"manual","value":2001});
    state.visible["tracks"][0]["year"] = year.clone();
    state.local["tracks"][0]["year"] = year;
    save(&lib, &state).await;
    lib
}

async fn refresh(lib: &Lib) -> State {
    let _guard = sync::lock(1).await;
    sync::recovery::refresh(&lib.db, &lib.root, 1)
        .await
        .unwrap()
        .unwrap()
}

async fn rescan(lib: &mut Lib) {
    lib.db.close().await;
    lib.db = melodico_core::db::Db::open(lib.data_dir()).await.unwrap();
    let scope = melodico_scanner::Scope::partial(["Album".to_owned()]);
    melodico_scanner::scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
        .await
        .unwrap();
    lib.scan().await;
}

fn protected(state: &State) {
    assert_eq!(state.issue.as_deref(), Some("ambiguous"));
    assert_eq!(state.bindings[0], None);
    let track = &state.visible["tracks"][0];
    assert!(track["guests"].is_null() && track["lyrics"].is_null() && track["year"].is_null());
    assert!(state.local["tracks"][0]["year"].is_null());
}

async fn restored(lib: &Lib, state: &State) {
    assert_eq!(state.issue, None);
    assert_eq!(state.bindings[0], Some(0));
    let track = &state.visible["tracks"][0];
    assert_eq!(track["year"]["value"], 2001);
    assert_eq!(track["guests"]["value"][0], "Guest");
    assert_eq!(track["lyrics"]["synced"], "1.lrc");
    assert_eq!(lib.count("SELECT year FROM tracks WHERE id=1").await, 2001);
}

#[tokio::test]
async fn discordant_recording_id_stays_blocked_even_when_document_omits_it() {
    let mut lib = setup("Song", Some(A), false).await;
    let original = fs::read(lib.path(FILE)).unwrap();
    replace(&lib, 590, "Song", Some(B));
    lib.scan().await;
    let changed = load(&lib).await;
    protected(&changed);
    assert!(!changed.can_confirm_recording(0, 0));
    for _ in 0..2 {
        assert_eq!(refresh(&lib).await, changed);
    }
    rescan(&mut lib).await;
    protected(&refresh(&lib).await);
    fs::write(lib.path(FILE), original).unwrap();
    lib.scan().await;
    restored(&lib, &load(&lib).await).await;
}

#[tokio::test]
async fn accepted_document_title_is_valid_evidence_on_the_first_scan() {
    let mut lib = setup("Old title", None, false).await;
    replace(&lib, 710, "Song", None);
    lib.scan().await;
    restored(&lib, &load(&lib).await).await;
    restored(&lib, &refresh(&lib).await).await;
    rescan(&mut lib).await;
    restored(&lib, &load(&lib).await).await;
}

#[tokio::test]
async fn legacy_unbound_state_never_reuses_conflicting_musicbrainz_data() {
    for include_id in [false, true] {
        let lib = setup("Song", Some(A), include_id).await;
        replace(&lib, 710, "Song", Some(B));
        lib.scan().await;
        lib.exec("UPDATE album_documents SET state=json_remove(state,'$.held')")
            .await;
        let legacy = load(&lib).await;
        protected(&legacy);
        if include_id {
            assert!(!legacy.can_confirm_recording(0, 0));
        }
        protected(&refresh(&lib).await);
        protected(&refresh(&lib).await);
    }
}

#[tokio::test]
async fn a_second_candidate_rules_out_matching_by_title_and_position() {
    let lib = setup("Old title", None, false).await;
    replace(&lib, 740, "Song", None);
    lib.add("Album/2.flac", 750, 2, &track("Song"));
    lib.scan().await;
    protected(&load(&lib).await);
    protected(&refresh(&lib).await);
}

#[tokio::test]
async fn explicit_confirmation_can_recover_the_held_correction() {
    let mut lib = setup("Song", None, false).await;
    replace(&lib, 770, "Other title", None);
    lib.scan().await;
    let mut pending = refresh(&lib).await;
    protected(&pending);
    assert!(pending.can_confirm_recording(0, 0));
    pending.confirm_recording(0, 0);
    save(&lib, &pending).await;
    restored(&lib, &refresh(&lib).await).await;
    rescan(&mut lib).await;
    restored(&lib, &load(&lib).await).await;
}

#[tokio::test]
async fn rejecting_one_pair_survives_restart_but_does_not_cover_later_changes() {
    let mut lib = setup("Song", None, false).await;
    replace(&lib, 790, "Other title", None);
    lib.scan().await;
    let mut pending = load(&lib).await;
    protected(&pending);
    pending.different_recording(0, 0);
    save(&lib, &pending).await;
    assert_eq!(refresh(&lib).await.issue, None);
    rescan(&mut lib).await;
    let after = load(&lib).await;
    assert!(after.is_different_recording(0, 0));
    assert_eq!(after.issue, None);
    assert!(after.visible["tracks"][0]["guests"].is_null());
    assert_eq!(after.visible["tracks"][0]["title"]["value"], "Other title");
    replace(&lib, 890, "Third title", None);
    lib.scan().await;
    protected(&load(&lib).await);
}

#[tokio::test]
async fn database_only_confirmation_updates_tag_fields_and_keeps_private_values() {
    for partial in [true, false] {
        let lib = Lib::new().await;
        replace(&lib, 360, "First", None);
        if partial {
            lib.add("Album/2.flac", 770, 2, &track("Sibling"));
        }
        lib.scan().await;
        let mut state = portable::current(lib.db.read().acquire().await.unwrap().as_mut(), 1)
            .await
            .unwrap();
        if partial {
            let mut document = state.visible.clone();
            document["tracks"].as_array_mut().unwrap().remove(0);
            fs::write(
                lib.path(DOC),
                melodico_core::collection::encode_album(&document).unwrap(),
            )
            .unwrap();
            lib.scan().await;
            state = load(&lib).await;
        }
        let year = json!({"source":"manual","value":2001});
        state.local["tracks"][0]["year"] = year.clone();
        state.visible["tracks"][0]["year"] = year;
        save(&lib, &state).await;
        replace(&lib, 490, "Second", None);
        lib.scan().await;
        let mut pending = refresh(&lib).await;
        protected(&pending);
        assert_eq!(pending.file.is_null(), !partial);
        let slot = usize::from(partial);
        assert_eq!(
            pending.review_document()["tracks"][slot]["title"]["value"],
            "First"
        );
        assert_eq!(pending.held_album(0), Some("Record"));
        assert_eq!(pending.held_release(0), None);
        assert!(pending.can_confirm_recording(0, slot));
        pending.confirm_recording(0, slot);
        save(&lib, &pending).await;
        let confirmed = refresh(&lib).await;
        assert_eq!(confirmed.issue, None);
        assert_eq!(confirmed.visible["tracks"][0]["title"]["value"], "Second");
        assert_eq!(confirmed.visible["tracks"][0]["year"]["value"], 2001);
        assert_eq!(lib.path(DOC).exists(), partial);
    }
}

#[tokio::test]
async fn a_disputed_recording_does_not_conceal_an_external_field_conflict() {
    let lib = setup("Song", None, false).await;
    replace(&lib, 760, "Other title", None);
    lib.scan().await;
    let mut doc = load(&lib).await.file;
    doc["tracks"][0]["year"] = json!({"source":"manual","value":2004});
    fs::write(lib.path(DOC), doc.to_string()).unwrap();
    let mut pending = refresh(&lib).await;
    protected(&pending);
    pending.confirm_recording(0, 0);
    save(&lib, &pending).await;
    let confirmed = refresh(&lib).await;
    assert_eq!(confirmed.conflicts, ["/tracks/0/year"]);
    assert_eq!(confirmed.visible["tracks"][0]["year"]["value"], 2001);
    assert_eq!(confirmed.file["tracks"][0]["year"]["value"], 2004);
}

#[tokio::test]
async fn id_only_replacement_cannot_inherit_an_entry_without_a_recording_id() {
    let lib = setup("Song", Some(A), false).await;
    let original = load(&lib).await;
    replace(&lib, 300, "Song", Some(B));
    lib.scan().await;
    let next = load(&lib).await;
    assert_eq!(
        next.tags["tracks"][0]["fingerprint"],
        original.tags["tracks"][0]["fingerprint"]
    );
    assert_eq!(next.tags["tracks"][0]["musicBrainzRecording"]["value"], B);
    protected(&next);
    protected(&refresh(&lib).await);
}

#[tokio::test]
async fn a_second_candidate_outside_the_duration_window_does_not_create_a_tie() {
    let lib = setup("Old title", None, false).await;
    replace(&lib, 740, "Song", None);
    lib.add("Album/2.flac", 750, 5, &track("Song"));
    lib.scan().await;
    restored(&lib, &load(&lib).await).await;
    restored(&lib, &refresh(&lib).await).await;
}

#[tokio::test]
async fn returning_original_recovers_private_edits_after_multiple_rejections() {
    for count in [1, 2] {
        let mut lib = setup("Song", None, false).await;
        let original = fs::read(lib.path(FILE)).unwrap();
        for (hz, title) in [(780, "Second"), (910, "Third")].into_iter().take(count) {
            replace(&lib, hz, title, None);
            lib.scan().await;
            let mut pending = load(&lib).await;
            protected(&pending);
            pending.different_recording(0, 0);
            save(&lib, &pending).await;
            let rejected = refresh(&lib).await;
            assert_eq!(rejected.issue, None);
            assert!(rejected.visible["tracks"][0]["year"].is_null());
        }
        fs::write(lib.path(FILE), &original).unwrap();
        rescan(&mut lib).await;
        restored(&lib, &refresh(&lib).await).await;
    }
}

#[tokio::test]
async fn disputed_lyrics_are_neither_recovered_by_stem_nor_exposed_to_the_player() {
    use melodico_core::library::lyrics::source;
    for (hz, title) in [(710, "Another"), (300, "Song")] {
        let lib = setup("Song", Some(A), false).await;
        fs::write(lib.path("Album/1.lrc"), "[00:00.01]Original").unwrap();
        lib.scan().await;
        let old = source(&lib.db, 1).await.unwrap();
        assert!(old.body.is_some());
        let original = fs::read(lib.path(FILE)).unwrap();
        replace(&lib, hz, title, Some(B));
        lib.scan().await;
        let mut changed = load(&lib).await;
        protected(&changed);
        for rejected in [false, true] {
            if rejected {
                changed.different_recording(0, 0);
                save(&lib, &changed).await;
                lib.scan().await;
            }
            let item = source(&lib.db, 1).await.unwrap();
            assert!(item.ambiguous && item.body.is_none() && item.preferred_path.is_none());
            if hz != 300 {
                assert_eq!(lib.count("SELECT count(*) FROM track_lyrics l JOIN tracks t ON t.id=l.track_id AND t.fingerprint=l.fingerprint").await,0);
            }
        }
        fs::write(lib.path(FILE), original).unwrap();
        lib.scan().await;
        let back = source(&lib.db, 1).await.unwrap();
        assert!(!back.ambiguous);
        assert_eq!(back.body, old.body);
    }
}
