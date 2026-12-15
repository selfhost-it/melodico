//! The folders of the library API: navigation, and requests that try to leave the music
//! folder.

mod common;

use std::os::unix::fs::symlink;

use common::TestApp;
use common::library::{load, write_files};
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
