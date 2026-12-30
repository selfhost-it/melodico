//! Metadata-only work and durable decisions across full scans, partial scans and restart.
mod common;

use common::{Lib, tags};
use melodico_core::{
    collection::{encode_album, validate_album},
    db::Db,
};
use melodico_scanner::{
    Scope,
    portable::{State, load, project, save},
    scan_with,
};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::symlink};

fn document(year: i64, genre: &str) -> Value {
    json!({"format":"melodico","schemaVersion":1,"type":"album","album":{
        "title":{"value":"From document","source":"manual"},
        "year":{"value":year,"source":"tags"},
        "genres":{"value":[genre],"source":"deezer"}}})
}

fn write(lib: &Lib, doc: &Value) {
    fs::write(lib.path("A/melodico.json"), doc.to_string()).unwrap();
}

async fn known() -> Lib {
    let lib = Lib::new().await;
    lib.add(
        "A/CD1/01.flac",
        300,
        2,
        &tags("Audio", "Artist", "Original"),
    );
    write(&lib, &document(1976, "Jazz"));
    lib.scan().await;
    lib
}

async fn state(lib: &Lib) -> State {
    let mut db = lib.db.read().acquire().await.unwrap();
    load(&mut db, 1).await.unwrap().unwrap()
}

async fn apply(lib: &Lib, state: &State) {
    let mut tx = lib.db.begin_write().await.unwrap();
    project(&mut tx, 1, state).await.unwrap();
    save(&mut tx, 1, state).await.unwrap();
    tx.commit().await.unwrap();
}

async fn restart(lib: &mut Lib) {
    lib.db.close().await;
    lib.db = Db::open(lib.data_dir()).await.unwrap();
}

async fn partial(lib: &Lib, dir: &str) {
    let scope = Scope::partial([dir.to_owned()]);
    let result = scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
        .await
        .unwrap();
    assert_eq!((result.changed, result.added, result.moved), (0, 0, 0));
}

#[tokio::test]
async fn addition_move_and_removal_are_scoped_even_below_a_disc() {
    let lib = Lib::new().await;
    lib.add("A/CD1/01.flac", 300, 2, &tags("Audio", "Artist", "A"));
    lib.add("B/01.flac", 400, 2, &tags("Other", "Artist", "B"));
    lib.scan().await;
    assert_eq!(lib.count("SELECT COUNT(*) FROM album_documents").await, 0);
    write(&lib, &document(1976, "Jazz"));
    partial(&lib, "B").await;
    assert_eq!(lib.count("SELECT COUNT(*) FROM album_documents").await, 0);
    partial(&lib, "A/CD1").await;
    assert_eq!(
        lib.count("SELECT COUNT(*) FROM albums WHERE year=1976")
            .await,
        1
    );
    lib.rename("A/melodico.json", "B/melodico.json");
    lib.scan().await;
    assert_eq!(
        lib.count("SELECT COUNT(*) FROM albums WHERE year=1976")
            .await,
        2
    );
    assert_eq!(
        lib.count(
            "SELECT COUNT(*) FROM album_documents WHERE json_extract(state,'$.issue')='missing'"
        )
        .await,
        1
    );
}

#[tokio::test]
async fn errors_keep_the_previous_metadata_and_recover_with_only_a_document_edit() {
    let mut lib = known().await;
    let before = state(&lib).await;
    let mut doc = document(1982, "Pop");
    doc["tracks"] = json!([{"path":"bad.flac"}]);
    write(&lib, &doc);
    partial(&lib, "A").await;
    let invalid = state(&lib).await;
    assert_eq!(invalid.issue.as_deref(), Some("invalid"));
    assert_eq!(invalid.visible, before.visible);
    doc["schemaVersion"] = json!(999);
    write(&lib, &doc);
    lib.scan().await;
    restart(&mut lib).await;
    lib.scan().await;
    let future = state(&lib).await;
    assert_eq!(future.issue.as_deref(), Some("future"));
    assert_eq!(future.visible, before.visible);
    assert_eq!(future.file, before.file);
    assert_eq!(
        fs::read_to_string(lib.path("A/melodico.json")).unwrap(),
        doc.to_string()
    );
    write(&lib, &document(1982, "Pop"));
    partial(&lib, "A").await;
    let corrected = state(&lib).await;
    assert_eq!(corrected.issue, None);
    assert_eq!(corrected.visible["album"]["year"]["source"], "manual");
    assert_eq!(lib.count("SELECT year FROM albums").await, 1982);
}

