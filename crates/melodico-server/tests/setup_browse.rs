//! The folders of the configuration as the setup browses them: `POST /api/setup/folders`.

mod common;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use common::{Launch, TestApp};
use melodico_server::Site;
use melodico_server::setup::Setup;
use serde_json::{Value, json};

const CODE: &str = "ABCD-EFGH";
const WRONG: &str = "ABCD-EFGJ";

async fn waiting() -> TestApp {
    TestApp::start_full(Site::default(), Setup::with_code(CODE)).await
}

/// The status and the body of the folder `path` of `root`, asked with `code`.
async fn browse(app: &TestApp, code: &str, root: &str, path: &str) -> (u16, Value) {
    let response = app
        .client
        .post(app.url("/api/setup/folders"))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({ "code": code, "root": root, "path": path }))
        .send()
        .await
        .unwrap();
    (
        response.status().as_u16(),
        response.json().await.unwrap_or_default(),
    )
}

/// The status and the error code of a refusal, which lists nothing.
async fn refused(app: &TestApp, code: &str, root: &str, path: &str) -> (u16, String) {
    let (status, body) = browse(app, code, root, path).await;
    assert_eq!(body.get("folders"), None, "{path}: {body}");
    let error = body["error"]["code"].as_str().unwrap_or_default();
    (status, error.to_owned())
}

fn error(status: u16, code: &str) -> (u16, String) {
    (status, code.to_owned())
}

#[tokio::test]
async fn lists_the_subfolders_by_name_and_never_the_files() {
    let app = waiting().await;
    let music = app.music_dir();
    fs::create_dir_all(music.join("nina Simone/Pastel Blues")).unwrap();
    fs::create_dir_all(music.join("Miles Davis")).unwrap();
    fs::create_dir_all(music.join(".hidden")).unwrap();
    fs::write(music.join("01.flac"), b"").unwrap();
    fs::write(music.join("nina Simone/cover.jpg"), b"").unwrap();
    assert_eq!(
        browse(&app, "abcd efgh", "music", "").await,
        (
            200,
            json!({ "folders": ["Miles Davis", "nina Simone"], "more": false })
        )
    );
    assert_eq!(
        browse(&app, CODE, "music", "nina Simone").await,
        (200, json!({ "folders": ["Pastel Blues"], "more": false }))
    );
    assert_eq!(
        browse(&app, CODE, "music", "Miles Davis").await,
        (200, json!({ "folders": [], "more": false }))
    );
    app.stop().await;
}

#[tokio::test]
async fn names_500_folders_at_most() {
    let app = waiting().await;
    for n in 0..501 {
        fs::create_dir(app.music_dir().join(format!("{n:03}"))).unwrap();
    }
    let (status, body) = browse(&app, CODE, "music", "").await;
    assert_eq!((status, &body["more"]), (200, &json!(true)));
    let folders = body["folders"].as_array().unwrap();
    assert_eq!(folders.len(), 500);
    assert_eq!(folders[499], "499");
    app.stop().await;
}

#[tokio::test]
async fn never_leaves_the_folder() {
    let app = waiting().await;
    let music = app.music_dir();
    fs::create_dir(music.join("Artist")).unwrap();
    fs::create_dir(app.data_dir().join("private")).unwrap();
    symlink(app.data_dir().join("private"), music.join("out")).unwrap();
    for path in ["..", "Artist/../..", "/etc", "/", "out"] {
        assert_eq!(
            refused(&app, CODE, "music", path).await,
            error(400, "invalid_path"),
            "{path}"
        );
    }
    // The link is not even named.
    let (_, body) = browse(&app, CODE, "music", "").await;
    assert_eq!(body["folders"], json!(["Artist"]));
    app.stop().await;
}

#[tokio::test]
async fn browses_the_audiobooks_only_if_configured() {
    let app = waiting().await;
    assert_eq!(
        refused(&app, CODE, "audiobooks", "").await,
        error(404, "not_found")
    );
    app.stop().await;

    let app = TestApp::launch(Launch {
        setup: Setup::with_code(CODE),
        audiobooks: true,
        ..Launch::default()
    })
    .await;
    // Configured, but not on the disk.
    assert_eq!(
        refused(&app, CODE, "audiobooks", "").await,
        error(404, "not_found")
    );
    fs::create_dir_all(app.data_dir().join("audiobooks/Italo Calvino")).unwrap();
    let (status, body) = browse(&app, CODE, "audiobooks", "").await;
    assert_eq!((status, &body["folders"]), (200, &json!(["Italo Calvino"])));
    app.stop().await;
}

#[tokio::test]
async fn a_folder_without_permission_is_unreadable() {
    let app = waiting().await;
    let locked = app.music_dir().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads any folder: nothing to test then.
    if fs::read_dir(&locked).is_err() {
        assert_eq!(
            refused(&app, CODE, "music", "locked").await,
            error(422, "folder_unreadable")
        );
    }
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    app.stop().await;
}

#[tokio::test]
async fn needs_the_code_within_the_limits_of_the_setup() {
    let app = waiting().await;
    for _ in 0..5 {
        assert_eq!(
            refused(&app, WRONG, "music", "").await,
            error(401, "invalid_setup_code")
        );
    }
    // The sixth failure on the code waits, whichever request makes it.
    let start = std::time::Instant::now();
    let check = app
        .client
        .post(app.url("/api/setup/check"))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({ "code": WRONG }))
        .send()
        .await
        .unwrap();
    assert_eq!(check.status(), 401);
    assert!(
        start.elapsed() >= std::time::Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
    app.stop().await;
}

#[tokio::test]
async fn is_over_once_there_is_an_admin() {
    let app = TestApp::start().await;
    assert_eq!(
        refused(&app, CODE, "music", "").await,
        error(409, "setup_done")
    );
    app.stop().await;
}
