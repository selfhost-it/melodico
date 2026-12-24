//! Same-origin requests with the cookies of the chosen client.

use reqwest::{Client, Method, RequestBuilder, Response, StatusCode};
use serde_json::Value;

use super::TestApp;

/// Start a request without changing the client's default headers. Uploads supply their own body.
pub fn same_origin(app: &TestApp, client: &Client, method: Method, path: &str) -> RequestBuilder {
    client
        .request(method, app.url(path))
        .header("sec-fetch-site", "same-origin")
}

/// Send an optional JSON body and leave the response intact for the caller.
pub async fn send(
    app: &TestApp,
    client: &Client,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> Response {
    let mut request = same_origin(app, client, method, path);
    if let Some(body) = body {
        request = request.json(&body);
    }
    request.send().await.unwrap()
}

/// A 204 has no body. Every other status, including an error, must carry valid JSON.
pub async fn send_json(
    app: &TestApp,
    client: &Client,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let response = send(app, client, method, path, body).await;
    let status = response.status();
    let value = if status == StatusCode::NO_CONTENT {
        assert!(response.bytes().await.unwrap().is_empty());
        Value::Null
    } else {
        response
            .json()
            .await
            .unwrap_or_else(|error| panic!("expected JSON for {path} ({status}): {error}"))
    };
    (status.as_u16(), value)
}
