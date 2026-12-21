mod common;
#[path = "openlibrary/fixture.rs"]
mod fixture;

use common::{TestApp, sse};
use fixture::{jpeg, post, recorded, start};
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{path, query_param},
};

const AUTHORS: &str = "/api/audiobooks/authors";

async fn answer(request: RequestBuilder, status: u16) -> Value {
    let response = request
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    let code = response.status();
    let value = response.json().await.unwrap();
    assert_eq!(code, status, "{value}");
    value
}

fn link(app: &TestApp, user: &Client, id: &str) -> RequestBuilder {
    user.put(app.url(&format!("{AUTHORS}/1/openlibrary")))
        .json(&json!({"author_id":id}))
}

async fn dahl(server: &MockServer) {
    dahl_with_photo(server, ResponseTemplate::new(200).set_body_bytes(jpeg())).await;
}

async fn dahl_with_photo(server: &MockServer, photo: ResponseTemplate) {
    for (url, body) in [
        ("/authors/OL34184A.json", recorded("author-OL34184A")),
        (
            "/authors/OL34184A/works.json",
            recorded("author-works-OL34184A"),
        ),
        ("/a/id/9395323-L.jpg", photo),
    ] {
        Mock::given(path(url))
            .respond_with(body)
            .mount(server)
            .await;
    }
}

async fn record(server: &MockServer, url: &str, data: Value) {
    Mock::given(path(url))
        .respond_with(ResponseTemplate::new(200).set_body_json(data))
        .mount(server)
        .await;
}

#[tokio::test]
async fn search_uses_the_local_name_and_pages_and_checks_access_first() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    for (query, offset, body) in [
        ("Ada North", "0", "search-authors"),
        ("Other", "10", "search-authors-empty"),
    ] {
        Mock::given(path("/search/authors.json"))
            .and(query_param("q", query))
            .and(query_param("limit", "10"))
            .and(query_param("offset", offset))
            .respond_with(recorded(body))
            .expect(1)
            .mount(&s)
            .await;
    }
    let url = app.url(&format!("{AUTHORS}/1/openlibrary/search"));
    let first = answer(user.post(&url).json(&json!({})), 200).await;
    assert_eq!(first["query"], "Ada North");
    assert_eq!(first["total"], 13);
    assert_eq!(first["results"][0]["id"], "OL34184A");
    let next = answer(user.post(&url).json(&json!({"q":" Other ","page":2})), 200).await;
    assert_eq!(next["page"], 2);
    assert_eq!(next["results"], json!([]));
    for body in [
        json!({"q":"è".repeat(201)}),
        json!({"page":0}),
        json!({"page":51}),
    ] {
        answer(user.post(&url).json(&body), 422).await;
    }
    answer(
        user.post(app.url(&format!("{AUTHORS}/99/openlibrary/search")))
            .json(&json!({})),
        404,
    )
    .await;
    answer(link(&app, &user, "OL1W"), 422).await;
    let (_, reader) = app.user("reader", "user").await;
    answer(reader.post(&url).json(&json!({})), 403).await;
    answer(link(&app, &reader, "OL1A"), 403).await;
    sqlx::query("INSERT INTO settings(key,value) VALUES ('openlibrary.enabled','false')")
        .execute(app.db.write())
        .await
        .unwrap();
    answer(user.post(&url).json(&json!({})), 409).await;
    answer(link(&app, &user, "OL1A"), 409).await;
    assert_eq!(s.received_requests().await.unwrap().len(), 2);
    app.stop().await;
}

