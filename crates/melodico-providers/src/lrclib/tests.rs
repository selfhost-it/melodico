use super::*;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn client(server: &MockServer) -> Lrclib {
    Lrclib::at(format!("{}/api/get", server.uri()).parse().unwrap()).unwrap()
}

#[tokio::test]
async fn encoded_query_identifies_client() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/get"))
        .and(query_param("artist_name", "A & B"))
        .and(query_param("track_name", "Café + /"))
        .and(query_param("album_name", "One"))
        .and(query_param("duration", "42"))
        .and(header(
            "user-agent",
            concat!(
                "melodico/",
                env!("CARGO_PKG_VERSION"),
                " (https://melodico.app)"
            ),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "instrumental": false, "syncedLyrics": "[00:02]test"
        })))
        .expect(1)
        .mount(&server)
        .await;
    let item = client(&server)
        .lookup("A & B", "Café + /", Some("One"), 42)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(item.synced_lyrics.as_deref(), Some("[00:02]test"));
}

#[tokio::test]
async fn backoff_applies_to_other_tracks() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "90"))
        .expect(1)
        .mount(&server)
        .await;
    let api = client(&server);
    for title in ["first", "second"] {
        assert!(api.lookup("test", title, None, 1).await.is_err());
    }
}

#[tokio::test]
async fn redirects_oversize_and_invalid_json_are_not_misses() {
    let server = MockServer::start().await;
    for response in [
        ResponseTemplate::new(302).insert_header("Location", "/elsewhere"),
        ResponseTemplate::new(200).set_body_bytes(vec![b' '; MAX_BYTES + 1]),
        ResponseTemplate::new(200).set_body_string("{}"),
    ] {
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(response)
            .expect(1)
            .mount(&server)
            .await;
        assert!(client(&server).lookup("A", "B", None, 1).await.is_err());
    }
}

#[tokio::test]
async fn service_unavailable_with_http_date_defers_the_whole_client() {
    let server = MockServer::start().await;
    let date = httpdate::fmt_http_date(SystemTime::now() + Duration::from_secs(90));
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503).insert_header("Retry-After", date.as_str()))
        .expect(1)
        .mount(&server)
        .await;
    let api = client(&server);
    for title in ["first", "second"] {
        let Err(Unavailable::Retry(until)) = api.lookup("test", title, None, 1).await else {
            panic!("expected Retry-After");
        };
        assert_eq!(api.ready_at().await, until);
        assert!(until > Instant::now() + Duration::from_secs(60));
    }
}
