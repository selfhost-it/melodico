//! Run with --ignored --nocapture. Set `TRACK_COUNT_LISTS=1` to measure the
//! equivalent one-item lists on a build without the dedicated endpoint.
use std::time::Instant;

use super::common::TestApp;
use futures_util::future::join_all;
use reqwest::Client;
use serde_json::Value;

const ROLES: [&str; 3] = ["admin", "user", "listener"];
const SCOPES: [&str; 3] = [
    "",
    "&quality=lossless",
    "&quality=lossless&genre=1&year_from=1990&year_to=1999",
];

async fn get(client: &Client, url: String) -> (Value, usize) {
    let reply = client.get(url).send().await.unwrap();
    assert_eq!(reply.status(), 200);
    let bytes = reply.bytes().await.unwrap();
    (serde_json::from_slice(&bytes).unwrap(), bytes.len())
}

async fn measure(client: &Client, urls: &[String], name: &str) -> Vec<Value> {
    let mut samples = Vec::new();
    let mut reference = Vec::new();
    let mut size = 0;
    for run in 0..6 {
        let start = Instant::now();
        let results = join_all(urls.iter().map(|url| get(client, url.clone()))).await;
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        if run == 0 {
            size = results.iter().map(|(_, size)| size).sum::<usize>();
            reference = results.into_iter().map(|(item, _)| item).collect();
        } else {
            for ((item, _), expected) in results.iter().zip(&reference) {
                assert_eq!(item, expected);
            }
            samples.push(format!("{elapsed:.2}"));
        }
    }
    let totals: Vec<_> = reference
        .iter()
        .map(|item| item["total"].as_i64().unwrap())
        .collect();
    println!(
        "{name}: {size} bytes, totals {totals:?}, ms {}",
        samples.join(" ")
    );
    reference
}

#[tokio::test]
#[ignore = "timing on a synthetic 100k library"]
async fn time_track_counts() {
    let app = TestApp::start().await;
    let mut clients = Vec::new();
    for role in ROLES {
        clients.push(app.user(&format!("counts-{role}"), role).await.1);
    }
    sqlx::raw_sql(include_str!("../fixtures/track_counts/library.sql"))
        .execute(app.db.write())
        .await
        .unwrap();
    let version: String = sqlx::query_scalar("SELECT sqlite_version()")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    let lists = std::env::var_os("TRACK_COUNT_LISTS").is_some();
    let path = if lists {
        "/api/tracks?limit=1&"
    } else {
        "/api/tracks/count?"
    };
    println!("SQLite {version}, {path}");
    for (role, client) in ROLES.into_iter().zip(&clients) {
        let mut filters = vec!["unplayed=true", "disabled=true"];
        if role != "listener" {
            filters.extend(["favorites=true", "min_rating=1"]);
        }
        for scope in SCOPES {
            let urls: Vec<_> = filters
                .iter()
                .map(|status| app.url(&format!("{path}{status}{scope}")))
                .collect();
            let results = measure(client, &urls, &format!("{role} {scope}")).await;
            for (status, item) in filters.iter().zip(results) {
                let (page, _) = get(
                    client,
                    app.url(&format!("/api/tracks?limit=1&{status}{scope}")),
                )
                .await;
                assert_eq!(page["total"], item["total"]);
            }
        }
    }
    for scope in ["", "&quality=lossless", "&genre=1", "&genre=21"] {
        if scope == "&genre=21" {
            sqlx::raw_sql(include_str!("../fixtures/track_counts/common-genre.sql"))
                .execute(app.db.write())
                .await
                .unwrap();
        }
        let url = app.url(&format!("/api/tracks?limit=500{scope}"));
        let first = measure(
            &clients[1],
            std::slice::from_ref(&url),
            &format!("first{scope}"),
        )
        .await;
        let cursor = first[0]["next"].as_str().unwrap();
        let next = measure(
            &clients[1],
            &[format!("{url}&cursor={cursor}")],
            &format!("second{scope}"),
        )
        .await;
        assert_eq!(first[0]["total"], next[0]["total"]);
        assert_ne!(first[0]["items"][0]["id"], next[0]["items"][0]["id"]);
    }
    app.stop().await;
}