#[tokio::test]
async fn link_refresh_and_read_with_only_audiobooks_offline() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    dahl(&s).await;
    let metadata = app.url(&format!("{AUTHORS}/1/metadata"));
    answer(user.get(&metadata), 404).await;
    let mut events = sse::open(&app, &user).await;
    let saved = answer(link(&app, &user, "OL34184A"), 200).await;
    let changes = sse::read_until(&mut events, "library.changed").await;
    assert_eq!(changes.last().unwrap().1, r#"{"audiobook_authors":[1]}"#);
    drop(events);
    assert_eq!(saved["provider_id"], "OL34184A");
    assert_eq!(saved["birth_date"], "13 September 1916");
    assert_eq!(saved["death_date"], "23 November 1990");
    assert_eq!(saved["external_ids"]["wikidata"], "Q25161");
    assert!(saved["links"][0]["url"].is_string());
    assert!(saved["alternate_names"][0].is_string());
    assert!(saved["bio"].as_str().unwrap().contains("Dahl"));
    assert_eq!(saved["works_total"], 554);
    assert_eq!(saved["works"].as_array().unwrap().len(), 50);
    let hash = melodico_scanner::covers::hash(&jpeg());
    assert_eq!(saved["photo"], hash);
    assert_eq!(saved["photo_failed"], false);
    answer(link(&app, &user, "OL34184A"), 200).await;
    assert_eq!(s.received_requests().await.unwrap().len(), 3);
    let mut fresh = answer(
        user.put(app.url(&format!("{AUTHORS}/1/openlibrary")))
            .json(&json!({"author_id":"OL34184A","refresh":true})),
        200,
    )
    .await;
    assert_eq!(s.received_requests().await.unwrap().len(), 6);
    let (_, reader) = app.user("reader", "user").await;
    sqlx::raw_sql(
        "UPDATE users SET lib_music=0,lib_audiobooks=1 WHERE username='reader';
        INSERT INTO settings(key,value) VALUES ('openlibrary.enabled','false');",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    assert_eq!(
        fresh.as_object_mut().unwrap().remove("photo_failed"),
        Some(json!(false))
    );
    assert_eq!(answer(reader.get(&metadata), 200).await, fresh);
    let profile = answer(reader.get(app.url(&format!("{AUTHORS}/1"))), 200).await;
    assert_eq!(profile["image"], hash);
    assert_eq!(profile["linked"], true);
    let url = app.url(&format!("{AUTHORS}/1/image?size=64&v={hash}"));
    let image = reader.get(&url).send().await.unwrap();
    assert_eq!(image.status(), 200);
    assert!(
        image.headers()["cache-control"]
            .to_str()
            .unwrap()
            .contains("immutable")
    );
    assert_eq!(image.headers()["content-type"], "image/webp");
    let cached = reader
        .get(&url)
        .header("if-none-match", &image.headers()["etag"])
        .send()
        .await
        .unwrap();
    assert_eq!(cached.status(), 304);
    assert_eq!(s.received_requests().await.unwrap().len(), 6);
    app.stop().await;
}

#[tokio::test]
async fn refreshing_the_same_author_clears_a_portrait_on_photo_404() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    dahl(&s).await;
    let first = answer(link(&app, &user, "OL34184A"), 200).await;
    let profile = app.url(&format!("{AUTHORS}/1"));
    let hash = melodico_scanner::covers::hash(&jpeg());
    assert_eq!(first["photo"], hash);
    assert_eq!(answer(user.get(&profile), 200).await["image"], hash);

    s.reset().await;
    dahl_with_photo(&s, ResponseTemplate::new(404)).await;
    let saved = answer(
        user.put(app.url(&format!("{AUTHORS}/1/openlibrary")))
            .json(&json!({"author_id":"OL34184A","refresh":true})),
        200,
    )
    .await;
    assert_eq!(saved["provider_id"], "OL34184A");
    assert_eq!(saved.get("photo"), Some(&Value::Null));
    assert_eq!(saved["photo_failed"], false);
    let refreshed = answer(user.get(&profile), 200).await;
    assert_eq!(refreshed.get("image"), Some(&Value::Null));
    assert_eq!(refreshed["linked"], true);
    app.stop().await;
}

#[tokio::test]
async fn failed_relink_and_invalid_refresh_keep_the_last_readable_portrait() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    dahl(&s).await;
    let first = answer(link(&app, &user, "OL34184A"), 200).await;
    let hash = first["photo"].as_str().unwrap();
    s.reset().await;
    for (id, photo, response) in [
        ("OL2A", 44, ResponseTemplate::new(500)),
        (
            "OL3A",
            45,
            ResponseTemplate::new(200).set_body_bytes(b"not jpeg".to_vec()),
        ),
        // The same photo ID as the first portrait, with JPEG markers but no valid image.
        (
            "OL4A",
            9_395_323,
            ResponseTemplate::new(200).set_body_bytes(vec![255, 216, 255, 1, 255, 217]),
        ),
    ] {
        record(
            &s,
            &format!("/authors/{id}.json"),
            json!({"key":id,"name":"Other","photos":[photo]}),
        )
        .await;
        record(
            &s,
            &format!("/authors/{id}/works.json"),
            json!({"size":0,"entries":[]}),
        )
        .await;
        Mock::given(path(format!("/a/id/{photo}-L.jpg")))
            .respond_with(response)
            .expect(1)
            .mount(&s)
            .await;
        let result = answer(
            user.put(app.url(&format!("{AUTHORS}/1/openlibrary")))
                .json(&json!({"author_id":id, "refresh":photo == 9_395_323})),
            200,
        )
        .await;
        assert_eq!(result["provider_id"], id);
        assert_eq!(result["photo_failed"], true);
        let profile = answer(user.get(app.url(&format!("{AUTHORS}/1"))), 200).await;
        assert_eq!(profile["image"], hash);
    }
    let image = user
        .get(app.url(&format!("{AUTHORS}/1/image?size=128&v={hash}")))
        .send()
        .await
        .unwrap();
    assert_eq!(image.status(), 200);
    assert_eq!(image.headers()["content-type"], "image/webp");
    app.stop().await;
}

