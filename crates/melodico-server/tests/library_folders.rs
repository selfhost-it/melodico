//! The folders of the library API: navigation, and requests that try to leave the music
//! folder.

mod common;

use std::os::unix::fs::symlink;

use common::TestApp;
use common::library::{load, write_files};
use melodico_core::db::Db;
use melodico_core::library::folders::book_files;
use serde_json::{Value, json};

async fn folder(client: &reqwest::Client, app: &TestApp, path: &str) -> (u16, Value) {
    let url = url::Url::parse_with_params(&app.url("/api/folders"), [("path", path)]).unwrap();
    let response = client.get(url).send().await.unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap())
}

fn names(folder: &Value) -> Vec<&str> {
    let entries = folder["entries"].as_array().unwrap();
    entries
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn the_folders_show_the_disk_with_albums_tracks_and_untagged_files() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let music = app.music_dir();
    write_files(&music);
    std::fs::write(music.join(".DS_Store"), b"").unwrap();
    let (_, client) = app.user("anna", "listener").await;

    let (status, root) = folder(&client, &app, "").await;
    assert_eq!(status, 200);
    assert_eq!((&root["path"], &root["album"]), (&json!(""), &Value::Null));
    assert_eq!(names(&root), ["Miles Davis", "Nina Simone"]);
    let miles = &root["entries"][0];
    assert_eq!(
        (&miles["kind"], &miles["size"], &miles["untagged"]),
        (&json!("folder"), &json!(3000), &json!(true)),
        "the bytes of the tracks below; Blue in Green has no tags"
    );
    assert_eq!(root["entries"][1]["untagged"], false);
    assert_eq!(
        (&miles["tracks"], &miles["duration_ms"]),
        (&json!(2), &json!(900_000)),
        "the tracks below and their duration"
    );
    assert_eq!(
        (
            &root["entries"][1]["tracks"],
            &root["entries"][1]["duration_ms"]
        ),
        (&json!(1), &json!(600_000)),
        "a missing track does not count"
    );

    let (_, artist) = folder(&client, &app, "Miles Davis/").await;
    assert_eq!(artist["path"], "Miles Davis");
    assert_eq!(artist["entries"][0]["album_id"], 1);

    let (status, album) = folder(&client, &app, "Miles Davis/Kind of Blue").await;
    assert_eq!(status, 200);
    assert_eq!(album["album"], json!({"id": 1, "title": "Kind of Blue"}));
    assert_eq!(
        names(&album),
        ["01 So What.flac", "02 Blue in Green.flac", "cover.jpg"]
    );
    let entries = &album["entries"];
    assert_eq!(
        (&entries[0]["kind"], &entries[0]["track_id"]),
        (&json!("audio"), &json!(1))
    );
    assert_eq!(
        (&entries[0]["size"], &entries[0]["untagged"]),
        (&json!(4), &json!(false))
    );
    assert_eq!(
        (&entries[1]["track_id"], &entries[1]["untagged"]),
        (&json!(2), &json!(true))
    );
    assert_eq!(
        (&entries[2]["kind"], &entries[2]["track_id"]),
        (&json!("other"), &Value::Null)
    );
    assert_eq!(entries[0]["tags"]["title"], "So What", "the tags read");
    assert_eq!(
        (&entries[0]["tags"]["artists"], &entries[0]["tags"]["year"]),
        (&json!([]), &Value::Null),
        "a tag the file lacks"
    );
    assert_eq!(entries[1]["tags"]["title"], Value::Null);
    assert_eq!(
        (&entries[2]["tags"], &miles["tags"]),
        (&Value::Null, &Value::Null)
    );
    assert!(entries[2]["modified"].as_i64().unwrap() > 0);
    assert_eq!(
        (&entries[0]["tracks"], &entries[0]["duration_ms"]),
        (&json!(1), &json!(540_000))
    );
    assert_eq!(
        (&entries[2]["tracks"], &entries[2]["duration_ms"]),
        (&json!(0), &json!(0))
    );
    app.stop().await;
}

#[tokio::test]
async fn a_path_out_of_the_music_folder_is_refused() {
    let app = TestApp::start().await;
    let music = app.music_dir();
    write_files(&music);
    let outside = music.parent().unwrap().join("secrets");
    symlink(&outside, music.join("escape")).unwrap();
    symlink(music.join("Nina Simone"), music.join("Nina")).unwrap();
    let (_, client) = app.user("anna", "user").await;

    let (_, root) = folder(&client, &app, "").await;
    assert_eq!(
        names(&root),
        ["Miles Davis", "Nina", "Nina Simone"],
        "no link to outside"
    );
    let (status, nina) = folder(&client, &app, "Nina").await;
    assert_eq!((status, names(&nina)), (200, vec!["Pastel Blues"]));
    for path in [
        "..",
        "../secrets",
        "Miles Davis/../..",
        "Miles Davis/./Kind of Blue",
        "Miles Davis//Kind of Blue",
        "/etc",
        "escape",
        "escape/..",
    ] {
        let (status, body) = folder(&client, &app, path).await;
        assert_eq!(
            (status, &body["error"]["code"]),
            (400, &json!("invalid_path")),
            "{path}"
        );
    }
    for path in ["Nobody", "Miles Davis/Kind of Blue/cover.jpg"] {
        let (status, body) = folder(&client, &app, path).await;
        assert_eq!(
            (status, &body["error"]["code"]),
            (404, &json!("not_found")),
            "{path}"
        );
    }
    app.stop().await;
}

