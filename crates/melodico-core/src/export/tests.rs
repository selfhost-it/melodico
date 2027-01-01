mod user_data;

use std::path::Path;

use async_compression::tokio::bufread::GzipDecoder;
use serde_json::Value;
use sqlx::SqliteConnection;
use tokio::io::{AsyncReadExt, BufReader};

use super::{Rows, SCHEMA_VERSION, SECTIONS, Section, export, latest};
use crate::db::testing::temp_db;

/// The tables that hold no user data: server settings, job history, migrations, the sessions and the
/// keys of the apps, which hold only secrets, the scanned library, and the book and radio catalogs.
const NOT_USER_DATA: &[&str] = &[
    "scan_issues",
    "scan_issue_scope",
    "_sqlx_migrations",
    "jobs",
    "lyrics_batch",
    "lyrics_batch_tracks", // Shared job selection and checkpoints, independent of listener accounts.
    "sessions",
    "app_keys",
    "password_resets",
    "settings",
    "ai_cost_acks",
    "ai_functions",
    "ai_usage",
    "folders",
    "artists",
    "artist_profiles", // Shared artist metadata and synchronization state.
    "shared_profiles",
    "shared_portraits",
    "artist_updates",
    "artist_copies",
    "artist_refresh",
    "previous_portraits",
    "artist_rebind",
    "genres",
    "albums",
    "tracks",
    "track_waveforms",
    "sync_issues",
    "collection_plan",
    "collection_transfer",
    "collection_failures",
    "collection_copies",
    "book_documents",
    "album_documents",     // Shared metadata, independent of user accounts.
    "accepted_album_gaps", // Shared catalog diagnostics, independent of user accounts.
    "lyrics_references",   // Album-relative file references from shared documents.
    "track_lyrics",        // Shared recording data, without any listener or lookup history.
    "audiobooks",
    "audiobook_files",
    "audiobook_authors",
    "audiobook_chapters",
    "book_works",
    "book_editions",
    "book_authors",
    "book_work_authors",
    "audiobook_save_order", // Request sequence numbers, independent of the listening position.
    "queue_save_order",     // Sequence numbers of the same kind for the music queue.
    "track_artists",
    "track_genres",
    "album_genres",
    "radio_countries",
    "radio_stations",
    "radio_places",
    "search_items",
    "search_fts",
    "search_fts_data",
    "search_fts_idx",
    "search_fts_docsize",
    "search_fts_config",
];

/// A section of 10 000 rows that needs no table.
fn numbers(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(
        r#"WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000)
           SELECT json_object('i', i, 'name', 'track "' || i || '"') AS "row!: String" FROM n"#
    )
    .fetch(conn)
}

fn empty(conn: &mut SqliteConnection) -> Rows<'_> {
    sqlx::query_scalar!(r#"SELECT json_object('i', 1) AS "row!: String" WHERE 0"#).fetch(conn)
}

async fn read(path: &Path) -> Value {
    let file = tokio::fs::File::open(path).await.unwrap();
    let mut json = Vec::new();
    GzipDecoder::new(BufReader::new(file))
        .read_to_end(&mut json)
        .await
        .unwrap();
    serde_json::from_slice(&json).unwrap()
}

#[tokio::test]
async fn an_export_is_json_with_every_row() {
    let (dir, db) = temp_db().await;
    let exports = dir.path().join("exports");
    let sections = [
        Section {
            name: "numbers",
            tables: &[],
            rows: numbers,
        },
        Section {
            name: "none",
            tables: &[],
            rows: empty,
        },
    ];
    std::fs::create_dir_all(&exports).unwrap();
    for name in [
        "melodico-export-20261201-033000.json.gz.part",
        "notes.json.gz.part",
    ] {
        std::fs::write(exports.join(name), b"").unwrap();
    }
    let file = export(&db, &exports, &sections, || false).await.unwrap();
    let json = read(&file).await;
    assert_eq!(json["schema_version"], SCHEMA_VERSION);
    assert_eq!(json["melodico_version"], env!("CARGO_PKG_VERSION"));
    let exported_at = json["exported_at"].as_str().unwrap();
    assert!(
        exported_at.parse::<jiff::Timestamp>().is_ok(),
        "{exported_at}"
    );
    let numbers = json["sections"]["numbers"].as_array().unwrap();
    assert_eq!(numbers.len(), 10_000);
    assert_eq!(numbers[9_999]["i"], 10_000);
    assert_eq!(numbers[0]["name"], "track \"1\"");
    assert_eq!(json["sections"]["none"], serde_json::json!([]));
    assert_eq!(latest(&exports).await.unwrap(), Some(file.clone()));
    let mut names: Vec<String> = std::fs::read_dir(&exports)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    let name = file.file_name().unwrap().to_str().unwrap();
    assert_eq!(
        names,
        [name, "notes.json.gz.part"],
        "unfinished exports gone"
    );
}

#[tokio::test]
async fn the_export_of_a_new_database_is_json() {
    let (dir, db) = temp_db().await;
    let file = export(&db, &dir.path().join("exports"), SECTIONS, || false)
        .await
        .unwrap();
    let json = read(&file).await;
    assert!(json["sections"].is_object(), "{json}");
}

#[tokio::test]
async fn a_cancelled_export_leaves_no_file() {
    let (dir, db) = temp_db().await;
    let exports = dir.path().join("exports");
    let sections = [Section {
        name: "numbers",
        tables: &[],
        rows: numbers,
    }];
    let error = export(&db, &exports, &sections, || true).await.unwrap_err();
    assert!(error.ends_with(": cancelled"), "{error}");
    assert_eq!(std::fs::read_dir(&exports).unwrap().count(), 0);
}

#[tokio::test]
async fn every_table_is_exported_or_holds_no_user_data() {
    let (_dir, db) = temp_db().await;
    let tables = sqlx::query_scalar!(
        r#"SELECT name AS "name!: String" FROM sqlite_master
           WHERE type = 'table' AND name NOT LIKE 'sqlite_%'"#
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    assert!(tables.iter().any(|table| table == "settings"), "{tables:?}");
    for table in &tables {
        let exported = SECTIONS.iter().any(|s| s.tables.contains(&table.as_str()));
        assert!(
            exported || NOT_USER_DATA.contains(&table.as_str()),
            "table {table}: add it to a section of the export, or to NOT_USER_DATA"
        );
    }
}

#[tokio::test]
async fn the_latest_export_is_the_newest_complete_one() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(latest(&dir.path().join("missing")).await.unwrap(), None);
    for name in [
        "melodico-export-20261201-033000.json.gz",
        "melodico-export-20261203-120000.json.gz",
        "melodico-export-20261204-090000.json.gz.part",
        "melodico-export-notes.json.gz",
        "melodico-20261205-0330.db",
    ] {
        std::fs::write(dir.path().join(name), b"").unwrap();
    }
    assert_eq!(
        latest(dir.path()).await.unwrap(),
        Some(dir.path().join("melodico-export-20261203-120000.json.gz"))
    );
}
