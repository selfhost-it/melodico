use std::path::Path;

use async_compression::tokio::bufread::GzipDecoder;
use serde_json::Value;
use sqlx::SqliteConnection;
use tokio::io::{AsyncReadExt, BufReader};

use super::{Rows, SCHEMA_VERSION, SECTIONS, Section, export, latest};
use crate::db::testing::{LIBRARY, USER_DATA, temp_db};
use crate::sessions::{self, NewSession};
use crate::users::{self, NewUser};

/// The tables that hold no user data: server settings, job history, migrations, the sessions and the
/// keys of the apps, which hold only secrets, the library read from the files, and the radio catalog.
const NOT_USER_DATA: [&str; 30] = [
    "_sqlx_migrations",
    "jobs",
    "sessions",
    "app_keys",
    "password_resets",
    "settings",
    "ai_cost_acks",
    "ai_functions",
    "ai_usage",
    "folders",
    "artists",
    "genres",
    "albums",
    "tracks",
    "audiobooks",
    "audiobook_files",
    "audiobook_chapters",
    "audiobook_save_order", // Request sequence numbers, independent of the listening position.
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
async fn the_users_are_exported_without_secrets() {
    let (dir, db) = temp_db().await;
    let user = NewUser {
        username: "giulia",
        display_name: "Giulia",
        role: "admin",
        password_hash: Some("$argon2id$secret"),
    };
    let id = users::create(&db, user).await.unwrap();
    let (_, session) = sessions::new_token();
    let new = NewSession {
        user_id: id,
        remember: true,
        ip: None,
        user_agent: None,
        client_label: None,
        auth_method: "password",
    };
    sessions::create(&db, &session, new, 1_000).await.unwrap();
    let file = export(&db, &dir.path().join("exports"), SECTIONS, || false)
        .await
        .unwrap();
    let json = read(&file).await;
    let users = json["sections"]["users"].as_array().unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0]["username"], "giulia");
    assert_eq!(users[0]["role"], "admin");
    assert_eq!(users[0]["perm_overrides"], serde_json::json!({}));
    let text = json.to_string();
    assert!(
        !text.contains("argon2") && !text.contains(&session),
        "{text}"
    );
}

#[tokio::test]
async fn the_user_data_goes_with_paths_and_names() {
    let (dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::raw_sql(USER_DATA).execute(db.write()).await.unwrap();
    let file = export(&db, &dir.path().join("exports"), SECTIONS, || false)
        .await
        .unwrap();
    let sections = &read(&file).await["sections"];
    let lengths: Vec<usize> = [
        "ratings",
        "favorites",
        "disabled_tracks",
        "plays",
        "play_stats",
    ]
    .iter()
    .map(|name| sections[name].as_array().unwrap().len())
    .collect();
    assert_eq!(lengths, [4, 3, 1, 5, 3]);
    let refs: Vec<&Value> = sections["ratings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["user_id"] == 1)
        .map(|row| &row["ref"])
        .collect();
    assert!(
        refs.contains(&&Value::from("Artist/Album/01.flac")),
        "{refs:?}"
    );
    assert!(refs.contains(&&Value::from("Artist/Album")), "{refs:?}");
    assert!(refs.contains(&&Value::from("Guest")), "{refs:?}");
    assert_eq!(sections["plays"][0]["path"], "Artist/Album/01.flac");
}

#[tokio::test]
async fn the_playlists_go_with_their_tracks_in_order() {
    let (dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::raw_sql(USER_DATA).execute(db.write()).await.unwrap();
    let id = crate::playlists::create(&db, 1, "Mix", "").await.unwrap();
    crate::playlists::add(&db, 1, id, &[2, 1, 2], None)
        .await
        .unwrap();
    sqlx::query("UPDATE playlist_tracks SET track_id = 99 WHERE position = 2")
        .execute(db.write())
        .await
        .unwrap();
    let file = export(&db, &dir.path().join("exports"), SECTIONS, || false)
        .await
        .unwrap();
    let playlist = &read(&file).await["sections"]["playlists"][0];
    assert_eq!(
        (&playlist["name"], &playlist["owner_id"]),
        (&"Mix".into(), &1.into())
    );
    let tracks: Vec<(&Value, &Value)> = playlist["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (&t["track_id"], &t["path"]))
        .collect();
    assert_eq!(
        tracks,
        [
            (&2.into(), &"Artist/Album/02.flac".into()),
            (&1.into(), &"Artist/Album/01.flac".into()),
            (&99.into(), &Value::Null),
        ]
    );
}

#[tokio::test]
async fn the_queue_goes_with_its_tracks_in_order() {
    let (dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::raw_sql(USER_DATA).execute(db.write()).await.unwrap();
    let queue = crate::queue::NewQueue {
        track_ids: vec![2, 99, 1],
        current_index: 2,
        position_ms: 1_500,
    };
    crate::queue::save(&db, 1, &queue, "melodico web")
        .await
        .unwrap();
    let file = export(&db, &dir.path().join("exports"), SECTIONS, || false)
        .await
        .unwrap();
    let row = &read(&file).await["sections"]["queue"][0];
    assert_eq!(
        (&row["user_id"], &row["current_index"], &row["position_ms"]),
        (&1.into(), &2.into(), &1_500.into())
    );
    assert_eq!(row["changed_by"], "melodico web");
    let paths: Vec<&Value> = row["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["path"])
        .collect();
    assert_eq!(
        paths,
        [
            &"Artist/Album/02.flac".into(),
            &Value::Null,
            &"Artist/Album/01.flac".into()
        ]
    );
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

#[tokio::test]
async fn audiobook_data_is_exported_without_source_paths() {
    let (dir, db) = temp_db().await;
    sqlx::raw_sql("INSERT INTO users (id,username,display_name) VALUES(1,'ada','Ada');
        INSERT INTO audiobooks (id,folder_path,title,kind,duration_ms) VALUES(1,'secret-folder','Story','files',3000);
        INSERT INTO audiobook_progress(user_id,book_id,chapter_idx,position_ms,finished) VALUES(1,1,1,1250,0);
        INSERT INTO audiobook_bookmarks(user_id,book_id,chapter_idx,position_ms,note) VALUES(1,1,0,120,'a note');")
        .execute(db.write()).await.unwrap();
    let file = export(&db, &dir.path().join("exports"), SECTIONS, || false)
        .await
        .unwrap();
    let sections = &read(&file).await["sections"];
    let row = &sections["audiobook_progress"][0];
    assert_eq!(row["position_ms"], 1250);
    assert_eq!(row["title"], "Story");
    assert_eq!(sections["audiobook_bookmarks"][0]["note"], "a note");
    assert!(!sections.to_string().contains("secret-folder"));
}