#[tokio::test]
async fn local_corrections_and_conflicts_survive_restart_and_clear_after_resolution() {
    let mut lib = known().await;
    let mut before = state(&lib).await;
    let correction = json!({"value":1977,"source":"manual"});
    before.visible["album"]["year"] = correction.clone();
    before.local["album"]["year"] = correction;
    apply(&lib, &before).await;
    lib.scan().await;
    restart(&mut lib).await;
    partial(&lib, "A").await;
    assert_eq!(lib.count("SELECT year FROM albums").await, 1977);
    assert_eq!(state(&lib).await.conflicts, [] as [String; 0]);
    write(&lib, &document(1978, "Rock"));
    partial(&lib, "A").await;
    let mut conflict = state(&lib).await;
    assert_eq!(conflict.conflicts, ["/album/year"]);
    assert_eq!(conflict.visible["album"]["genres"]["value"][0], "Rock");
    assert_eq!(lib.count("SELECT year FROM albums").await, 1977);
    restart(&mut lib).await;
    lib.scan().await;
    assert_eq!(state(&lib).await, conflict);
    conflict.conflicts.clear();
    apply(&lib, &conflict).await;
    partial(&lib, "A").await;
    assert_eq!(state(&lib).await.conflicts, [] as [String; 0]);
    write(&lib, &document(1977, "Rock"));
    lib.scan().await;
    assert_eq!(state(&lib).await.conflicts, [] as [String; 0]);
}

#[tokio::test]
async fn a_pending_write_protects_the_whole_displayed_version_and_its_digest() {
    let lib = known().await;
    let mut before = state(&lib).await;
    melodico_core::settings::save(
        &lib.db,
        &[("storage.music.metadata", json!("album").to_string())],
    )
    .await
    .unwrap();
    before.pending = true;
    before.visible["album"]["year"] = json!({"value":1977,"source":"manual"});
    before.local["album"]["year"] = before.visible["album"]["year"].clone();
    apply(&lib, &before).await;
    write(&lib, &document(1978, "Pop"));
    lib.scan().await;
    let next = state(&lib).await;
    assert!(next.pending);
    assert_eq!(next.baseline_hash, before.baseline_hash);
    assert_eq!(next.visible, before.visible);
    assert_eq!(next.file, document(1978, "Pop"));
    assert_eq!(next.conflicts, ["/album/genres", "/album/year"]);
}

#[tokio::test]
async fn unreadable_is_not_missing_and_a_confirmed_removal_stays_quiet() {
    let mut lib = known().await;
    let file = lib.path("A/melodico.json");
    let before = state(&lib).await;
    lib.rename("A/melodico.json", "A/saved");
    symlink("saved", &file).unwrap();
    lib.scan().await;
    let issue = state(&lib).await;
    assert_eq!(issue.issue.as_deref(), Some("unreadable"));
    assert_eq!(issue.visible, before.visible);
    fs::remove_file(&file).unwrap();
    partial(&lib, "A").await;
    let mut removed = state(&lib).await;
    assert_eq!(removed.issue.as_deref(), Some("missing"));
    assert_eq!(removed.visible, before.visible);
    removed.keep_database = true;
    removed.issue = None;
    apply(&lib, &removed).await;
    restart(&mut lib).await;
    partial(&lib, "A").await;
    lib.scan().await;
    assert_eq!(state(&lib).await, removed);
    assert!(!file.exists());
}

#[path = "portable_changes/first_import.rs"]
mod first_import;

#[tokio::test]
async fn no_catalog_writes_for_unchanged_files_reformatting_or_a_format_upgrade() {
    let lib = known().await;
    let file = lib.path("A/melodico.json");
    let before = state(&lib).await;
    assert_eq!(before.file["schemaVersion"], 1);
    lib.exec("CREATE TRIGGER monitor_albums BEFORE UPDATE ON albums BEGIN SELECT RAISE(FAIL,'unexpected album write'); END").await;
    lib.exec("CREATE TRIGGER monitor_tracks BEFORE UPDATE ON tracks BEGIN SELECT RAISE(FAIL,'unexpected track write'); END").await;
    lib.scan().await;
    partial(&lib, "A").await;
    assert_eq!(state(&lib).await, before);
    fs::write(&file, serde_json::to_vec_pretty(&before.file).unwrap()).unwrap();
    partial(&lib, "A").await;
    let after = state(&lib).await;
    assert_eq!(after.visible, before.visible);
    assert_eq!(after.file, before.file);
    assert_ne!(after.baseline_hash, before.baseline_hash);
    fs::write(&file, encode_album(&before.file).unwrap()).unwrap();
    lib.scan().await;
    let upgraded = state(&lib).await;
    validate_album(&upgraded.visible).unwrap();
    assert_eq!(upgraded.file["schemaVersion"], 2);
    assert_eq!(upgraded.visible, before.visible);
    assert!(!upgraded.changed);
    lib.scan().await;
    assert_eq!(state(&lib).await, upgraded);
}

