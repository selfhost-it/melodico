//! Real requests against the router, including the session, permission and CSRF middleware.
mod common;
#[path = "audiobooks/fixture.rs"]
mod fixture;
#[path = "audiobooks/media.rs"]
mod media;
#[path = "audiobooks/subsonic.rs"]
mod subsonic;

use axum::{body::Body, http::Request};
use fixture::{STREAM, api, get, media, save, send, start};
use serde_json::{Value, json};

#[tokio::test]
async fn devices_share_only_their_own_progress_and_resume_the_last_update() {
    let (app, router, phone) = start().await;
    let desktop = app.cookie(1, None, None).await;
    let (id, _) = app.user("mia", "user").await;
    let other = app.cookie(id, None, None).await;
    let url = "/api/audiobooks/1";
    let list = get(
        &router,
        &phone,
        "/api/audiobooks?status=not_started&narrator=Mia%20Vale&sort=author",
    )
    .await;
    assert_eq!(list["total"], 2);
    assert_eq!(list["items"][0]["title"], "Crossing");
    assert_eq!(
        get(&router, &phone, "/api/audiobooks?q=LIGHT&sort=duration").await["total"],
        1
    );
    let initial = get(&router, &desktop, url).await;
    assert_eq!(initial["book"]["status"], "not_started");
    assert_eq!(initial["folder"], "Northern Tales 2");
    assert_eq!(initial["chapters"][5]["file_offset_ms"], 5000);
    assert_eq!(initial["files"][0]["name"], "The Lighthouse.m4b");
    assert!(!initial.to_string().contains("fingerprint"));
    assert!(!initial.to_string().contains("Northern Tales 2/"));
    let saved = save(&router, &phone, 1, 5500).await;
    assert_eq!(saved["chapter_idx"], 5);
    assert_eq!(get(&router, &desktop, url).await["book"]["progress"], saved);
    assert!(get(&router, &other, url).await["book"]["progress"].is_null());
    let second = save(&router, &desktop, 2, 2000).await;
    assert_eq!(second["chapter_idx"], 1);
    let chapter = &get(&router, &desktop, "/api/audiobooks/2").await["chapters"][1];
    assert_eq!(chapter["file_id"], 3);
    assert_eq!(chapter["file_offset_ms"], 0);
    let recent = "/api/audiobooks?status=in_progress&sort=recent&limit=1";
    assert_eq!(get(&router, &phone, recent).await["items"][0]["id"], 2);
    let (a, b) = tokio::join!(
        save(&router, &phone, 1, 3000),
        save(&router, &desktop, 1, 1000)
    );
    let after = get(&router, &desktop, url).await;
    let value = &after["book"]["progress"];
    assert!(value == &a || value == &b);
    let rewind = save(&router, &desktop, 1, 500).await;
    let page = get(&router, &phone, recent).await;
    assert_eq!(page["items"][0]["progress"], rewind);
    assert_eq!(page["total"], 2);
    sqlx::raw_sql(
        "UPDATE audiobooks SET folder_path='Moved' WHERE id=1;
        UPDATE audiobook_files SET path='Moved/The Lighthouse.m4b' WHERE id=1;",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let moved = get(&router, &phone, url).await;
    assert_eq!(moved["folder"], "Moved");
    assert_eq!(moved["book"]["progress"], rewind);
    assert_eq!(save(&router, &phone, 1, 24000).await["finished"], true);
    assert_eq!(
        get(&router, &desktop, "/api/audiobooks?status=finished").await["total"],
        1
    );
    assert_eq!(save(&router, &desktop, 1, 0).await["finished"], false);
    assert_eq!(
        get(&router, &phone, url).await["book"]["status"],
        "in_progress"
    );
    for ms in [-1, 24001] {
        api(
            &router,
            &phone,
            "PUT",
            "/api/audiobooks/1/progress",
            json!({"position_ms":ms}),
            422,
        )
        .await;
    }
    app.stop().await;
}

#[tokio::test]
async fn only_the_authorized_library_serves_present_books() {
    let (app, router, phone) = start().await;
    api(
        &router,
        &phone,
        "GET",
        "/api/tracks/1/stream",
        Value::Null,
        403,
    )
    .await;
    api(
        &router,
        &phone,
        "GET",
        "/api/audiobooks/2/files/1/stream",
        Value::Null,
        404,
    )
    .await;
    for status in [401, 403, 404] {
        let cookie = if status == 401 { "" } else { &phone };
        if status == 403 {
            sqlx::query("UPDATE users SET lib_music=1,lib_audiobooks=0")
                .execute(app.db.write())
                .await
                .unwrap();
        }
        if status == 404 {
            sqlx::raw_sql(
                "UPDATE users SET lib_audiobooks=1; UPDATE audiobooks SET missing_since=1;",
            )
            .execute(app.db.write())
            .await
            .unwrap();
            assert_eq!(get(&router, cookie, "/api/audiobooks").await["total"], 0);
        } else {
            api(
                &router,
                cookie,
                "GET",
                "/api/audiobooks",
                Value::Null,
                status,
            )
            .await;
        }
        for path in [
            "/api/audiobooks/1",
            STREAM,
            "/api/audiobooks/1/cover?size=64",
        ] {
            api(&router, cookie, "GET", path, Value::Null, status).await;
        }
        api(
            &router,
            cookie,
            "PUT",
            "/api/audiobooks/1/progress",
            json!({"position_ms":1}),
            status,
        )
        .await;
    }
    app.stop().await;
}

#[tokio::test]
async fn range_seek_capped_transcode_and_cover_stay_under_the_book_root() {
    let (app, router, cookie) = start().await;
    media(&app).await;
    let root = app.state.audiobooks_dir.as_ref().unwrap();
    let path = root.join("Northern Tales 2/The Lighthouse.m4b");
    let file = std::fs::read(&path).unwrap();
    let request = |path: &str| {
        Request::get(path)
            .header("cookie", &cookie)
            .body(Body::empty())
            .unwrap()
    };
    let req = Request::get(STREAM)
        .header("cookie", &cookie)
        .header("range", "bytes=100-199")
        .body(Body::empty())
        .unwrap();
    let (headers, part) = send(&router, req, 206).await;
    assert_eq!(headers["content-type"], "audio/mp4");
    assert_eq!(part, file[100..200]);
    let cover = "/api/audiobooks/1/cover?size=64";
    let (headers, image) = send(&router, request(cover), 200).await;
    assert_eq!(headers["content-type"], "image/webp");
    assert_eq!(image::load_from_memory(&image).unwrap().width(), 64);
    let mp3 = root.join("Northern Tales 01 - Crossing [read by Mia Vale]/00.mp3");
    let jpeg = synthlib::image::jpeg("#ff9977", &mp3).unwrap();
    let hash = melodico_scanner::covers::hash(&jpeg);
    synthlib::tags::write(&mp3, &synthlib::catalog::Tags::default(), Some(jpeg)).unwrap();
    sqlx::query("UPDATE audiobooks SET cover_source='embedded',cover_ref=(SELECT path FROM audiobook_files WHERE id=2),cover_hash=? WHERE id=2")
        .bind(hash).execute(app.db.write()).await.unwrap();
    let (_, bytes) = send(&router, request("/api/audiobooks/2/cover?size=128"), 200).await;
    assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 128);
    sqlx::query("UPDATE users SET max_quality='128'")
        .execute(app.db.write())
        .await
        .unwrap();
    let capped = format!("{STREAM}?quality=original&offset=22.5");
    let head = Request::head(&capped)
        .header("cookie", &cookie)
        .body(Body::empty())
        .unwrap();
    let (headers, body) = send(&router, head, 200).await;
    assert_eq!(body, [] as [u8; 0]);
    assert_eq!(headers["x-melodico-stream"], "mp3_128");
    let (headers, bytes) = send(&router, request(&capped), 200).await;
    assert_eq!(headers["x-melodico-duration"], "24.000");
    assert!((20_000..30_000).contains(&bytes.len()), "{}", bytes.len());
    let parent = root.join("Northern Tales 2");
    let outside = app.music_dir().join("outside");
    std::fs::rename(&parent, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &parent).unwrap();
    for url in [STREAM, cover] {
        let (_, body) = send(&router, request(url), 404).await;
        assert!(!String::from_utf8_lossy(&body).contains("outside"));
    }
    for bad in [
        "../music/outside/The Lighthouse.m4b",
        path.to_str().unwrap(),
    ] {
        sqlx::query("UPDATE audiobook_files SET path=? WHERE id=1")
            .bind(bad)
            .execute(app.db.write())
            .await
            .unwrap();
        send(&router, request(STREAM), 404).await;
        send(&router, request("/api/audiobooks/1"), 404).await;
    }
    app.stop().await;
}

