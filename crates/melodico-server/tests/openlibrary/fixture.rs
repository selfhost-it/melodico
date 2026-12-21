use crate::common::TestApp;
use reqwest::Client;
use serde_json::Value;
use wiremock::MockServer;

pub async fn start(server: &MockServer) -> (TestApp, Client) {
    let app = TestApp::start_openlibrary(server.uri().parse().unwrap()).await;
    let (_, admin) = app.user("ada", "admin").await;
    sqlx::raw_sql(r#"INSERT INTO audiobooks(folder_path,title,authors,year,kind,duration_ms,file_values) VALUES
        ('a','The Lighthouse','["Ada North"]',1999,'m4b',24000,'{"authors":["Ada North"],"year":1999}'),
        ('b','Crossing','[]',NULL,'files',6000,'{"authors":[]}');"#)
        .execute(app.db.write()).await.unwrap();
    (app, admin)
}

pub async fn post(
    app: &TestApp,
    client: &Client,
    route: &str,
    id: i64,
    body: Value,
    status: u16,
) -> Value {
    let response = client
        .post(app.url(&format!("/api/audiobooks/{id}/openlibrary/{route}")))
        .header("sec-fetch-site", "same-origin")
        .json(&body)
        .send()
        .await
        .unwrap();
    let code = response.status();
    let body = response.json().await.unwrap();
    assert_eq!(code, status, "{body}");
    body
}

pub fn jpeg() -> Vec<u8> {
    let image = image::RgbImage::from_pixel(100, 100, image::Rgb([200, 40, 40]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Jpeg)
        .unwrap();
    bytes.into_inner()
}
#[allow(dead_code)]
pub fn recorded(name: &str) -> wiremock::ResponseTemplate {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../melodico-providers/tests/fixtures/openlibrary");
    wiremock::ResponseTemplate::new(200)
        .set_body_string(std::fs::read_to_string(dir.join(format!("{name}.json"))).unwrap())
}
