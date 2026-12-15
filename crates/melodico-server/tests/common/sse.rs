//! The event stream (`GET /api/events`) for the tests: open it, read its events.

use std::time::Duration;

use super::TestApp;

/// Opens the event stream with the cookies of `client`.
pub async fn open(app: &TestApp, client: &reqwest::Client) -> reqwest::Response {
    let response = client.get(app.url("/api/events")).send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    assert_eq!(response.headers()["x-accel-buffering"], "no");
    response
}

/// The events of `stream` as (name, data), up to the first one named `last`.
pub async fn read_until(stream: &mut reqwest::Response, last: &str) -> Vec<(String, String)> {
    let mut text = String::new();
    loop {
        let complete = text
            .rsplit_once("\n\n")
            .map_or("", |(complete, _)| complete);
        let events: Vec<(String, String)> = complete
            .split("\n\n")
            .filter_map(|block| {
                let field = |name: &str| {
                    block
                        .lines()
                        .find_map(|line| line.strip_prefix(name))
                        .map(|value| value.trim().to_owned())
                };
                Some((field("event:")?, field("data:").unwrap_or_default()))
            })
            .collect();
        if events.iter().any(|(name, _)| name == last) {
            return events;
        }
        let chunk = tokio::time::timeout(Duration::from_secs(5), stream.chunk())
            .await
            .expect("an event in time")
            .unwrap()
            .expect("the stream goes on");
        text.push_str(std::str::from_utf8(&chunk).unwrap());
    }
}

pub fn names(events: &[(String, String)]) -> Vec<&str> {
    events.iter().map(|(name, _)| name.as_str()).collect()
}
