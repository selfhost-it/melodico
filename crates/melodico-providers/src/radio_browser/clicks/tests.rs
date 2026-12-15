use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::Path;
use axum::routing::get;
use tokio::net::TcpListener;
use url::Url;

use super::{Clicks, EVERY};

#[test]
fn a_click_counts_once_an_hour_for_each_user_and_station() {
    let clicks = Clicks::new(None);
    let start = Instant::now();
    assert!(clicks.due(1, "a", start));
    assert!(!clicks.due(1, "a", start + Duration::from_mins(59)));
    assert!(clicks.due(1, "b", start));
    assert!(clicks.due(2, "a", start));
    assert!(clicks.due(1, "a", start + EVERY));
    // The clicks of an hour ago are forgotten.
    assert_eq!(clicks.last.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn clicks_reach_radio_browser_in_the_background() {
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    let app = Router::new().route(
        "/json/url/{uuid}",
        get(move |Path(_uuid): Path<String>| {
            counter.fetch_add(1, Ordering::SeqCst);
            async { "{}" }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let clicks = Clicks::new(Some(vec![url]));
    clicks.count(1, "960e57c5-0601-11e8-ae97-52543be04c81");
    clicks.count(1, "960e57c5-0601-11e8-ae97-52543be04c81");
    // Not a uuid: no request.
    clicks.count(1, "../json/stations");
    for _ in 0..100 {
        if hits.load(Ordering::SeqCst) > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}
