mod common;
#[path = "openlibrary/decisions.rs"]
mod decisions;
#[path = "openlibrary/fixture.rs"]
mod fixture;
#[path = "openlibrary/portable.rs"]
mod portable;
#[path = "openlibrary/storage.rs"]
mod storage;

use common::sse;
use fixture::{jpeg, post, start};
use serde_json::{Value, json};
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};

async fn catalog(s: &MockServer) {
    let edition = json!({"key":"OL2M","title":"Edition","works":["/works/OL1W"],"covers":[4],"languages":[{"key":"/languages/ita"}]});
    for (p, v) in [
        (
            "/works/OL1W.json",
            json!({"key":"OL1W","title":"Work","first_publish_date":"c1970",
            "authors":[{"author":{"key":"/authors/OL3A"}}],"description":"Plot","covers":[1]}),
        ),
        (
            "/works/OL1W/editions.json",
            json!({"size":1,"entries":[edition.clone()]}),
        ),
        (
            "/works/OL1W/ratings.json",
            json!({"summary":{"average":4.5,"count":20}}),
        ),
        ("/books/OL2M.json", edition),
        (
            "/books/OL9M.json",
            json!({"key":"OL9M","title":"Wrong","works":["OL9W"]}),
        ),
        (
            "/authors/OL3A.json",
            json!({"key":"OL3A","name":"Author","photos":[5]}),
        ),
    ] {
        Mock::given(path(p))
            .respond_with(ResponseTemplate::new(200).set_body_json(v))
            .mount(s)
            .await;
    }
    for p in ["/b/id/4-L.jpg", "/a/id/5-L.jpg"] {
        Mock::given(path(p))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg()))
            .mount(s)
            .await;
    }
}

fn assert_imported_book(book: &Value) {
    assert_eq!(book["book"]["title"], "The Lighthouse");
    assert_eq!(book["book"]["authors"], json!(["Author"]));
    assert_eq!(book["book"]["year"], 1970);
    assert_eq!(book["book"]["description"], "Plot");
    assert_eq!(
        book["book"]["cover_hash"],
        melodico_scanner::covers::hash(&jpeg())
    );
    let color = melodico_scanner::covers::found("openlibrary", "4", Ok(jpeg()))
        .unwrap()
        .color
        .unwrap();
    assert_eq!(book["book"]["dominant_color"], color);
    assert_eq!(
        book["book"]["ambient_color"],
        melodico_core::color::ambient_hex(&color).unwrap()
    );
    assert_eq!(book["import"]["cover_imported"], true);
    assert_eq!(book["import"]["edition_id"], "OL2M");
}

