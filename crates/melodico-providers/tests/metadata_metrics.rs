use melodico_core::{config, db::testing::temp_db, metrics::metrics};
use melodico_providers::openlibrary::{Archive, Fetch::Saved, OpenLibrary, WorkSearch};
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{path, query_param},
};

#[tokio::test]
async fn repeated_empty_search_and_archived_absences_count_as_negative() {
    let (dir, db) = temp_db().await;
    let server = MockServer::start().await;
    Mock::given(path("/search.json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"numFound":0,"docs":[]})))
        .expect(1)
        .mount(&server)
        .await;
    let base = Some(server.uri().parse().unwrap());
    let client = OpenLibrary::new(
        db.clone(),
        &config::OpenLibrary {
            api_url: base.clone(),
            covers_url: base,
            contact: Some("https://example.org".into()),
        },
    )
    .unwrap();
    let query = WorkSearch {
        q: Some("private-title".into()),
        ..WorkSearch::default()
    };
    let (a, b) = tokio::join!(
        client.search_works(&query, 1),
        client.search_works(&query, 1)
    );
    assert_eq!(a.unwrap().total, 0);
    assert_eq!(b.unwrap().total, 0);
    let text = metrics().render(&db);
    assert!(text.contains(r#"cache_lookups_total{cache="metadata",result="miss"} 1"#));
    assert!(text.contains(r#"cache_lookups_total{cache="metadata",result="negative"} 1"#));
    assert!(text.contains(r#"provider_attempts_total{service="openlibrary",result="empty"} 1"#));
    assert!(!text.contains("private-title"));

    author_responses(&server, &client).await;
    let text = metrics().render(&db);
    for line in [
        r#"melodico_provider_attempts_total{service="openlibrary",result="empty"} 4"#,
        r#"melodico_provider_attempts_total{service="openlibrary",result="invalid"} 1"#,
        r#"melodico_cache_lookups_total{cache="metadata",result="negative"} 4"#,
        r#"melodico_cache_lookups_total{cache="metadata",result="invalid"} 1"#,
    ] {
        assert!(
            text.lines().any(|sample| sample == line),
            "missing {line} in {text}"
        );
    }

    let archive = Archive::new(client, dir.path().to_owned());
    for (resource, value) in [
        ("/works/OL1W/ratings.json", json!({"summary":{"count":0}})),
        (
            "/works/OL2W/ratings.json",
            json!({"summary":{"count":2,"average":3.0}}),
        ),
        ("/works/OL1W/editions.json", json!({"size":0,"entries":[]})),
        ("/authors/OL1A/works.json", json!({"size":1,"entries":[{}]})),
    ] {
        Mock::given(path(resource))
            .respond_with(ResponseTemplate::new(200).set_body_json(value))
            .expect(1)
            .mount(&server)
            .await;
    }
    for _ in 0..2 {
        assert!(archive.ratings("OL1W", Saved).await.unwrap().is_none());
        assert!(archive.ratings("OL2W", Saved).await.unwrap().is_some());
        let editions = archive.editions("OL1W", 0, Saved).await.unwrap();
        assert_eq!(editions.items.len(), 0);
        let works = archive.author_works("OL1A", 0, Saved).await.unwrap();
        assert_eq!(works.items.len(), 0);
    }
    let text = metrics().render(&db);
    for (result, count) in [("miss", 9), ("negative", 7), ("hit", 1), ("invalid", 1)] {
        let sample = format!(
            r#"melodico_cache_lookups_total{{cache="metadata",result="{result}"}} {count}"#
        );
        assert!(
            text.lines().any(|line| line == sample),
            "missing {sample} in {text}"
        );
    }
}

async fn author_responses(server: &MockServer, client: &OpenLibrary) {
    for (term, value) in [
        ("empty", json!({"numFound":0})),
        ("unusable", json!({"numFound":1,"docs":[{}]})),
        (
            "wrong-kind",
            json!({"numFound":1,"docs":[{"key":"OL1W","title":"A"}]}),
        ),
        ("invalid", json!({"docs":[{}]})),
    ] {
        Mock::given(path("/search/authors.json"))
            .and(query_param("q", term))
            .respond_with(ResponseTemplate::new(200).set_body_json(value))
            .expect(1)
            .mount(server)
            .await;
        for _ in 0..2 {
            let response = client.search_authors(term, 1).await;
            if term == "invalid" {
                assert!(response.is_err());
            } else {
                assert_eq!(response.unwrap().items.len(), 0);
            }
        }
    }
}
