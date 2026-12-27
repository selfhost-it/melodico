use crate::{
    common::{library, schema::assert_valid},
    fixture::{api, get, media, save, send, start},
};
use axum::{
    Router,
    body::Body,
    http::{Method, Request},
};
use serde_json::{Value, json};
use tower::ServiceExt;

pub async fn key(router: &Router, cookie: &str) -> String {
    let response = api(
        router,
        cookie,
        "POST",
        "/api/me/app-keys",
        json!({"name":"Reader"}),
        201,
    )
    .await;
    response["key"].as_str().unwrap().to_owned()
}

fn request(key: &str, method: &str, params: &str) -> Request<Body> {
    Request::get(format!(
        "/rest/{method}?v=1.16.1&c=Reader&apiKey={key}&{params}"
    ))
    .body(Body::empty())
    .unwrap()
}

pub async fn call(router: &Router, key: &str, method: &str, params: &str) -> Value {
    let (_, bytes) = send(
        router,
        request(key, method, &format!("f=json&{params}")),
        200,
    )
    .await;
    let response: Value = serde_json::from_slice(&bytes).unwrap();
    response["subsonic-response"].clone()
}

#[tokio::test]
async fn app_bookmarks_track_the_same_listener_across_files_in_both_directions() {
    let (app, router, web) = start().await;
    let reader = key(&router, &web).await;
    let (id, _) = app.user("mia", "user").await;
    let other = key(&router, &app.cookie(id, None, None).await).await;
    let list = "/api/audiobooks/2/bookmarks";
    api(
        &router,
        &web,
        "POST",
        list,
        json!({"position_ms":42,"note":"private"}),
        201,
    )
    .await;
    save(&router, &web, 2, 2250).await;
    let marks = call(&router, &reader, "getBookmarks", "").await;
    let mark = &marks["bookmarks"]["bookmark"][0];
    assert_eq!(mark["position"], 250);
    assert_eq!(mark["entry"]["id"], "bf-3");
    assert_eq!(mark["username"], "ada");
    assert!(!marks.to_string().contains("private"));
    assert_eq!(
        call(&router, &other, "getBookmarks", "").await["bookmarks"]["bookmark"],
        json!([])
    );
    let put = |params| call(&router, &reader, "createBookmark", params);
    assert_eq!(put("id=bf-4&position=999").await["status"], "ok");
    assert_eq!(put("id=bf-4&position=2001").await["error"]["code"], 0);
    assert_eq!(put("id=bf-4").await["error"]["code"], 10);
    assert_eq!(put("id=tr-1&position=1").await["error"]["code"], 70);
    call(&router, &reader, "deleteBookmark", "id=bf-3").await;
    call(&router, &other, "deleteBookmark", "id=bf-4").await;
    let detail = get(&router, &web, "/api/audiobooks/2").await;
    assert_eq!(detail["book"]["progress"]["position_ms"], 4999);
    assert_eq!(detail["book"]["progress"]["chapter_idx"], 2);
    assert_eq!(detail["book"]["progress"]["finished"], false);
    assert_eq!(
        call(&router, &reader, "deleteBookmark", "id=bf-4").await["status"],
        "ok"
    );
    assert_eq!(
        get(&router, &web, "/api/audiobooks/2").await["book"]["status"],
        "not_started"
    );
    assert_eq!(get(&router, &web, list).await[0]["note"], "private");
    assert_eq!(put("id=bf-1&position=8300").await["status"], "ok");
    assert_eq!(
        get(&router, &web, "/api/audiobooks/1").await["book"]["progress"]["chapter_idx"],
        8
    );
    let (_, xml) = send(&router, request(&reader, "getBookmarks.view", ""), 200).await;
    let xml = String::from_utf8(xml).unwrap();
    assert!(xml.contains("position=\"8300\"") && xml.contains("type=\"audiobook\""));
    app.stop().await;
}

