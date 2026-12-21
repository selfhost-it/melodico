//! Personal actions use the Audiobooks library independently of Music.
mod common;
#[allow(dead_code)]
#[path = "audiobooks/fixture.rs"]
mod fixture;

use fixture::{api, get, start};
use melodico_core::events::Audience;
use serde_json::{Value, json};

#[tokio::test]
async fn favorites_and_notifications_are_personal() {
    let (app, router, mine) = start().await;
    let (id, _) = app.user("mia", "user").await;
    let other = app.cookie(id, None, None).await;
    let mut events = app.state.events.subscribe();
    let url = "/api/audiobooks/1/favorite";
    api(&router, &mine, "PUT", url, Value::Null, 204).await;
    let event = events.try_recv().unwrap();
    assert_eq!(event.name, "userdata.changed");
    assert_eq!(event.audience, Audience::User(1));
    assert_eq!(
        serde_json::from_str::<Value>(&event.data).unwrap(),
        json!({"kind":"audiobook","id":1,"favorite":true})
    );
    for (cookie, expected) in [(&mine, true), (&other, false)] {
        let list = get(&router, cookie, "/api/audiobooks?q=Lighthouse").await;
        assert_eq!(list["items"][0]["favorite"], expected);
        let detail = get(&router, cookie, "/api/audiobooks/1").await;
        assert_eq!(detail["book"]["favorite"], expected);
    }
    for _ in 0..2 {
        api(&router, &mine, "DELETE", url, Value::Null, 204).await;
    }
    assert_eq!(
        get(&router, &mine, "/api/audiobooks/1").await["book"]["favorite"],
        false
    );
    api(&router, &other, "PUT", url, Value::Null, 204).await;
    sqlx::query("DELETE FROM audiobooks WHERE id=1")
        .execute(app.db.write())
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audiobook_favorites")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(count, 0);
    app.stop().await;
}

#[tokio::test]
async fn favorites_need_a_present_book_and_contribution_rights() {
    let (app, router, mine) = start().await;
    let (id, _) = app.user("mia", "listener").await;
    let listener = app.cookie(id, None, None).await;
    let url = "/api/audiobooks/1/favorite";
    let denied = api(&router, &listener, "PUT", url, Value::Null, 403).await;
    assert_eq!(denied["error"]["code"], "listener_readonly");
    sqlx::query("UPDATE audiobooks SET missing_since=1 WHERE id=1")
        .execute(app.db.write())
        .await
        .unwrap();
    for path in [url, "/api/audiobooks/99/favorite"] {
        let missing = api(&router, &mine, "PUT", path, Value::Null, 404).await;
        assert_eq!(missing["error"]["code"], "not_found");
    }
    sqlx::query("UPDATE users SET lib_audiobooks=0")
        .execute(app.db.write())
        .await
        .unwrap();
    let denied = api(&router, &mine, "DELETE", url, Value::Null, 403).await;
    assert_eq!(denied["error"]["code"], "forbidden_library");
    app.stop().await;
}

#[tokio::test]
async fn clearing_progress_preserves_bookmarks_other_listeners_and_save_order() {
    let (app, router, other) = start().await;
    let (id, _) = app.user("mia", "listener").await;
    let me = app.cookie(id, None, None).await;
    let url = "/api/audiobooks/1/progress";
    let marks = "/api/audiobooks/1/bookmarks";
    let position =
        |sequence| json!({"position_ms":1200,"order":{"client_id":42,"sequence":sequence}});
    let saved = fixture::save(&router, &other, 1, 1500).await;
    api(&router, &me, "PUT", url, position(2), 200).await;
    api(&router, &me, "POST", marks, json!({"position_ms":800}), 201).await;
    api(&router, &me, "DELETE", url, Value::Null, 204).await;
    api(&router, &me, "PUT", url, position(1), 404).await;
    let detail = "/api/audiobooks/1";
    let book = &get(&router, &me, detail).await["book"];
    assert_eq!(book["status"], "not_started");
    assert!(book["progress"].is_null());
    assert_eq!(
        get(&router, &other, detail).await["book"]["progress"],
        saved
    );
    assert_eq!(get(&router, &me, marks).await[0]["position_ms"], 800);
    api(&router, &me, "PUT", url, position(3), 200).await;
    api(
        &router,
        &me,
        "DELETE",
        "/api/audiobooks/99/progress",
        Value::Null,
        404,
    )
    .await;
    app.stop().await;
}

fn download(cookie: &str, id: i64) -> axum::http::Request<axum::body::Body> {
    axum::http::Request::builder()
        .uri(format!("/api/audiobooks/{id}/download"))
        .header("cookie", cookie)
        .body(axum::body::Body::empty())
        .unwrap()
}