#[tokio::test]
async fn audiobook_folders_only_list_their_own_files_and_require_their_own_grant() {
    let app = TestApp::launch(common::Launch {
        audiobooks: true,
        ..common::Launch::default()
    })
    .await;
    let root = app.state.audiobooks_dir.as_ref().unwrap();
    let shelf = root.join("Fiction");
    std::fs::create_dir_all(&shelf).unwrap();
    std::fs::create_dir_all(app.music_dir().join("Music")).unwrap();
    symlink(app.music_dir(), root.join("escape")).unwrap();
    std::fs::create_dir_all(root.join(".hidden/sub")).unwrap();
    symlink(root.join(".hidden"), root.join("alias")).unwrap();
    std::fs::write(shelf.join("Book.m4b"), b"audio").unwrap();
    std::fs::write(shelf.join("cover.jpg"), b"image").unwrap();
    std::fs::write(shelf.join("new.M4B"), b"new").unwrap();
    std::fs::create_dir(shelf.join("Z")).unwrap();
    insert_book(&app.db).await;
    let (id, _) = app.user("reader", "listener").await;
    sqlx::query("UPDATE users SET lib_music=0, lib_audiobooks=1 WHERE id=?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let client = app.session(id, None, None).await;
    let info: Value = client
        .get(app.url("/api/server/info"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info["features"]["audiobooks"], true);
    let url = app.url("/api/folders/audiobooks");
    let get = |path: &str| {
        client
            .get(url::Url::parse_with_params(&url, [("path", path)]).unwrap())
            .send()
    };
    let top: Value = get("").await.unwrap().json().await.unwrap();
    assert_eq!(names(&top), ["Fiction"]);
    let books: Value = get("Fiction").await.unwrap().json().await.unwrap();
    assert_eq!(names(&books), ["Z", "Book.m4b", "cover.jpg", "new.M4B"]);
    for (entry, (kind, size)) in books["entries"].as_array().unwrap().iter().zip([
        ("folder", 0),
        ("audio", 5),
        ("other", 5),
        ("audio", 3),
    ]) {
        assert_eq!(entry["kind"], kind);
        assert_eq!(entry["size"], size);
        assert!(entry["modified"].as_i64().unwrap() > 0);
        if entry["name"] == "Book.m4b" {
            assert_eq!(entry["book_id"], 1);
            assert_eq!(entry["title"], "Book");
            assert_eq!(entry["duration_ms"], 1000);
        } else {
            assert!(entry["book_id"].is_null() && entry["title"].is_null());
            assert_eq!(entry["duration_ms"], 0);
        }
    }
    for path in [
        "..",
        "/Fiction",
        "escape",
        ".hidden",
        ".hidden/sub",
        "alias",
    ] {
        let response = get(path).await.unwrap();
        assert_eq!(response.status(), 400);
        assert_eq!(
            response.json::<Value>().await.unwrap()["error"]["code"],
            "invalid_path"
        );
    }
    assert_eq!(folder(&client, &app, "").await.0, 403);
    sqlx::query("UPDATE users SET lib_music=1, lib_audiobooks=0 WHERE id=?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let music = app.session(id, None, None).await;
    assert_eq!(music.get(&url).send().await.unwrap().status(), 403);
    app.stop().await;
}

async fn insert_book(db: &Db) {
    sqlx::raw_sql(
        "INSERT INTO audiobooks (id,folder_path,title,duration_ms,kind)
         VALUES (1,'Fiction','Book',1000,'m4b');
         INSERT INTO audiobook_files (book_id,path,fingerprint,duration_ms,ord)
         VALUES (1,'Fiction/Book.m4b','test',1000,0);",
    )
    .execute(db.write())
    .await
    .unwrap();
}

#[tokio::test]
async fn audiobook_files_match_exact_relative_paths_and_exclude_missing_books() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    insert_book(&db).await;
    let paths = ["Fiction/Book.m4b".to_owned()];
    let files = book_files(&db, &paths).await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "Book.m4b");
    let other = [
        "Book.m4b".to_owned(),
        "fiction/Book.m4b".to_owned(),
        "Fiction/%.m4b".to_owned(),
    ];
    assert!(book_files(&db, &other).await.unwrap().is_empty());
    sqlx::query("UPDATE audiobooks SET missing_since=1")
        .execute(db.write())
        .await
        .unwrap();
    assert!(book_files(&db, &paths).await.unwrap().is_empty());
}