#[tokio::test]
async fn recent_bookmarks_are_private_and_skip_missing_books_before_the_limit() {
    let (app, router, ada) = start().await;
    let (id, _) = app.user("mia", "user").await;
    let mia = app.cookie(id, None, None).await;
    let url = "/api/audiobooks/bookmarks";
    api(&router, "", "GET", url, Value::Null, 401).await;
    // The newest two share a second. Neither position nor id alone gives the right order.
    sqlx::raw_sql(
        "INSERT INTO audiobook_bookmarks(id,user_id,book_id,position_ms,chapter_idx,note,created_at)
         VALUES (1,1,1,100,0,NULL,10), (2,1,1,500,0,NULL,11), (3,1,2,2500,1,'Blue',11),
                (4,1,1,400,0,NULL,4), (5,1,1,500,0,NULL,5), (6,1,1,600,0,NULL,6),
                (7,1,1,700,0,NULL,7);",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    assert_eq!(get(&router, &mia, url).await, json!([]));
    api(
        &router,
        &mia,
        "POST",
        "/api/audiobooks/1/bookmarks",
        json!({"position_ms":42,"note":"Private"}),
        201,
    )
    .await;
    let marks = get(&router, &ada, url).await;
    assert_eq!(marks.as_array().unwrap().len(), 6);
    assert_eq!(
        marks[0],
        json!({"id":3,"position_ms":2500,"chapter_idx":1,"note":"Blue","created_at":11,
               "book_id":2,"book_title":"Crossing"})
    );
    assert_eq!(marks[1]["id"], 2);
    assert_eq!(marks[1]["book_title"], "The Lighthouse");
    assert_eq!(marks[5]["id"], 5);
    sqlx::query("UPDATE audiobooks SET missing_since=1 WHERE id=2")
        .execute(app.db.write())
        .await
        .unwrap();
    let remaining = get(&router, &ada, url).await;
    assert_eq!(remaining[0], marks[1]);
    assert_eq!(remaining[5]["id"], 4);
    sqlx::query("UPDATE users SET lib_audiobooks=0")
        .execute(app.db.write())
        .await
        .unwrap();
    api(&router, &ada, "GET", url, Value::Null, 403).await;
    app.stop().await;
}

#[tokio::test]
async fn bookmarks_belong_to_one_listener_and_book_and_leave_progress_alone() {
    let (app, router, ada) = start().await;
    let (id, _) = app.user("mia", "user").await;
    let mia = app.cookie(id, None, None).await;
    let list = "/api/audiobooks/1/bookmarks";
    let pos = save(&router, &ada, 1, 5100).await;
    let first = api(
        &router,
        &ada,
        "POST",
        list,
        json!({"position_ms":1200,"note":"  Blue  "}),
        201,
    )
    .await;
    assert_eq!(first["chapter_idx"], 1);
    assert_eq!(first["note"], "Blue");
    let early = api(&router, &ada, "POST", list, json!({"position_ms":99}), 201).await;
    assert!(early["note"].is_null());
    let item = format!("{list}/{}", first["id"]);
    let wrong = format!("/api/audiobooks/2/bookmarks/{}", first["id"]);
    assert_eq!(get(&router, &mia, list).await, json!([]));
    for (who, url) in [(&mia, &item), (&ada, &wrong)] {
        api(&router, who, "PATCH", url, json!({"note":"No"}), 404).await;
        api(&router, who, "DELETE", url, Value::Null, 404).await;
    }
    assert_eq!(get(&router, &ada, list).await, json!([early, first]));
    let edited = api(&router, &ada, "PATCH", &item, json!({"note":"World"}), 200).await;
    assert_eq!(edited["note"], "World");
    assert_eq!(edited["position_ms"], 1200);
    api(&router, &ada, "PATCH", &item, json!({}), 422).await;
    for note in [Value::Null, json!("  ")] {
        let clear = api(&router, &ada, "PATCH", &item, json!({"note":note}), 200).await;
        assert!(clear["note"].is_null());
    }
    api(
        &router,
        &ada,
        "POST",
        list,
        json!({"position_ms":24001}),
        422,
    )
    .await;
    api(&router, &ada, "DELETE", &item, Value::Null, 204).await;
    assert_eq!(get(&router, &ada, list).await, json!([early]));
    assert_eq!(
        get(&router, &ada, "/api/audiobooks/1").await["book"]["progress"],
        pos
    );
    sqlx::query("UPDATE users SET lib_audiobooks=0")
        .execute(app.db.write())
        .await
        .unwrap();
    for (method, url) in [
        ("GET", list),
        ("POST", list),
        ("PATCH", &item),
        ("DELETE", &item),
    ] {
        api(&router, &ada, method, url, Value::Null, 403).await;
    }
    app.stop().await;
}

#[tokio::test]
async fn closing_a_page_can_overtake_a_periodic_write_without_losing_the_last_seek() {
    let (app, router, web) = start().await;
    let put = |client, sequence, position| {
        api(
            &router,
            &web,
            "PUT",
            "/api/audiobooks/1/progress",
            json!({"position_ms": position, "order": {"client_id": client, "sequence": sequence}}),
            200,
        )
    };
    let closing = put(42, 2, 20000).await;
    assert_eq!(closing["position_ms"], 20000);
    assert_eq!(put(42, 1, 15000).await, closing);
    assert_eq!(put(42, 2, 15000).await, closing);
    assert_eq!(
        get(&router, &web, "/api/audiobooks/1").await["book"]["progress"],
        closing
    );
    assert_eq!(put(42, 3, 1000).await["position_ms"], 1000);
    let phone = put(43, 1, 6000).await;
    assert_eq!(phone["position_ms"], 6000);
    assert_eq!(put(42, 1, 15000).await, phone);
    for client in 44..54 {
        put(client, 1, 8000).await;
    }
    let retained: i64 = sqlx::query_scalar("SELECT count(*) FROM audiobook_save_order")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(retained, 8);
    app.stop().await;
}