#[tokio::test]
async fn the_watcher_echo_of_a_local_write_neither_reindexes_nor_forges_a_manual_edit() {
    let lib = known().await;
    let mut own = state(&lib).await;
    own.visible["album"]["year"] = json!({"value":1980,"source":"tags"});
    own.file = own.visible.clone();
    own.bindings = vec![Some(0)];
    let bytes = encode_album(&own.file).unwrap();
    own.baseline_hash = Some(melodico_scanner::covers::hash(&bytes));
    own.observed_hash.clone_from(&own.baseline_hash);
    fs::write(lib.path("A/melodico.json"), bytes).unwrap();
    apply(&lib, &own).await;
    lib.exec("CREATE TRIGGER monitor_albums BEFORE UPDATE ON albums BEGIN SELECT RAISE(FAIL,'unexpected album write'); END").await;
    partial(&lib, "A").await;
    assert_eq!(state(&lib).await, own);
    lib.scan().await;
    assert_eq!(state(&lib).await, own);
}

#[tokio::test]
async fn an_unmounted_library_never_reports_a_missing_document() {
    let lib = known().await;
    let before = state(&lib).await;
    let offline = lib.root.with_file_name("offline");
    fs::rename(&lib.root, &offline).unwrap();
    assert!(matches!(
        lib.try_scan().await,
        Err(melodico_scanner::ScanError::Refused(_))
    ));
    assert_eq!(state(&lib).await, before);
}

#[tokio::test]
async fn a_second_server_reads_the_disk_without_private_database_corrections() {
    let lib = known().await;
    let mut previous = state(&lib).await;
    previous.local["album"]["year"] = json!({"value":1977,"source":"manual"});
    previous.visible["album"]["year"] = previous.local["album"]["year"].clone();
    apply(&lib, &previous).await;
    lib.scan().await;
    let (_data, other) = melodico_core::db::testing::temp_db().await;
    melodico_scanner::scan(&other, &lib.events, &lib.root)
        .await
        .unwrap();
    let year: i64 = sqlx::query_scalar("SELECT year FROM albums")
        .fetch_one(other.read())
        .await
        .unwrap();
    assert_eq!(year, 1976);
    assert_eq!(lib.count("SELECT year FROM albums").await, 1977);
}

#[tokio::test]
async fn a_scan_repairs_an_old_track_path_without_upgrading_the_format() {
    use melodico_core::settings::{
        self,
        storage::{Category, Destination},
    };
    let lib = known().await;
    let mut doc = state(&lib).await.visible;
    doc["schemaVersion"] = json!(1);
    write(&lib, &doc);
    lib.scan().await;
    settings::save(
        &lib.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    lib.rename("A/CD1/01.flac", "A/CD1/renamed.flac");
    lib.scan().await;
    let read = || {
        melodico_core::collection::read_album(&fs::read(lib.path("A/melodico.json")).unwrap())
            .unwrap()
    };
    let repaired = read();
    assert_eq!(repaired["tracks"][0]["path"], "CD1/renamed.flac");
    assert_eq!(repaired["schemaVersion"], 1);
    melodico_scanner::sync::upgrade::opened(&lib.db, &lib.root, 1)
        .await
        .unwrap();
    assert_eq!(read()["schemaVersion"], 2);
}

#[tokio::test]
async fn conversion_after_a_destination_switch_preserves_the_original_file_values() {
    use melodico_core::settings::{
        self,
        storage::{Category, Destination},
    };
    let lib = known().await;
    let mut doc = state(&lib).await.visible;
    doc["schemaVersion"] = json!(1);
    write(&lib, &doc);
    lib.scan().await;
    lib.rename("A/CD1/01.flac", "A/CD1/renamed.flac");
    lib.scan().await;
    assert!(state(&lib).await.changed);
    settings::save(
        &lib.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    melodico_scanner::sync::upgrade::opened(&lib.db, &lib.root, 1)
        .await
        .unwrap();
    doc["schemaVersion"] = json!(2);
    assert_eq!(
        melodico_core::collection::read_album(&fs::read(lib.path("A/melodico.json")).unwrap())
            .unwrap(),
        doc
    );
}
