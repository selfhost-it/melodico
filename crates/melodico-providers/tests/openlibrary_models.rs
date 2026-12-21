//! Public API recordings served only by the local mock.
use melodico_core::{config, db::testing::temp_db};
use melodico_providers::openlibrary::{Error, OpenLibrary, WorkSearch};
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{path, query_param},
};

async fn client(s: &MockServer) -> (impl Sized, OpenLibrary) {
    let (dir, db) = temp_db().await;
    // Mount every endpoint below a path, as on a mirror behind a reverse proxy.
    let url = format!("{}/ol/", s.uri()).parse().unwrap();
    (
        dir,
        OpenLibrary::new(
            db,
            &config::OpenLibrary {
                api_url: Some(url),
                covers_url: Some(s.uri().parse().unwrap()),
                contact: Some("https://example.org".into()),
            },
        )
        .unwrap(),
    )
}

fn fixture(name: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_string(
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/openlibrary/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    )
}

#[tokio::test]
async fn searches_and_subjects() {
    let s = MockServer::start().await;
    let (_dir, c) = client(&s).await;
    for (p, field, words, file) in [
        ("search", "q", "fantastic mr fox", "search-q"),
        (
            "search",
            "title",
            "il nome della rosa",
            "search-title-author",
        ),
        ("search", "q", "nothing", "search-empty"),
        ("search/authors", "q", "roald dahl", "search-authors"),
        ("search/authors", "q", "nothing", "search-authors-empty"),
        (
            "subjects/science_fiction",
            "offset",
            "0",
            "subject-science_fiction",
        ),
    ] {
        Mock::given(path(format!("/ol/{p}.json")))
            .and(query_param(field, words))
            .respond_with(fixture(file))
            .expect(1)
            .mount(&s)
            .await;
    }
    let search = |q: &str| WorkSearch {
        q: Some(q.into()),
        ..WorkSearch::default()
    };
    let hits = c
        .search_works(&search("fantastic mr fox"), 1)
        .await
        .unwrap();
    assert_eq!(hits.total, 72);
    assert_eq!(hits.items[0].authors[0].id, "OL34184A");
    assert_eq!(hits.items[0].first_publish_year, Some(1970));
    let fields = WorkSearch {
        title: Some("il nome della rosa".into()),
        author: Some("umberto eco".into()),
        q: None,
    };
    assert_eq!(
        c.search_works(&fields, 1).await.unwrap().items[0].authors[0].name,
        "Umberto Eco"
    );
    assert_eq!(
        c.search_works(&search("nothing"), 1).await.unwrap().items,
        []
    );
    assert_eq!(
        c.search_authors("roald dahl", 1).await.unwrap().items[0].id,
        "OL34184A"
    );
    assert_eq!(c.search_authors("nothing", 1).await.unwrap().items, []);
    assert_eq!(
        c.subject("Science Fiction", 0).await.unwrap().items[0].authors[0].name,
        "Lewis Carroll"
    );
}

#[tokio::test]
async fn entities_and_pages() {
    let s = MockServer::start().await;
    let (_dir, c) = client(&s).await;
    for (p, file) in [
        ("works/OL45804W", "work-OL45804W"),
        ("works/OL1839372W", "work-OL1839372W"),
        ("works/OL45804W/ratings", "ratings-OL45804W"),
        ("works/OL45804W/editions", "editions-OL45804W"),
        ("authors/OL34184A", "author-OL34184A"),
        ("authors/OL26320A", "author-OL26320A"),
        ("authors/OL34184A/works", "author-works-OL34184A"),
        ("books/OL7353617M", "edition-OL7353617M"),
    ] {
        Mock::given(path(format!("/ol/{p}.json")))
            .respond_with(fixture(file))
            .mount(&s)
            .await;
    }
    Mock::given(path("/ol/isbn/9780140328721.json"))
        .respond_with(
            ResponseTemplate::new(302).insert_header("Location", "/ol/books/OL7353617M.json"),
        )
        .mount(&s)
        .await;
    let work = c.work("OL45804W").await.unwrap();
    assert_eq!(work.title, "Fantastic Mr Fox");
    assert_eq!(work.cover_ids[0], 6_498_519);
    assert!(work.description.is_some());
    let other = c.work("OL1839372W").await.unwrap();
    assert!(other.description.is_some());
    assert_eq!(other.first_publish_year, Some(1990));
    let edition = c.isbn("9780140328721").await.unwrap();
    assert_eq!(edition.id, "OL7353617M");
    assert_eq!(edition.languages, ["eng"]);
    assert_eq!(edition.isbn_13, ["9780140328721"]);
    assert_eq!(
        c.edition(&edition.id).await.unwrap().work_id,
        Some(work.id.clone())
    );
    assert_eq!(c.editions(&work.id, 0).await.unwrap().total, 161);
    assert_eq!(c.ratings(&work.id).await.unwrap().unwrap().count, 123);
    let author = c.author(&work.author_ids[0]).await.unwrap();
    assert_eq!(author.photo_ids[0], 9_395_323);
    assert_eq!(author.external_ids["wikidata"], "Q25161");
    assert!(author.bio.is_some());
    assert!(c.author("OL26320A").await.unwrap().bio.is_some());
    assert_eq!(c.author_works(&author.id, 0).await.unwrap().total, 554);
}

#[tokio::test]
async fn aliases_deletion_and_cycles() {
    let s = MockServer::start().await;
    let (_dir, c) = client(&s).await;
    for (n, v) in [
        (
            1,
            json!({"type":{"key":"/type/redirect"},"location":"/works/OL2W"}),
        ),
        (2, json!({"key":"OL2W","title":"Canonical"})),
        (3, json!({"type":"/type/delete"})),
        (4, json!({"type":"/type/redirect","location":"OL4W"})),
    ] {
        Mock::given(path(format!("/ol/works/OL{n}W.json")))
            .respond_with(ResponseTemplate::new(200).set_body_json(v))
            .mount(&s)
            .await;
    }
    Mock::given(path("/ol/works/OL5W.json"))
        .respond_with(ResponseTemplate::new(302).insert_header("Location", "/ol/works/OL1W.json"))
        .mount(&s)
        .await;
    assert_eq!(c.work("OL1W").await.unwrap().aliases, ["OL1W"]);
    assert_eq!(c.work("OL5W").await.unwrap().aliases, ["OL5W", "OL1W"]);
    assert!(matches!(c.work("OL3W").await, Err(Error::NotFound)));
    assert!(matches!(c.work("OL4W").await, Err(Error::Invalid(_))));
}
