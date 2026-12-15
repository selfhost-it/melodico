//! A fake radio-browser and a run of the job `radio_catalog` against it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::routing::get;
use melodico_core::db::Db;
use melodico_core::events::Events;
use melodico_core::jobs::{Jobs, Trigger};
use melodico_providers::radio_browser::catalog::job_from;
use tokio::net::TcpListener;
use url::Url;

/// What the fake server answers to `/json/stations` for an offset and a limit: a status and a body.
pub type Pages = Arc<dyn Fn(usize, usize) -> (StatusCode, String) + Send + Sync>;

/// A fake radio-browser serving `pages`. Every request must ask for working stations only.
pub async fn fake_radio_browser(pages: Pages) -> Url {
    let app = Router::new().route(
        "/json/stations",
        get(move |Query(query): Query<HashMap<String, String>>| {
            let pages = pages.clone();
            async move {
                assert_eq!(query["hidebroken"], "true");
                let offset = query["offset"].parse().unwrap();
                let limit = query["limit"].parse().unwrap();
                pages(offset, limit)
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

/// Runs the job `radio_catalog` against `server` and waits for its end: its state and error.
pub async fn run_job(
    db: &Db,
    data_dir: &Path,
    server: Url,
    page_size: usize,
) -> (String, Option<String>) {
    let work = job_from(db.clone(), data_dir, Some(vec![server]), page_size);
    let jobs = Jobs::new(db.clone(), Events::default(), [("radio_catalog", work)])
        .await
        .unwrap();
    let id = jobs
        .start("radio_catalog", Trigger::Schedule)
        .await
        .unwrap();
    loop {
        let (state, error): (String, Option<String>) =
            sqlx::query_as("SELECT state, error FROM jobs WHERE id = ?")
                .bind(id)
                .fetch_one(db.read())
                .await
                .unwrap();
        if state != "running" {
            return (state, error);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The uuids of the catalog, sorted.
pub async fn catalog(db: &Db) -> Vec<String> {
    sqlx::query_scalar("SELECT uuid FROM radio_stations ORDER BY uuid")
        .fetch_all(db.read())
        .await
        .unwrap()
}
