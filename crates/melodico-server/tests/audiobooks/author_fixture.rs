use crate::common::{Launch, TestApp};
use serde_json::Value;

/// A listening server for author changes observed through the event stream.
pub async fn authors_app() -> (TestApp, reqwest::Client) {
    let app = TestApp::launch(Launch {
        audiobooks: true,
        ..Launch::default()
    })
    .await;
    let (_, admin) = app.user("editor", "admin").await;
    sqlx::query(
        r#"INSERT INTO audiobooks(folder_path,title,authors,kind,duration_ms)
        VALUES ('story','Story','["Ada North","Mia Vale"]','files',1000)"#,
    )
    .execute(app.db.write())
    .await
    .unwrap();
    (app, admin)
}

pub async fn author_event(stream: &mut reqwest::Response, id: i64) {
    let events = crate::common::sse::read_until(stream, "library.changed").await;
    let data = &events.last().unwrap().1;
    assert_eq!(
        serde_json::from_str::<Value>(data).unwrap(),
        serde_json::json!({"audiobook_authors":[id]})
    );
}
