//! Isolate counters from concurrent archive and model tests.
use melodico_core::{config, db::testing::temp_db, metrics::metrics};
use melodico_providers::openlibrary::{Archive, Error, OpenLibrary};
use serde_json::json;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};

#[tokio::test]
async fn successful_http_responses_still_need_valid_records_and_images() {
    let (dir, db) = temp_db().await;
    let server = MockServer::start().await;
    let config = config::OpenLibrary {
        api_url: Some(format!("{}/ol/", server.uri()).parse().unwrap()),
        covers_url: Some(server.uri().parse().unwrap()),
        contact: Some("https://example.org".into()),
    };
    let client = OpenLibrary::new(db.clone(), &config).unwrap();
    for (id, value) in [
        (1, json!({"type":"/type/delete"})),
        (2, json!({})),
        (3, json!({"type":"/type/redirect","location":"OL1A"})),
        (4, json!({"type":"/type/redirect","location":"OL5W"})),
        (5, json!({"key":"OL5W","title":"Canonical"})),
        (6, json!({"key":"OL6W"})),
    ] {
        Mock::given(path(format!("/ol/works/OL{id}W.json")))
            .respond_with(ResponseTemplate::new(200).set_body_json(value))
            .expect(1)
            .mount(&server)
            .await;
    }
    Mock::given(path("/b/id/7-L.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>Unavailable</html>"))
        .expect(1)
        .mount(&server)
        .await;
    assert!(matches!(client.work("OL1W").await, Err(Error::NotFound)));
    for id in ["OL2W", "OL3W", "OL6W"] {
        assert!(matches!(client.work(id).await, Err(Error::Invalid(_))));
    }
    assert_eq!(client.work("OL4W").await.unwrap().id, "OL5W");
    let archive = Archive::new(client, dir.path().to_owned());
    assert!(archive.cover(7).await.unwrap().is_none());

    let text = metrics().render(&db);
    for (result, count) in [("empty", 1), ("invalid", 4), ("ok", 2)] {
        for prefix in [
            r#"melodico_provider_attempts_total{service="openlibrary""#,
            r#"melodico_provider_operations_total{service="openlibrary",operation="import""#,
        ] {
            let sample = format!(r#"{prefix},result="{result}"}} {count}"#);
            assert!(
                text.lines().any(|line| line == sample),
                "missing {sample} in {text}"
            );
        }
    }
}
