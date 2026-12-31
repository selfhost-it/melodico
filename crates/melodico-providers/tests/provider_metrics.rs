//! A process of its own for exact counter and cancellation assertions.
use melodico_core::{db::testing::temp_db, metrics::metrics};
use melodico_providers::{deezer::Deezer, lrclib::Lrclib, radio_browser::RadioBrowser};
use serde_json::json;
use url::Url;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::method};

async fn server(response: ResponseTemplate) -> (MockServer, Url) {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(response)
        .expect(1)
        .mount(&mock)
        .await;
    let url = Url::parse(&mock.uri()).unwrap();
    (mock, url)
}

#[tokio::test]
async fn retries_and_application_errors_never_expose_requests() {
    let (_dir, db) = temp_db().await;
    let (_bad, bad) = server(ResponseTemplate::new(502)).await;
    let (_good, good) = server(ResponseTemplate::new(200).set_body_string("[]")).await;
    let radio = RadioBrowser::new(vec![bad, good]).unwrap();
    radio
        .get("json/stations", &[("key", "private-query")])
        .await
        .unwrap();

    for body in [
        r#"{"ok":true}"#,
        r#"{"ok":"true"}"#,
        r#"{"ok":false}"#,
        r#"{"ok":"false"}"#,
        r#"{"ok":"TRUE"}"#,
        r#"{"ok":" false "}"#,
        "private-invalid",
        "{}",
    ] {
        let (_mock, url) = server(ResponseTemplate::new(200).set_body_string(body)).await;
        let client = RadioBrowser::new(vec![url]).unwrap();
        let reply = client.get("json/url/private-station", &[]).await.unwrap();
        assert_eq!(reply, body.as_bytes());
    }

    let (_busy, busy) = server(ResponseTemplate::new(429)).await;
    let lyrics = Lrclib::at(busy).unwrap();
    for _ in 0..2 {
        assert!(
            lyrics
                .lookup("private-artist", "private-title", None, 1)
                .await
                .is_err()
        );
    }
    let (_error, error) = server(ResponseTemplate::new(200).set_body_json(json!({
        "error":{"code":800, "message":"private-message"}
    })))
    .await;
    let deezer = Deezer::new(db.clone(), error).unwrap();
    assert!(deezer.album(10).await.is_err());
    let (_invalid, invalid) =
        server(ResponseTemplate::new(200).set_body_string("private-invalid")).await;
    assert!(
        Lrclib::at(invalid)
            .unwrap()
            .lookup("a", "b", None, 1)
            .await
            .is_err()
    );

    let text = metrics().render(&db);
    for line in [
        r#"provider_attempts_total{service="radio_browser",result="server_error"} 1"#,
        r#"provider_attempts_total{service="radio_browser",result="ok"} 3"#,
        r#"provider_attempts_total{service="radio_browser",result="other"} 2"#,
        r#"provider_attempts_total{service="radio_browser",result="invalid"} 4"#,
        r#"provider_operations_total{service="radio_browser",operation="click",result="ok"} 2"#,
        r#"provider_operations_total{service="radio_browser",operation="click",result="other"} 2"#,
        r#"provider_operations_total{service="radio_browser",operation="click",result="invalid"} 4"#,
        r#"provider_request_seconds_count{service="radio_browser",operation="catalog"} 2"#,
        r#"provider_operations_total{service="radio_browser",operation="catalog",result="ok"} 1"#,
        r#"provider_retries_total{service="radio_browser",reason="server"} 1"#,
        r#"provider_attempts_total{service="lrclib",result="rate_limit"} 1"#,
        r#"provider_operations_total{service="lrclib",operation="search",result="invalid"} 1"#,
        r#"provider_operations_total{service="deezer",operation="import",result="empty"} 1"#,
    ] {
        assert!(
            text.lines().any(|l| l == format!("melodico_{line}")),
            "missing {line} in {text}"
        );
    }
    assert_eq!(
        text.matches(r#"provider_operations_total{service="radio_browser""#)
            .count(),
        4
    );
    assert!(!text.contains("private-") && !text.contains("127.0.0.1"));
}

#[tokio::test]
async fn dropped_during_backoff_counts_no_second_attempt() {
    use melodico_core::metrics::providers::{Call, Operation, Outcome};
    let (_dir, db) = temp_db().await;
    let mut call = Call::new(Operation::BookImport);
    call.start();
    call.end(Outcome::RateLimit);
    call.backoff();
    drop(call);

    let text = metrics().render(&db);
    assert!(text.contains(r#"provider_operations_total{service="openlibrary",operation="import",result="cancelled"} 1"#));
    assert!(
        text.contains(r#"provider_attempts_total{service="openlibrary",result="rate_limit"} 1"#)
    );
    assert!(!text.contains(r#"provider_retries_total{service="openlibrary""#));
}
