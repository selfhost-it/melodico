use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Request},
};
use serde_json::Value;
use tower::ServiceExt;

use crate::common::{Launch, TestApp};

pub const STREAM: &str = "/api/audiobooks/1/files/1/stream";

pub async fn start() -> (TestApp, Router, String) {
    let app = TestApp::in_process(Launch {
        audiobooks: true,
        ..Launch::default()
    })
    .await;
    let (user, _) = app.user("ada", "user").await;
    let cookie = app.cookie(user, None, None).await;
    sqlx::raw_sql(r#"
        UPDATE users SET lib_music=0;
        INSERT INTO audiobooks(id,folder_path,title,authors,narrators,kind,duration_ms,format_summary) VALUES
        (1,'Northern Tales 2','The Lighthouse','["Ada North"]','["Mia Vale"]','m4b',24000,'AAC'),
        (2,'Northern Tales 01 - Crossing [read by Mia Vale]','Crossing','["Ada North"]','["Mia Vale"]','files',6000,'MP3');
        INSERT INTO audiobook_files(id,book_id,path,ord,duration_ms,fingerprint) VALUES
        (1,1,'Northern Tales 2/The Lighthouse.m4b',0,24000,'a'),
        (2,2,'Northern Tales 01 - Crossing [read by Mia Vale]/00.mp3',0,2000,'b'),
        (3,2,'Northern Tales 01 - Crossing [read by Mia Vale]/01.mp3',1,2000,'c'),
        (4,2,'Northern Tales 01 - Crossing [read by Mia Vale]/02.mp3',2,2000,'d');
        WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<23)
        INSERT INTO audiobook_chapters(book_id,idx,title,start_ms,end_ms,file_id,file_offset_ms)
        SELECT 1,i,'Chapter '||(i+1),i*1000,(i+1)*1000,1,i*1000 FROM n;
        INSERT INTO audiobook_chapters(book_id,idx,title,start_ms,end_ms,file_id,file_offset_ms)
        VALUES(2,0,'Prologue',0,2000,2,0),(2,1,'First Crossing',2000,4000,3,0),(2,2,'Second Crossing',4000,6000,4,0);
    "#).execute(app.db.write()).await.unwrap();
    let router = melodico_server::app(app.state.clone());
    (app, router, cookie)
}

pub async fn media(app: &TestApp) {
    let root = app.state.audiobooks_dir.as_ref().unwrap();
    synthlib::audiobooks::build(root).unwrap();
    let image = root.join("Northern Tales 2/cover.jpg");
    synthlib::image::write("#1199cc", &image).unwrap();
    let hash = melodico_scanner::covers::hash_file(&image).unwrap();
    sqlx::query("UPDATE audiobooks SET cover_source='folder',cover_ref='Northern Tales 2/cover.jpg',cover_hash=? WHERE id=1")
        .bind(hash).execute(app.db.write()).await.unwrap();
}

pub async fn send(router: &Router, req: Request<Body>, status: u16) -> (HeaderMap, Vec<u8>) {
    let res = router.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), status);
    let (parts, body) = res.into_parts();
    (
        parts.headers,
        to_bytes(body, 1 << 20).await.unwrap().to_vec(),
    )
}

pub async fn api(
    router: &Router,
    cookie: &str,
    method: &str,
    url: &str,
    body: Value,
    status: u16,
) -> Value {
    let req = Request::builder()
        .method(method)
        .uri(url)
        .header("cookie", cookie)
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let (_, bytes) = send(router, req, status).await;
    if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    }
}

pub async fn get(router: &Router, cookie: &str, url: &str) -> Value {
    api(router, cookie, "GET", url, Value::Null, 200).await
}

pub async fn save(router: &Router, cookie: &str, id: i64, ms: i64) -> Value {
    api(
        router,
        cookie,
        "PUT",
        &format!("/api/audiobooks/{id}/progress"),
        serde_json::json!({"position_ms":ms}),
        200,
    )
    .await
}