#[tokio::test]
async fn changing_the_link_keeps_manual_biography_and_portrait() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    dahl(&s).await;
    sqlx::query(
        "UPDATE audiobook_authors SET image_ref='manual.jpg',image_hash='local',bio='Manual'",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    answer(link(&app, &user, "OL34184A"), 200).await;
    record(
        &s,
        "/authors/OL2A.json",
        json!({"key":"OL2A","name":"Other"}),
    )
    .await;
    record(
        &s,
        "/authors/OL2A/works.json",
        json!({"size":0,"entries":[]}),
    )
    .await;
    let linked = answer(link(&app, &user, "OL2A"), 200).await;
    assert!(linked["photo"].is_null());
    assert_eq!(linked["photo_failed"], false);
    let saved = answer(user.get(app.url(&format!("{AUTHORS}/1/metadata"))), 200).await;
    assert_eq!(saved["provider_id"], "OL2A");
    let detail = answer(user.get(app.url(&format!("{AUTHORS}/1"))), 200).await;
    assert_eq!(detail["image"], "local");
    assert_eq!(detail["bio"], "Manual");
    app.stop().await;
}

#[tokio::test]
async fn imported_credits_have_ids_in_order_and_resolve_on_list_and_author_pages() {
    let s = MockServer::start().await;
    let (app, user) = start(&s).await;
    record(
        &s,
        "/works/OL1W.json",
        json!({"key":"OL1W","title":"Work","authors":["OL2A","OL3A"]}),
    )
    .await;
    record(
        &s,
        "/works/OL1W/editions.json",
        json!({"size":0,"entries":[]}),
    )
    .await;
    record(
        &s,
        "/authors/OL2A.json",
        json!({"key":"OL2A","name":"New Writer","alternate_names":["ADA  north"]}),
    )
    .await;
    record(
        &s,
        "/authors/OL3A.json",
        json!({"key":"OL3A","name":"Second Writer"}),
    )
    .await;
    let body = json!({"work_id":"OL1W","use_cover":false});
    let result = post(&app, &user, "import", 2, body, 200).await;
    assert_eq!(result["linked"], 2);
    let book = answer(user.get(app.url("/api/audiobooks/2")), 200).await;
    let ids = book["book"]["author_ids"].as_array().unwrap();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    let list = answer(user.get(app.url(AUTHORS)), 200).await;
    let books = answer(user.get(app.url("/api/audiobooks")), 200).await;
    let card = books["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|book| book["id"] == 2)
        .unwrap();
    assert_eq!(card["author_ids"], json!(ids));
    for (index, name) in ["New Writer", "Second Writer"].iter().enumerate() {
        let id = ids[index].as_i64().unwrap();
        let entry = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == id)
            .unwrap();
        assert_eq!(entry["name"], *name);
        let profile = answer(user.get(app.url(&format!("{AUTHORS}/{id}"))), 200).await;
        assert_eq!(profile["name"], *name);
        assert_eq!(profile["linked"], true);
    }
    let fill = json!({"work_id":"OL1W","use_cover":false,"mode":"fill"});
    assert_eq!(
        post(&app, &user, "import", 1, fill.clone(), 200).await["linked"],
        1
    );
    let alternate = answer(user.get(app.url(&format!("{AUTHORS}/1/metadata"))), 200).await;
    assert_eq!(alternate["provider_id"], "OL2A");
    dahl(&s).await;
    answer(link(&app, &user, "OL34184A"), 200).await;
    assert_eq!(post(&app, &user, "import", 1, fill, 200).await["linked"], 0);
    let original = answer(user.get(app.url(&format!("{AUTHORS}/1/metadata"))), 200).await;
    assert_eq!(original["provider_id"], "OL34184A");
    record(
        &s,
        "/authors/OL2A/works.json",
        json!({"size":0,"entries":[]}),
    )
    .await;
    answer(link(&app, &user, "OL2A"), 200).await;
    let profile = answer(user.get(app.url(&format!("{AUTHORS}/1"))), 200).await;
    assert!(profile["image"].is_null());
    app.stop().await;
}
