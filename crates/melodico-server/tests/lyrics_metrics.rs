//! A separate process keeps the exact lookup totals independent of other lyrics tests.
mod common;
#[path = "lyrics/helpers.rs"]
mod helpers;

use helpers::{configure, expect_one, request, setup};
use melodico_core::metrics::metrics;
use serde_json::json;
use wiremock::{MockServer, ResponseTemplate};

#[tokio::test]
async fn two_concurrent_posts_share_one_fetch_but_make_three_cache_checks() {
    let server = MockServer::start().await;
    let (app, _, client) = setup(&server, None).await;
    configure(&app, "automatic", "data").await;
    expect_one(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "instrumental":false, "plainLyrics":"Synthetic test"
        })),
    )
    .await;
    let (a, b) = tokio::join!(
        request(&app, &client, "play"),
        request(&app, &client, "play")
    );
    assert_eq!(a, b);
    assert_eq!(a["source"], "lrclib");
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
    let text = metrics().render(&app.db);
    let mut samples: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with(r#"melodico_cache_lookups_total{cache="lyrics","#))
        .collect();
    samples.sort_unstable();
    assert_eq!(
        samples,
        [
            r#"melodico_cache_lookups_total{cache="lyrics",result="hit"} 1"#,
            r#"melodico_cache_lookups_total{cache="lyrics",result="miss"} 2"#,
        ]
    );
    app.stop().await;
}
