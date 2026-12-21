use melodico_core::{config, db::testing::temp_db};
use melodico_providers::openlibrary::{
    Archive,
    Fetch::{Fresh, Saved},
};
use serde_json::{Value, json};
use std::path::PathBuf;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{path, query_param},
};

async fn archive(s: &MockServer) -> (impl Sized, PathBuf, Archive) {
    let (dir, db) = temp_db().await;
    let url = s.uri().parse().unwrap();
    let config = config::OpenLibrary {
        api_url: Some(url),
        covers_url: Some(s.uri().parse().unwrap()),
        contact: Some("https://example.org".into()),
    };
    let root = dir.path().to_owned();
    (
        dir,
        root.join("openlibrary"),
        Archive::from_config(db, &config, &root).unwrap(),
    )
}

async fn once(s: &MockServer, p: &str, value: Value) {
    Mock::given(path(p))
        .respond_with(ResponseTemplate::new(200).set_body_json(value))
        .up_to_n_times(1)
        .expect(1)
        .mount(s)
        .await;
}

#[tokio::test]
async fn resolves_aliases_and_isbn_from_disk() {
    let s = MockServer::start().await;
    let (_dir, root, a) = archive(&s).await;
    once(
        &s,
        "/works/OL1W.json",
        json!({"type":"/type/redirect","location":"/works/OL2W"}),
    )
    .await;
    once(&s, "/works/OL2W.json", json!({"key":"OL2W","title":"A"})).await;
    once(
        &s,
        "/isbn/9780140328721.json",
        json!({"key":"OL3M","title":"B"}),
    )
    .await;
    once(&s, "/authors/OL4A.json", json!({"key":"OL4A","name":"C"})).await;
    for _ in 0..2 {
        let w = a.work("OL1W", Saved).await.unwrap();
        assert_eq!(w.id, "OL2W");
        assert_eq!(w.aliases, ["OL1W"]);
        let m = std::fs::metadata(root.join("works/OL2W.json"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(
            u64::try_from(w.fetched_at).unwrap(),
            m.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
        );
        assert_eq!(
            a.edition_by_isbn("9780140328721")
                .await
                .unwrap()
                .unwrap()
                .id,
            "OL3M"
        );
        assert_eq!(a.edition("OL3M", Saved).await.unwrap().title, "B");
        assert_eq!(a.author("OL4A", Saved).await.unwrap().name, "C");
    }
}

#[tokio::test]
async fn fresh_and_corrupt_files_are_downloaded_again() {
    let s = MockServer::start().await;
    let (_dir, root, a) = archive(&s).await;
    for (title, fetch) in [("A", Saved), ("B", Fresh), ("C", Saved)] {
        if title == "C" {
            std::fs::write(root.join("works/OL1W.json"), "{}").unwrap();
        }
        once(&s, "/works/OL1W.json", json!({"key":"OL1W","title":title})).await;
        assert_eq!(a.work("OL1W", fetch).await.unwrap().title, title);
        assert_eq!(a.work("OL1W", Saved).await.unwrap().title, title);
    }
}

#[tokio::test]
async fn pages_populate_individual_editions() {
    let s = MockServer::start().await;
    let (_dir, _root, a) = archive(&s).await;
    once(
        &s,
        "/works/OL1W/editions.json",
        json!({"size":1,"entries":[{"key":"OL2M","title":"A"}]}),
    )
    .await;
    once(
        &s,
        "/works/OL1W/ratings.json",
        json!({"summary":{"count":0}}),
    )
    .await;
    once(
        &s,
        "/authors/OL1A/works.json",
        json!({"size":1,"entries":[{"key":"OL1W","title":"Work"}]}),
    )
    .await;
    for _ in 0..2 {
        assert_eq!(
            a.editions("OL1W", 0, Saved).await.unwrap().items[0].id,
            "OL2M"
        );
        assert_eq!(a.edition("OL2M", Saved).await.unwrap().title, "A");
        assert!(a.ratings("OL1W", Saved).await.unwrap().is_none());
        assert_eq!(
            a.author_works("OL1A", 0, Saved).await.unwrap().items[0].title,
            "Work"
        );
    }
    assert!(a.work("../OL1W", Saved).await.is_err());
}

#[tokio::test]
async fn covers_and_photos_are_reused_only_when_jpeg() {
    let s = MockServer::start().await;
    let (_dir, _root, a) = archive(&s).await;
    once(
        &s,
        "/authors/OL1A.json",
        json!({"key":"OL1A","name":"Test","photos":[5]}),
    )
    .await;
    let mut author = a.author("OL1A", Saved).await.unwrap();
    let images = MockServer::start().await;
    Mock::given(path("/image.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![255, 216, 255, 1, 255, 217]))
        .expect(1)
        .mount(&images)
        .await;
    Mock::given(path("/b/id/3-L.jpg"))
        .and(query_param("default", "false"))
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("Location", format!("{}/image.jpg", images.uri())),
        )
        .expect(1)
        .mount(&s)
        .await;
    for p in ["/a/id/5-L.jpg", "/a/olid/OL1A-L.jpg"] {
        Mock::given(path(p))
            .and(query_param("default", "false"))
            .respond_with(
                ResponseTemplate::new(200).set_body_bytes(vec![255, 216, 255, 1, 255, 217]),
            )
            .expect(1)
            .mount(&s)
            .await;
    }
    once(&s, "/b/id/2-L.jpg", json!({})).await;
    for id in [1, 2] {
        assert!(a.cover(id).await.unwrap().is_none());
    }
    let (one, two) = tokio::join!(a.cover(3), a.cover(3));
    assert_eq!(one.unwrap().unwrap(), two.unwrap().unwrap());
    assert!(a.photo(&author).await.unwrap().unwrap().ends_with("5.jpg"));
    author.photo_ids.clear();
    assert!(
        a.photo(&author)
            .await
            .unwrap()
            .unwrap()
            .ends_with("OL1A.jpg")
    );
}