#[tokio::test]
async fn compares_then_imports_offline_and_refreshes() {
    let s = MockServer::start().await;
    catalog(&s).await;
    let (app, user) = start(&s).await;
    let choice = json!({"work_id":"OL1W","edition_id":"OL2M"});
    let preview = post(&app, &user, "preview", 1, choice.clone(), 200).await;
    assert_eq!(preview["fields"][0]["outcome"], "replaced");
    assert_eq!(preview["fields"][1]["result"], "1970");
    assert_eq!(preview["fields"][2]["outcome"], "added");
    assert_eq!(preview["cover_id"], 4);
    assert_eq!(preview["editions"]["items"][0]["languages"][0], "ita");
    assert_eq!(preview["rating"]["count"], 20);
    assert_eq!(s.received_requests().await.unwrap().len(), 4);
    let fill = post(
        &app,
        &user,
        "preview",
        1,
        json!({"work_id":"OL1W","mode":"fill"}),
        200,
    )
    .await;
    assert_eq!(fill["fields"][0]["outcome"], "kept");
    assert_eq!(fill["fields"][1]["result"], "1999");
    assert_eq!(fill["cover_id"], 1);
    assert_eq!(s.received_requests().await.unwrap().len(), 4);
    post(
        &app,
        &user,
        "preview",
        1,
        json!({"work_id":"OL1W","edition_id":"OL9M"}),
        422,
    )
    .await;
    let mut events = sse::open(&app, &user).await;
    let mut request = choice;
    request["use_cover"] = true.into();
    let imported = post(&app, &user, "import", 1, request.clone(), 200).await;
    let revision = imported["revision"].as_str().unwrap();
    assert_eq!(revision.len(), 32);
    assert_eq!(
        imported,
        json!({"revision":revision,"work_id":"OL1W","title":"Work","authors":["Author"],"cover":true,"cover_failed":false,"linked":1})
    );
    let got = sse::read_until(&mut events, "library.changed").await;
    assert_eq!(got.last().unwrap().1, r#"{"audiobooks":[1]}"#);
    drop(events);
    let book: Value = user
        .get(app.url("/api/audiobooks/1"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_imported_book(&book);
    let cover = user
        .get(app.url("/api/audiobooks/1/cover?size=64"))
        .send()
        .await
        .unwrap();
    assert_eq!(cover.status(), 200);
    let (original, overrides): (String, String) =
        sqlx::query_as("SELECT file_values,override_values FROM audiobooks WHERE id=1")
            .fetch_one(app.db.read())
            .await
            .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&original).unwrap(),
        json!({"authors":["Ada North"],"year":1999})
    );
    assert_eq!(
        serde_json::from_str::<Value>(&overrides).unwrap()["cover_ref"],
        "4"
    );
    let before = s.received_requests().await.unwrap().len();
    post(&app, &user, "import", 2, request.clone(), 200).await;
    assert_eq!(s.received_requests().await.unwrap().len(), before);
    let counts: (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM book_works),
        (SELECT count(*) FROM book_editions),(SELECT count(photo_hash) FROM book_authors),
        (SELECT count(*) FROM book_work_authors),count(*) FROM audiobook_imports",
    )
    .fetch_one(app.db.read())
    .await
    .unwrap();
    assert_eq!(counts, (1, 1, 1, 1, 2));
    request["refresh"] = true.into();
    post(&app, &user, "import", 2, request, 200).await;
    assert_eq!(s.received_requests().await.unwrap().len(), before + 5);
    app.stop().await;
}

#[tokio::test]
async fn missing_artwork_does_not_block_an_incomplete_work() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    for (p, v) in [
        (
            "/works/OL1W.json",
            json!({"key":"OL1W","title":"Book","covers":[10]}),
        ),
        ("/works/OL1W/editions.json", json!({"size":0,"entries":[]})),
    ] {
        Mock::given(path(p))
            .respond_with(ResponseTemplate::new(200).set_body_json(v))
            .mount(&s)
            .await;
    }
    let result = post(
        &app,
        &user,
        "import",
        1,
        json!({"work_id":"OL1W","use_cover":true}),
        200,
    )
    .await;
    assert_eq!(result["cover"], false);
    assert_eq!(result["cover_failed"], true);
    assert_eq!(result["authors"], json!([]));
    app.stop().await;
}

#[tokio::test]
async fn edition_with_a_merged_work_resolves_on_the_canonical_preview() {
    let s = MockServer::start().await;
    catalog(&s).await;
    let (app, user) = start(&s).await;
    for (p, v) in [
        (
            "/works/OL8W.json",
            json!({"type":"/type/redirect","location":"/works/OL1W"}),
        ),
        (
            "/books/OL8M.json",
            json!({"key":"OL8M","title":"Old edition","works":["OL8W"]}),
        ),
    ] {
        Mock::given(path(p))
            .respond_with(ResponseTemplate::new(200).set_body_json(v))
            .expect(1)
            .mount(&s)
            .await;
    }
    let found = post(&app, &user, "search", 1, json!({"q":"OL8M"}), 200).await;
    let hit = &found["results"][0];
    assert_eq!(hit["id"], "OL1W");
    let result = post(
        &app,
        &user,
        "preview",
        1,
        json!({"work_id":hit["id"],"edition_id":hit["edition_id"]}),
        200,
    )
    .await;
    assert_eq!(result["work"]["title"], "Work");
    app.stop().await;
}

