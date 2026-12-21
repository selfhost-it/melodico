mod common;
#[path = "openlibrary/fixture.rs"]
mod fixture;

use fixture::{jpeg, post, recorded, start};
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{path, query_param},
};

#[tokio::test]
async fn default_fields_words_and_pagination() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    Mock::given(path("/search.json"))
        .and(query_param("title", "The Lighthouse"))
        .and(query_param("author", "Ada North"))
        .respond_with(recorded("search-q"))
        .expect(1)
        .mount(&s)
        .await;
    Mock::given(path("/search.json"))
        .and(query_param("q", "fox"))
        .and(query_param("page", "2"))
        .respond_with(recorded("search-empty"))
        .expect(1)
        .mount(&s)
        .await;
    Mock::given(path("/search.json"))
        .and(query_param("author", "Eco"))
        .respond_with(recorded("search-title-author"))
        .expect(1)
        .mount(&s)
        .await;
    let found = post(&app, &user, "search", 1, json!({}), 200).await;
    assert_eq!(found["query"], "The Lighthouse Ada North");
    assert_eq!(found["results"][0]["id"], "OL45804W");
    let empty = post(&app, &user, "search", 1, json!({"q":" fox ","page":2}), 200).await;
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["page"], 2);
    let eco = post(&app, &user, "search", 1, json!({"author":"Eco"}), 200).await;
    assert_eq!(eco["results"][0]["authors"][0]["name"], "Umberto Eco");
    app.stop().await;
}

#[tokio::test]
async fn isbn_and_direct_lookups_share_the_archive() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    Mock::given(path("/isbn/9780140328721.json"))
        .respond_with(
            ResponseTemplate::new(302).insert_header("Location", "/books/OL7353617M.json"),
        )
        .expect(1)
        .mount(&s)
        .await;
    for (p, name) in [
        ("/books/OL7353617M.json", "isbn-9780140328721"),
        ("/works/OL45804W.json", "work-OL45804W"),
        ("/authors/OL34184A.json", "author-OL34184A"),
    ] {
        Mock::given(path(p))
            .respond_with(recorded(name))
            .expect(1)
            .mount(&s)
            .await;
    }
    for q in [
        "978-0-14-032872-1",
        "OL7353617M",
        "OL45804W",
        "https://openlibrary.org/works/OL45804W/Fox",
    ] {
        let found = post(&app, &user, "search", 1, json!({"q":q}), 200).await;
        assert_eq!(found["total"], 1);
        assert_eq!(found["results"][0]["authors"][0]["name"], "Roald Dahl");
        if q.starts_with("978") || q.ends_with('M') {
            assert_eq!(found["results"][0]["edition_id"], "OL7353617M");
        }
    }
    let missing = post(&app, &user, "search", 1, json!({"q":"080442957X"}), 200).await;
    assert_eq!(missing["results"], json!([]));
    app.stop().await;
}

#[tokio::test]
async fn validation_and_switch_precede_network() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    for body in [
        json!({"page":0}),
        json!({"page":51}),
        json!({"q":"è".repeat(201)}),
    ] {
        post(&app, &user, "search", 1, body, 422).await;
    }
    for body in [
        json!({"work_id":"OL1A"}),
        json!({"work_id":"OL1W","editions_offset":10001}),
        json!({"work_id":"OL1W","edition_id":"bad"}),
    ] {
        post(&app, &user, "preview", 1, body, 422).await;
    }
    post(&app, &user, "search", 100, json!({}), 404).await;
    sqlx::query("INSERT INTO settings(key,value) VALUES ('openlibrary.enabled','false')")
        .execute(app.db.write())
        .await
        .unwrap();
    let result = post(&app, &user, "search", 1, json!({}), 409).await;
    assert_eq!(result["error"]["code"], "openlibrary_disabled");
    post(&app, &user, "preview", 1, json!({"work_id":"OL1W"}), 409).await;
    post(
        &app,
        &user,
        "import",
        1,
        json!({"work_id":"OL1W","use_cover":false}),
        409,
    )
    .await;
    assert_eq!(
        user.get(app.url("/api/openlibrary/covers/2?size=64"))
            .send()
            .await
            .unwrap()
            .status(),
        409
    );
    assert!(s.received_requests().await.unwrap().is_empty());
    app.stop().await;
}

#[tokio::test]
async fn service_unavailable_after_retries() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    Mock::given(path("/search.json"))
        .respond_with(ResponseTemplate::new(503))
        .expect(3)
        .mount(&s)
        .await;
    let body = post(&app, &user, "search", 1, json!({}), 502).await;
    assert_eq!(body["error"]["code"], "openlibrary_unreachable");
    app.stop().await;
}

#[tokio::test]
async fn result_covers_are_immutable() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    Mock::given(path("/b/id/7-L.jpg"))
        .and(query_param("default", "false"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg()))
        .expect(1)
        .mount(&s)
        .await;
    for id in ["7", "7", "0", "-1", "bad", "8"] {
        let r = user
            .get(app.url(&format!("/api/openlibrary/covers/{id}?size=64")))
            .send()
            .await
            .unwrap();
        if id == "7" {
            assert_eq!(r.status(), 200);
            assert_eq!(r.headers()["content-type"], "image/webp");
            assert!(
                r.headers()["cache-control"]
                    .to_str()
                    .unwrap()
                    .contains("immutable")
            );
        } else {
            assert_eq!(r.status(), 404);
        }
    }
    assert_eq!(s.received_requests().await.unwrap().len(), 2);
    app.stop().await;
}
