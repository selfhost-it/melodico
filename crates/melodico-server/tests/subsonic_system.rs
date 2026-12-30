//! The methods of the system and of the user on `/rest`.

mod common;

use common::TestApp;
use serde_json::{Value, json};

/// The `subsonic-response` of `method` with `params`, in JSON.
async fn call(app: &TestApp, method: &str, params: &str) -> Value {
    let response = app.get(&format!("/rest/{method}?f=json&{params}")).await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    body["subsonic-response"].clone()
}

/// A new user with `role`, and the parameters of a request of its app.
async fn app_of(app: &TestApp, username: &str, role: &str) -> (i64, String) {
    let (id, client) = app.user(username, role).await;
    let (_, key) = app.app_key(&client).await;
    (id, format!("v=1.16.1&c=Symfonium&apiKey={key}"))
}

#[tokio::test]
async fn ping_license_and_extensions() {
    let app = TestApp::start().await;
    let (_, params) = app_of(&app, "giulia", "user").await;
    assert_eq!(call(&app, "ping", &params).await["status"], "ok");
    assert_eq!(
        call(&app, "getLicense", &params).await["license"],
        json!({ "valid": true })
    );
    let extensions = call(&app, "getOpenSubsonicExtensions", "").await;
    assert_eq!(extensions["status"], "ok", "public: {extensions}");
    assert_eq!(
        extensions["openSubsonicExtensions"],
        json!([
            { "name": "apiKeyAuthentication", "versions": [1] },
            { "name": "formPost", "versions": [1] },
            { "name": "indexBasedQueue", "versions": [1] },
            { "name": "songLyrics", "versions": [1] },
            { "name": "transcodeOffset", "versions": [1] },
        ])
    );
    let xml = app
        .get("/rest/getOpenSubsonicExtensions.view")
        .await
        .text()
        .await
        .unwrap();
    assert!(
        xml.contains(r#"<openSubsonicExtensions name="formPost"><versions>1</versions></openSubsonicExtensions>"#),
        "{xml}"
    );
    assert_eq!(
        call(&app, "getLicense", "v=1.16.1&c=Symfonium").await["error"]["code"],
        10,
        "the other methods need a sign-in"
    );
    app.stop().await;
}

#[tokio::test]
async fn the_music_folder_follows_the_libraries_of_the_user() {
    let app = TestApp::start().await;
    let (id, params) = app_of(&app, "giulia", "user").await;
    assert_eq!(
        call(&app, "getMusicFolders", &params).await["musicFolders"],
        json!({ "musicFolder": [{ "id": 1, "name": "Musica" }, { "id": 2, "name": "Audiolibri" }] })
    );
    sqlx::query("UPDATE users SET lib_music = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(
        call(&app, "getMusicFolders", &params).await["musicFolders"],
        json!({ "musicFolder": [{ "id": 2, "name": "Audiolibri" }] })
    );
    sqlx::query("UPDATE users SET lib_audiobooks = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(
        call(&app, "getMusicFolders", &params).await["musicFolders"],
        json!({ "musicFolder": [] })
    );
    app.stop().await;
}

/// The roles of the user `username` that the app of `params` sees.
async fn roles(app: &TestApp, params: &str, username: &str) -> Value {
    let body = call(app, "getUser", &format!("{params}&username={username}")).await;
    assert_eq!(body["status"], "ok", "{body}");
    body["user"].clone()
}

#[tokio::test]
async fn get_user_maps_the_permissions_to_roles() {
    let app = TestApp::start().await;
    let (_, admin) = app_of(&app, "anna", "admin").await;
    let (_, user) = app_of(&app, "giulia", "user").await;
    app_of(&app, "marco", "listener").await;
    let expected = |name: &str, admin: bool, download: bool, contributes: bool| {
        json!({
            "username": name, "folder": [1,2], "scrobblingEnabled": true, "streamRole": true,
            "adminRole": admin, "settingsRole": admin, "coverArtRole": admin,
            "downloadRole": download, "playlistRole": contributes, "commentRole": contributes,
            "uploadRole": false, "podcastRole": false, "jukeboxRole": false, "shareRole": false,
            "videoConversionRole": false,
        })
    };
    assert_eq!(
        roles(&app, &admin, "anna").await,
        expected("anna", true, true, true)
    );
    assert_eq!(
        roles(&app, &user, "Giulia").await,
        expected("giulia", false, true, true)
    );
    assert_eq!(
        roles(&app, &admin, "marco").await,
        expected("marco", false, false, false),
        "an admin sees every user"
    );
    app.stop().await;
}

#[tokio::test]
async fn get_user_of_someone_else_needs_an_admin() {
    let app = TestApp::start().await;
    let (_, admin) = app_of(&app, "anna", "admin").await;
    let (_, user) = app_of(&app, "giulia", "user").await;
    let code = |body: Value| body["error"]["code"].clone();
    for name in ["anna", "nobody"] {
        let body = call(&app, "getUser", &format!("{user}&username={name}")).await;
        assert_eq!(code(body), 50, "{name}");
    }
    assert_eq!(
        code(call(&app, "getUser", &format!("{admin}&username=nobody")).await),
        70
    );
    assert_eq!(code(call(&app, "getUser", &user).await), 10);
    app.stop().await;
}

#[tokio::test]
async fn cover_art_requires_an_admin_with_a_catalog_library_on_every_request() {
    let app = TestApp::start().await;
    let (id, key) = app_of(&app, "maria", "admin").await;
    for (role, music, books, expected) in [
        ("admin", true, false, true),
        ("admin", false, true, true),
        ("admin", false, false, false),
        ("user", true, true, false),
        ("listener", true, true, false),
    ] {
        sqlx::query(r#"UPDATE users SET role=?,lib_music=?,lib_audiobooks=?,perm_overrides='{"edit_metadata":true}' WHERE id=?"#)
            .bind(role).bind(music).bind(books).bind(id).execute(app.db.write()).await.unwrap();
        assert_eq!(roles(&app, &key, "maria").await["coverArtRole"], expected);
    }
    app.stop().await;
}