#[tokio::test]
async fn only_an_explicit_opt_out_restores_the_file_cover() {
    let s = MockServer::start().await;
    catalog(&s).await;
    let (app, user) = start(&s).await;
    sqlx::query("UPDATE audiobooks SET cover_hash='file',dominant_color='#0044ff' WHERE id=1")
        .execute(app.db.write())
        .await
        .unwrap();
    let first = json!({"work_id":"OL1W","edition_id":"OL2M","use_cover":true});
    assert_eq!(
        post(&app, &user, "import", 1, first, 200).await["cover"],
        true
    );
    let read = || melodico_core::audiobooks::detail(&app.db, 1, 1);
    let imported = read().await.unwrap().book;
    assert_eq!(
        imported.cover_hash,
        Some(melodico_scanner::covers::hash(&jpeg()))
    );

    unavailable_covers(&s).await;
    for (edition, use_cover, refresh, failed) in [
        ("OL6M", false, false, false),
        ("OL6M", true, true, false),
        ("OL7M", true, true, true),
        ("OL8M", true, false, true),
    ] {
        let request =
            json!({"work_id":"OL6W","edition_id":edition,"use_cover":use_cover,"refresh":refresh});
        let result = post(&app, &user, "import", 1, request, 200).await;
        assert_eq!(result["cover"], false);
        assert_eq!(result["cover_failed"], failed);
        let detail = read().await.unwrap();
        let saved = detail.import.unwrap();
        assert!(saved.use_cover && saved.cover_imported);
        assert_eq!(saved.edition_id.as_deref(), Some(edition));
        assert_eq!(detail.book.description.as_deref(), Some("New plot"));
        assert_eq!(detail.book.cover_hash, imported.cover_hash);
        assert_eq!(detail.book.dominant_color, imported.dominant_color);
        assert_eq!(detail.book.ambient_color, imported.ambient_color);
        let cover = user
            .get(app.url("/api/audiobooks/1/cover?size=64"))
            .send()
            .await
            .unwrap();
        assert_eq!(cover.status(), 200);
    }
    let off = json!({"work_id":"OL1W","edition_id":"OL2M","use_cover":false});
    let result = post(&app, &user, "import", 1, off, 200).await;
    assert_eq!(result["cover_failed"], false);
    let detail = read().await.unwrap();
    let saved = detail.import.unwrap();
    assert!(!saved.use_cover && !saved.cover_imported);
    assert_eq!(detail.book.cover_hash.as_deref(), Some("file"));
    assert_eq!(detail.book.dominant_color.as_deref(), Some("#0044ff"));
    assert_eq!(
        detail.book.ambient_color,
        melodico_core::color::ambient_hex("#0044ff")
    );
    app.stop().await;
}

async fn unavailable_covers(s: &MockServer) {
    // One edition offers no image, one returns 404, one returns invalid bytes.
    for (p, v) in [
        (
            "/works/OL6W.json",
            json!({"key":"OL6W","title":"Other","description":"New plot"}),
        ),
        ("/works/OL6W/editions.json", json!({"size":0,"entries":[]})),
        (
            "/books/OL6M.json",
            json!({"key":"OL6M","title":"None","works":["OL6W"]}),
        ),
        (
            "/books/OL7M.json",
            json!({"key":"OL7M","title":"Missing","works":["OL6W"],"covers":[7]}),
        ),
        (
            "/books/OL8M.json",
            json!({"key":"OL8M","title":"Bad","works":["OL6W"],"covers":[8]}),
        ),
    ] {
        Mock::given(path(p))
            .respond_with(ResponseTemplate::new(200).set_body_json(v))
            .mount(s)
            .await;
    }
    Mock::given(path("/b/id/8-L.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"broken".to_vec()))
        .mount(s)
        .await;
}

#[tokio::test]
async fn a_legacy_editor_cannot_contact_open_library_or_change_a_book() {
    let server = MockServer::start().await;
    let (app, _) = start(&server).await;
    let (id, user) = app.user("maria", "user").await;
    sqlx::query(r#"UPDATE users SET perm_overrides='{"edit_metadata":true}' WHERE id=?"#)
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    for route in ["search", "preview", "import"] {
        let response = post(&app, &user, route, 1, json!({"work_id":"OL1W"}), 403).await;
        assert_eq!(response["error"]["code"], "forbidden");
    }
    assert!(server.received_requests().await.unwrap().is_empty());
    let title: String = sqlx::query_scalar("SELECT title FROM audiobooks WHERE id=1")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(title, "The Lighthouse");
    app.stop().await;
}
