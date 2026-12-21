use super::*;
use melodico_core::db::testing::temp_db;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header, method, path, query_param},
};

const CONTACT: &str = "https://example.org/contact";

#[test]
fn identification() {
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        user_agent(None),
        format!("melodico/{version} (+{PROJECT_URL})")
    );
    assert_eq!(
        user_agent(Some(CONTACT)),
        format!("melodico/{version} ({CONTACT})")
    );
}

async fn client(server: &MockServer, contact: Option<&str>) -> (impl Sized, OpenLibrary) {
    let (dir, db) = temp_db().await;
    let base = Some(Url::parse(&server.uri()).unwrap());
    (
        dir,
        OpenLibrary::new(
            db,
            &config::OpenLibrary {
                api_url: base.clone(),
                covers_url: base,
                contact: contact.map(str::to_owned),
            },
        )
        .unwrap(),
    )
}

#[tokio::test]
async fn limits_and_identifies_clones() {
    for (contact, count) in [(None, 2), (Some(CONTACT), 4)] {
        let server = MockServer::start().await;
        let (_dir, c) = client(&server, contact).await;
        Mock::given(header("User-Agent", user_agent(contact).as_str()))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .expect(count)
            .mount(&server)
            .await;
        let start = std::time::Instant::now();
        for _ in 0..count {
            c.clone().get_json("work", &[]).await.unwrap();
        }
        assert!(start.elapsed() >= Duration::from_secs(1));
    }
}

#[tokio::test]
async fn retries_only_transient_failures() {
    for (status, retries, after) in [(503, 2, ""), (429, 1, "1"), (429, 3, ""), (429, 1, "60")] {
        let server = MockServer::start().await;
        let (_dir, c) = client(&server, Some(CONTACT)).await;
        let mut response = ResponseTemplate::new(status);
        if !after.is_empty() {
            response = response.insert_header("Retry-After", after);
        }
        Mock::given(method("GET"))
            .respond_with(response)
            .up_to_n_times(retries)
            .expect(retries)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
            .mount(&server)
            .await;
        let start = std::time::Instant::now();
        let result = c.get_json("test", &[]).await;
        if after == "60" || retries == 3 {
            assert!(matches!(result, Err(Error::Busy)));
        } else {
            result.unwrap();
        }
        if after == "60" {
            assert!(start.elapsed() < Duration::from_secs(1));
        } else {
            assert!(start.elapsed() >= Duration::from_secs(if retries == 1 { 1 } else { 3 }));
        }
    }
}

#[tokio::test]
async fn timeout_is_final() {
    let server = MockServer::start().await;
    let (_dir, c) = client(&server, None).await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(20)))
        .expect(1)
        .mount(&server)
        .await;
    let start = std::time::Instant::now();
    assert!(matches!(
        c.get_json("test", &[]).await,
        Err(Error::Unreachable(_))
    ));
    assert!(start.elapsed() >= Duration::from_secs(15));
}

#[tokio::test]
async fn caches_search_but_checks_switch_first() {
    let server = MockServer::start().await;
    let (_dir, c) = client(&server, Some(CONTACT)).await;
    Mock::given(path("/search.json"))
        .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
        .expect(1)
        .mount(&server)
        .await;
    let search = || c.get_json("search.json", &[("q", "words")]);
    let (a, b) = tokio::join!(search(), search());
    a.unwrap();
    b.unwrap();
    search().await.unwrap();
    for value in ["false", "42"] {
        sqlx::query("INSERT OR REPLACE INTO settings (key,value) VALUES (?,?)")
            .bind(ENABLED_KEY)
            .bind(value)
            .execute(c.db.write())
            .await
            .unwrap();
        for text in ["words", "more"] {
            assert!(matches!(
                c.get_json("search.json", &[("q", text)]).await,
                Err(Error::Disabled)
            ));
        }
    }
}

#[tokio::test]
async fn a_slow_search_does_not_block_other_words() {
    let server = MockServer::start().await;
    let (_dir, c) = client(&server, Some(CONTACT)).await;
    let started = Arc::new(tokio::sync::Notify::new());
    let signal = started.clone();
    Mock::given(query_param("q", "slow"))
        .respond_with(move |_: &wiremock::Request| {
            signal.notify_one();
            ResponseTemplate::new(200).set_delay(Duration::from_secs(30))
        })
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(query_param("q", "fast"))
        .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
        .expect(1)
        .mount(&server)
        .await;

    // Start the second request only after the server has seen the first.
    let fast = async {
        started.notified().await;
        c.get_json("search.json", &[("q", "fast")]).await.unwrap();
    };
    tokio::select! {
        () = fast => {}
        _ = c.get_json("search.json", &[("q", "slow")]) => panic!("slow search finished first"),
    }
}

#[tokio::test]
async fn statuses_redirects_and_size_limit() {
    let server = MockServer::start().await;
    let (_dir, c) = client(&server, Some(CONTACT)).await;
    for (p, r) in [
        (
            "/isbn",
            ResponseTemplate::new(302).insert_header("Location", "/books/OL1M.json"),
        ),
        (
            "/books/OL1M.json",
            ResponseTemplate::new(200).set_body_string("{}"),
        ),
        ("/bad", ResponseTemplate::new(200).set_body_string("<html>")),
    ] {
        Mock::given(path(p)).respond_with(r).mount(&server).await;
    }
    Mock::given(path("/large"))
        .and(query_param("default", "false"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0; 10 * 1024 * 1024 + 1]))
        .mount(&server)
        .await;
    assert_eq!(
        c.get_json("isbn", &[]).await.unwrap().path,
        "/books/OL1M.json"
    );
    assert!(matches!(
        c.get_json("bad", &[]).await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        c.get_json("absent", &[]).await,
        Err(Error::NotFound)
    ));
    assert!(c.get_image("absent").await.unwrap().is_none());
    assert!(matches!(c.get_image("large").await, Err(Error::Invalid(_))));
}
