//! Usernames in the apps, display names on the web, and visible playlist indexes.
mod common;

use common::subsonic::{app_of, call, ids};
use common::{TestApp, library};
use serde_json::Value;

#[tokio::test]
async fn owners_keep_their_usernames_in_the_apps_only() {
    let app = TestApp::start().await;
    let (anna, params) = app_of(&app, "anna", "user").await;
    let (bruno, web) = app.user("bruno", "user").await;
    for (id, display) in [(anna, "Anna A."), (bruno, "Bruno B.")] {
        sqlx::query("UPDATE users SET display_name = ? WHERE id = ?")
            .bind(display)
            .bind(id)
            .execute(app.db.write())
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO playlists (id, owner_id, name, shared, updated_at) VALUES
         (1, ?1, 'First', 1, 200), (2, ?2, 'Second', 1, 200),
         (3, ?1, 'Third', 1, 200), (4, ?2, 'Private', 0, 100)",
    )
    .bind(anna)
    .bind(bruno)
    .execute(app.db.write())
    .await
    .unwrap();
    let answer = call(&app, "getPlaylists", &params).await;
    let list = &answer["playlists"]["playlist"];
    assert_eq!(ids(list), ["pl-3", "pl-2", "pl-1"]);
    for (i, owner) in ["anna", "bruno", "anna"].into_iter().enumerate() {
        assert_eq!(list[i]["owner"], owner);
        assert_eq!(list[i]["readonly"], owner != "anna");
        let detail = call(&app, "getPlaylist", &format!("{params}&id=pl-{}", 3 - i)).await;
        assert_eq!(detail["playlist"]["owner"], owner);
    }
    for path in ["/api/playlists", "/api/playlists/1"] {
        let response = web.get(app.url(path)).send().await.unwrap();
        assert_eq!(response.status(), 200);
        let body: Value = response.json().await.unwrap();
        let first = if body.is_array() { &body[0] } else { &body };
        assert_eq!(first["owner"], "Anna A.");
        assert!(!body.to_string().contains("\"anna\""));
    }
    app.stop().await;
}

#[tokio::test]
async fn removal_indexes_follow_the_available_entries_after_each_edit() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (user, params) = app_of(&app, "anna", "user").await;
    sqlx::query("INSERT INTO playlists (id, owner_id, name) VALUES (1, ?, 'Mix')")
        .bind(user)
        .execute(app.db.write())
        .await
        .unwrap();
    // ID 4 is missing and 999 is gone. The two copies of 1 are distinct.
    sqlx::query(
        "INSERT INTO playlist_tracks (playlist_id, position, track_id) VALUES
         (1,0,4),(1,1,1),(1,2,999),(1,3,2),(1,4,1),(1,5,4),(1,6,3)",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    for (remove, expected, total, seconds) in [
        (None, vec!["tr-1", "tr-2", "tr-1", "tr-3"], 7, 2040),
        (Some(2), vec!["tr-1", "tr-2", "tr-3"], 6, 1500),
        (Some(2), vec!["tr-1", "tr-2"], 5, 900),
    ] {
        if let Some(index) = remove {
            let edit = format!("{params}&playlistId=pl-1&songIndexToRemove={index}");
            let answer = call(&app, "updatePlaylist", &edit).await;
            assert_eq!(answer["status"], "ok");
        }
        let answer = call(&app, "getPlaylist", &format!("{params}&id=pl-1")).await;
        let page = &answer["playlist"];
        assert_eq!(ids(&page["entry"]), expected);
        assert_eq!(page["songCount"], expected.len());
        assert_eq!(page["duration"], seconds);
        let list = call(&app, "getPlaylists", &params).await;
        let summary = &list["playlists"]["playlist"][0];
        assert_eq!(summary["songCount"], total);
        assert_eq!(summary["duration"], seconds);
    }
    let remaining: Vec<i64> = sqlx::query_scalar(
        "SELECT track_id FROM playlist_tracks WHERE playlist_id = 1 ORDER BY position",
    )
    .fetch_all(app.db.read())
    .await
    .unwrap();
    assert_eq!(remaining, [4, 1, 999, 2, 4]);
    app.stop().await;
}

#[tokio::test]
async fn removal_distinguishes_an_empty_playlist_from_one_deleted_after_the_owner_check() {
    use melodico_core::playlists;
    use melodico_server::subsonic::response::{Code, Error};

    let app = TestApp::start().await;
    let (user, params) = app_of(&app, "anna", "user").await;
    let id = playlists::create_with(&app.db, user, "Mix", "", &[])
        .await
        .unwrap();
    let edit = format!("{params}&playlistId=pl-{id}&songIndexToRemove=0");
    let answer = call(&app, "updatePlaylist", &edit).await;
    assert_eq!(answer["error"]["code"], 0);

    // Reproduce the two reads in updatePlaylist with a deletion in between.
    assert!(!playlists::is_smart(&app.db, user, id).await.unwrap());
    playlists::delete(&app.db, user, id).await.unwrap();
    let error = playlists::available_positions(&app.db, user, id)
        .await
        .unwrap_err();
    assert_eq!(Error::from(error).code, Code::NotFound);
    app.stop().await;
}
