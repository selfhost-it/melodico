use serde_json::Value;

use super::{SECTIONS, export, read};
use crate::db::testing::{LIBRARY, USER_DATA, temp_db};
use crate::sessions::{self, NewSession};
use crate::users::{self, NewUser};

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
    assert_eq!(users[0].get("oidc_linked_at"), Some(&Value::Null));
    assert_eq!(users[0]["perm_overrides"], serde_json::json!({}));
    let text = json.to_string();
    assert!(
        !text.contains("argon2") && !text.contains(&session),
        "{text}"
    );
}

#[tokio::test]
async fn the_user_export_includes_the_oidc_link_date() {
    let (dir, db) = temp_db().await;
    sqlx::query(
        "INSERT INTO users (username, display_name, oidc_issuer, oidc_subject, oidc_linked_at)
         VALUES ('ada', 'Ada', 'https://auth.example.org/', 'sub-ada', 1730764800)",
    )
    .execute(db.write())
    .await
    .unwrap();
    let file = export(&db, &dir.path().join("exports"), SECTIONS, || false)
        .await
        .unwrap();
    let json = read(&file).await;
    assert_eq!(
        json["sections"]["users"][0]["oidc_linked_at"],
        1_730_764_800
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
    assert!(crate::playlists::played(&db, 1, id).await.unwrap());
    sqlx::raw_sql(
        "INSERT INTO playlist_covers (playlist_id,user_id,source,file,hash,original_name)
        SELECT id,owner_id,'upload','abc.jpg','abc','test.png' FROM playlists",
    )
    .execute(db.write())
    .await
    .unwrap();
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
    let sections = &read(&file).await["sections"];
    let play = &sections["playlist_plays"][0];
    assert_eq!(play["user_id"], 1);
    assert_eq!(play["playlist_id"], id);
    assert!(play["played_at"].as_i64().unwrap() > 0);
    let playlist = &sections["playlists"][0];
    assert_eq!(
        (&playlist["name"], &playlist["owner_id"]),
        (&"Mix".into(), &1.into())
    );
    assert!(playlist["cover_id"].is_null());
    assert_eq!(playlist["covers"][0]["original_name"], "test.png");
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
        client_id: None,
        sequence: None,
        automatic: false,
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
async fn audiobook_data_is_exported_without_source_paths() {
    let (dir, db) = temp_db().await;
    sqlx::raw_sql("INSERT INTO users (id,username,display_name) VALUES(1,'ada','Ada');
        INSERT INTO audiobooks (id,folder_path,title,kind,duration_ms) VALUES(1,'secret-folder','Story','files',3000);
        INSERT INTO book_works (id,provider,provider_id,title,fetched_at) VALUES(5,'openlibrary','OL1W','Work',10);
        INSERT INTO book_editions (id,work_id,provider,provider_id,title,fetched_at) VALUES(6,5,'openlibrary','OL2M','Edition',10);
        INSERT INTO audiobook_imports (book_id,work_id,edition_id,mode,use_cover,user_id,imported_at)
            VALUES(1,5,6,'fill',1,1,20);
        INSERT INTO audiobook_favorites(user_id,book_id) VALUES(1,1);
        INSERT INTO audiobook_ratings(user_id,book_id,rating,updated_at) VALUES(1,1,4,12345);
        INSERT INTO audiobook_progress(user_id,book_id,chapter_idx,position_ms,finished) VALUES(1,1,1,1250,0);
        INSERT INTO audiobook_bookmarks(user_id,book_id,chapter_idx,position_ms,note) VALUES(1,1,0,120,'a note');")
        .execute(db.write()).await.unwrap();
    let file = export(&db, &dir.path().join("exports"), SECTIONS, || false)
        .await
        .unwrap();
    let sections = &read(&file).await["sections"];
    assert_eq!(sections["audiobook_favorites"][0]["title"], "Story");
    assert_eq!(
        sections["audiobook_ratings"],
        serde_json::json!([{"user_id":1,"book_id":1,"title":"Story","rating":4,"updated_at":12345}])
    );
    let row = &sections["audiobook_progress"][0];
    assert_eq!(row["position_ms"], 1250);
    assert_eq!(row["title"], "Story");
    assert_eq!(sections["audiobook_bookmarks"][0]["note"], "a note");
    assert_eq!(
        sections["audiobook_imports"][0],
        serde_json::json!({
            "book_id": 1, "title": "Story", "provider": "openlibrary",
            "work_id": "OL1W", "edition_id": "OL2M", "mode": "fill",
            "use_cover": 1, "user_id": 1, "imported_at": 20
        })
    );
    assert!(!sections.to_string().contains("secret-folder"));
}