#[tokio::test]
async fn downloads_originals_in_order_and_never_follows_a_symlink() {
    use async_zip::base::read1::seek::ZipArchiveReader;
    use futures_util::io::{AsyncReadExt, Cursor};
    use std::fs;
    use tower::ServiceExt;

    let (app, router, me) = start().await;
    fixture::media(&app).await;
    let root = app.state.audiobooks_dir.as_ref().unwrap();
    let m4b = root.join("Northern Tales 2/The Lighthouse.m4b");
    let (headers, body) = fixture::send(&router, download(&me, 1), 200).await;
    assert_eq!(body, fs::read(&m4b).unwrap());
    assert_eq!(
        headers["content-disposition"],
        melodico_media::download::attachment("Ada North - The Lighthouse.m4b")
    );

    let folder = root.join("Northern Tales 01 - Crossing [read by Mia Vale]");
    let (headers, body) = fixture::send(&router, download(&me, 2), 200).await;
    assert_eq!(headers["content-type"], "application/zip");
    assert_eq!(
        headers["content-disposition"],
        melodico_media::download::attachment("Ada North - Crossing.zip")
    );
    let mut zip = ZipArchiveReader::open(Cursor::new(body)).await.unwrap();
    assert_eq!(zip.cdrs().len(), 3);
    for i in 0..3 {
        let name = format!("0{i}.mp3");
        assert_eq!(
            zip.cdrs()[i].insecure_file_name.as_str().unwrap(),
            format!("Ada North - Crossing/{name}")
        );
        let mut bytes = vec![];
        zip.file(i)
            .await
            .unwrap()
            .read_to_end(&mut bytes)
            .await
            .unwrap();
        assert_eq!(bytes, fs::read(folder.join(name)).unwrap());
    }

    let outside = tempfile::NamedTempFile::new().unwrap();
    for file in [m4b, folder.join("01.mp3")] {
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(outside.path(), file).unwrap();
    }
    fixture::send(&router, download(&me, 1), 404).await;
    let truncated = router.oneshot(download(&me, 2)).await.unwrap();
    assert!(
        axum::body::to_bytes(truncated.into_body(), 1 << 20)
            .await
            .is_err()
    );
    app.stop().await;
}

#[tokio::test]
async fn downloading_requires_both_permission_and_library() {
    let (app, router, me) = start().await;
    let (id, _) = app.user("mia", "listener").await;
    let listener = app.cookie(id, None, None).await;
    let url = "/api/audiobooks/2/download";
    let denied = api(&router, &listener, "GET", url, Value::Null, 403).await;
    assert_eq!(denied["error"]["code"], "forbidden_permission");
    fixture::send(&router, download(&me, 99), 404).await;
    sqlx::query("UPDATE users SET lib_audiobooks=0")
        .execute(app.db.write())
        .await
        .unwrap();
    let denied = api(&router, &me, "GET", url, Value::Null, 403).await;
    assert_eq!(denied["error"]["code"], "forbidden_library");
    app.stop().await;
}

#[tokio::test]
async fn rating_changes_are_private_and_can_be_cleared() {
    let (app, router, mine) = start().await;
    let (id, _) = app.user("mia", "user").await;
    let other = app.cookie(id, None, None).await;
    let mut events = app.state.events.subscribe();
    let url = "/api/audiobooks/1/rating";

    for rating in [json!(4), json!(1), json!(5), Value::Null] {
        api(&router, &mine, "PUT", url, json!({"rating":rating}), 204).await;
        let event = events.try_recv().unwrap();
        assert_eq!(event.name, "userdata.changed");
        assert_eq!(event.audience, Audience::User(1));
        assert_eq!(
            serde_json::from_str::<Value>(&event.data).unwrap(),
            json!({"kind":"audiobook","id":1,"rating":rating})
        );
        for (cookie, expected) in [(&mine, &rating), (&other, &Value::Null)] {
            let list = get(&router, cookie, "/api/audiobooks?q=Lighthouse").await;
            assert_eq!(list["items"][0].get("rating"), Some(expected));
            let detail = get(&router, cookie, "/api/audiobooks/1").await;
            assert_eq!(detail["book"].get("rating"), Some(expected));
        }
    }
    app.stop().await;
}

#[tokio::test]
async fn ratings_require_valid_stars_a_present_book_and_contribution_rights() {
    let (app, router, mine) = start().await;
    let (id, _) = app.user("mia", "listener").await;
    let listener = app.cookie(id, None, None).await;
    let url = "/api/audiobooks/1/rating";
    let stars = json!({"rating":4});
    for body in [
        json!({"rating":0}),
        json!({"rating":6}),
        json!({"rating":2.5}),
        json!({"rating":"4"}),
        json!({}),
    ] {
        let invalid = api(&router, &mine, "PUT", url, body, 422).await;
        assert_eq!(invalid["error"]["code"], "invalid_request");
    }
    let denied = api(&router, &listener, "PUT", url, stars.clone(), 403).await;
    assert_eq!(denied["error"]["code"], "listener_readonly");
    sqlx::query("UPDATE audiobooks SET missing_since=1 WHERE id=1")
        .execute(app.db.write())
        .await
        .unwrap();
    for path in [url, "/api/audiobooks/99/rating"] {
        for body in [stars.clone(), json!({"rating":null})] {
            let missing = api(&router, &mine, "PUT", path, body, 404).await;
            assert_eq!(missing["error"]["code"], "not_found");
        }
    }
    sqlx::query("UPDATE users SET lib_audiobooks=0")
        .execute(app.db.write())
        .await
        .unwrap();
    let denied = api(&router, &mine, "PUT", url, stars, 403).await;
    assert_eq!(denied["error"]["code"], "forbidden_library");
    app.stop().await;
}