#[tokio::test]
async fn app_browsing_separates_folders_even_when_numeric_ids_overlap() {
    let (app, router, web) = start().await;
    library::load(&app.db).await;
    let reader = key(&router, &web).await;
    let rest = |method, params| call(&router, &reader, method, params);
    let folders = rest("getMusicFolders", "").await;
    assert_eq!(
        folders["musicFolders"]["musicFolder"],
        json!([{"id":2,"name":"Audiolibri"}])
    );
    let user = rest("getUser", "username=ada").await;
    assert_eq!(user["user"]["folder"], json!([2]));
    let sorted = rest(
        "getAlbumList2",
        "musicFolderId=2&type=alphabeticalByName&size=1",
    )
    .await;
    assert_eq!(sorted["albumList2"]["album"][0]["id"], "ab-2");
    let indexes = rest("getIndexes", "musicFolderId=2").await;
    assert_valid("Indexes", &indexes["indexes"]);
    assert_eq!(
        indexes["indexes"]["index"][0]["artist"][0]["name"],
        "Ada North"
    );
    let author = rest("getMusicDirectory", "id=ba-1").await;
    assert_eq!(author["directory"]["child"][0]["id"], "ab-2");
    let directory = rest("getMusicDirectory", "id=ab-2").await;
    assert_valid("Directory", &directory["directory"]);
    assert_eq!(directory["directory"]["child"][0]["title"], "Prologue");
    let album = rest("getAlbum", "id=ab-1").await;
    assert_valid("AlbumID3WithSongs", &album["album"]);
    assert_eq!(album["album"]["songCount"], 1);
    let found = rest("search3", "musicFolderId=2").await;
    assert_valid("SearchResult3", &found["searchResult3"]);
    let songs = found["searchResult3"]["song"].as_array().unwrap();
    assert_eq!(songs.len(), 4);
    assert!(
        songs
            .iter()
            .all(|song| song["type"] == "audiobook" && song.get("path").is_none())
    );
    let file = rest("getSong", "id=bf-1").await;
    assert_eq!(file["song"], songs[0]);
    assert_eq!(rest("getSong", "id=tr-1").await["error"]["code"], 50);
    sqlx::query("UPDATE users SET lib_music=1")
        .execute(app.db.write())
        .await
        .unwrap();
    let folders = rest("getMusicFolders", "").await;
    assert_eq!(
        folders["musicFolders"]["musicFolder"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let music = rest("search3", "musicFolderId=1").await;
    let tracks = music["searchResult3"]["song"].as_array().unwrap();
    assert!(!tracks.is_empty() && tracks.iter().all(|t| t["type"] == "music"));
    for params in ["id=tr-1&musicFolderId=2", "id=bf-1&musicFolderId=1"] {
        assert_eq!(rest("getSong", params).await["error"]["code"], 70);
    }
    sqlx::query("UPDATE users SET lib_audiobooks=0")
        .execute(app.db.write())
        .await
        .unwrap();
    for (method, params) in [
        ("getIndexes", "musicFolderId=2"),
        ("getSong", "id=bf-1"),
        ("stream", "id=bf-1"),
        ("getCoverArt", "id=ab-1"),
        ("getBookmarks", ""),
        ("createBookmark", "id=bf-1&position=54"),
        ("deleteBookmark", "id=bf-1"),
    ] {
        assert_eq!(rest(method, params).await["error"]["code"], 50);
    }
    app.stop().await;
}

#[tokio::test]
async fn app_media_uses_the_same_secure_stream_and_cover() {
    let (app, router, web) = start().await;
    media(&app).await;
    let reader = key(&router, &web).await;
    let (headers, bytes) = send(
        &router,
        request(&reader, "getCoverArt", "id=bf-1&size=64"),
        200,
    )
    .await;
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 64);
    let (headers, bytes) = send(&router, request(&reader, "stream.view", "id=bf-3"), 200).await;
    assert_eq!(headers["content-type"], "audio/mpeg");
    assert_eq!(
        bytes,
        std::fs::read(
            app.data_dir()
                .join("audiobooks/Northern Tales 01 - Crossing [read by Mia Vale]/01.mp3")
        )
        .unwrap()
    );
    sqlx::query("UPDATE users SET max_quality='128'")
        .execute(app.db.write())
        .await
        .unwrap();
    assert_eq!(
        call(&router, &reader, "stream", "id=bf-1&format=raw").await["error"]["code"],
        50
    );
    let (headers, bytes) = send(
        &router,
        request(&reader, "stream", "id=bf-1&timeOffset=23"),
        200,
    )
    .await;
    assert_eq!(headers["x-melodico-stream"], "mp3_128");
    assert!((14000..20000).contains(&bytes.len()));
    // Nobody reads this stream, which holds the only slot: a HEAD needs none.
    let stream = || request(&reader, "stream", "id=bf-1");
    let playing = router.clone().oneshot(stream()).await.unwrap();
    let mut head = stream();
    *head.method_mut() = Method::HEAD;
    let (headers, _) = send(&router, head, 200).await;
    assert_eq!(headers["x-melodico-stream"], "mp3_128");
    assert!(
        !headers.contains_key("content-length"),
        "0 is an empty file"
    );
    drop(playing);
    app.stop().await;
}

#[tokio::test]
async fn each_volume_uses_its_own_first_chapter_and_search_matches_unicode_literally() {
    let (app, router, web) = start().await;
    let reader = key(&router, &web).await;
    sqlx::raw_sql(
        "UPDATE audiobooks SET title='È estate', kind='files', duration_ms=26000 WHERE id=1;
         INSERT INTO audiobook_files(id,book_id,path,ord,duration_ms,fingerprint)
         VALUES (5,1,'Finale.m4b',1,2000,'e');
         INSERT INTO audiobook_chapters(book_id,idx,title,start_ms,end_ms,file_id,file_offset_ms)
         VALUES (1,24,'Ultimo volume',24000,26000,5,0);",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let rest = |method, params| call(&router, &reader, method, params);
    let album = rest("getAlbum", "id=ab-1").await;
    assert_eq!(album["album"]["song"][1]["title"], "Ultimo volume");
    assert_eq!(
        rest("getSong", "id=bf-5").await["song"]["title"],
        "Ultimo volume"
    );
    let matches = rest("search3", "musicFolderId=2&query=ultimo").await;
    assert_eq!(matches["searchResult3"]["song"][0]["id"], "bf-5");
    let found = rest("search3", "musicFolderId=2&query=%C3%A8%20estate").await;
    assert_eq!(found["searchResult3"]["song"].as_array().unwrap().len(), 2);
    assert_eq!(
        get(&router, &web, "/api/audiobooks?q=%C3%A8%20estate").await["total"],
        1
    );
    assert_eq!(get(&router, &web, "/api/audiobooks?q=.*").await["total"], 0);
    app.stop().await;
}
