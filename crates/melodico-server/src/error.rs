//! Errors as JSON: `{ "error": { "code": "...", "message": "..." } }`. The UI keys on `code`, so
//! codes never change; `message` is for people and may. Some codes add `details`, as
//! `invalid_rules` its problems.

use std::any::Any;

use axum::Json;
use axum::body::Body;
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

/// The longest error body kept as the message of a converted error.
const MESSAGE_LIMIT: usize = 4096;

/// An error response of the API.
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    /// More for the UI, as `details` beside `code`.
    pub details: Option<Value>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        ApiError {
            status,
            code,
            message: message.into(),
            details: None,
        }
    }

    /// The error with `details`.
    #[must_use]
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    /// A 500: the cause goes to the logs, not to the client.
    pub fn internal(cause: impl std::fmt::Display) -> Self {
        tracing::error!(error = %cause, "request failed");
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Internal Server Error",
        )
    }

    fn body(&self) -> Value {
        let mut body = json!({ "error": { "code": self.code, "message": self.message } });
        if let Some(details) = &self.details {
            body["error"]["details"] = details.clone();
        }
        body
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self.body())).into_response()
    }
}

/// The stable code of an error status that no handler chose.
pub fn code_of(status: StatusCode) -> &'static str {
    match status {
        StatusCode::NOT_FOUND => "not_found",
        StatusCode::METHOD_NOT_ALLOWED => "method_not_allowed",
        StatusCode::REQUEST_TIMEOUT | StatusCode::GATEWAY_TIMEOUT => "timeout",
        StatusCode::PAYLOAD_TOO_LARGE => "payload_too_large",
        StatusCode::UNSUPPORTED_MEDIA_TYPE => "unsupported_media_type",
        StatusCode::UNPROCESSABLE_ENTITY => "invalid_request",
        s if s.is_client_error() => "bad_request",
        _ => "internal",
    }
}

/// Middleware: rewrites an error response that is not JSON (a 404 of the router, a 413 of the
/// body limit, an extractor rejection…) in the JSON shape, keeping its status and headers. The XML
/// answers of the API of the apps (`crate::subsonic`) stay as they are.
pub async fn json_errors(response: Response) -> Response {
    let status = response.status();
    let chosen = response.headers().get(CONTENT_TYPE).is_some_and(|kind| {
        kind.as_bytes().starts_with(b"application/json")
            || kind == crate::subsonic::response::XML_CONTENT_TYPE
    });
    if !(status.is_client_error() || status.is_server_error()) || chosen {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let text = axum::body::to_bytes(body, MESSAGE_LIMIT)
        .await
        .ok()
        .and_then(|bytes| String::from_utf8(bytes.to_vec()).ok())
        .filter(|text| !text.trim().is_empty());
    let reason = status.canonical_reason().unwrap_or("Error").to_owned();
    let message = match text {
        // The text of a server error may hold internals: it goes to the logs, not to the client.
        Some(text) if status.is_server_error() => {
            tracing::error!(status = status.as_u16(), body = text, "server error");
            reason
        }
        Some(text) => text,
        None => reason,
    };
    let error = ApiError::new(status, code_of(status), message);
    parts.headers.remove(CONTENT_LENGTH);
    parts
        .headers
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    Response::from_parts(parts, Body::from(error.body().to_string()))
}

#[derive(Clone, Copy)]
pub(crate) struct Panicked;

/// The response to a panic in a handler; the panic hook of the logs has recorded it.
pub fn panic_response(_panic: Box<dyn Any + Send>) -> Response {
    let mut response = ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        "Internal Server Error",
    )
    .into_response();
    response.extensions_mut().insert(Panicked);
    response
}
