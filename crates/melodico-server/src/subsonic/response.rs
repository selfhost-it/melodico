//! The answers of the Subsonic API: the envelope `subsonic-response` of Subsonic 1.16.1 and
//! `OpenSubsonic`, in XML (the default) or JSON, and the error codes. See docs/subsonic.md.

mod search;

pub(super) use search::Search;

use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, RETRY_AFTER};
use axum::response::{IntoResponse, Response};
use melodico_core::metrics::SubsonicResult;
use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use serde_json::{Map, Value, json};

/// The version of the Subsonic API that melodico implements.
pub const VERSION: &str = "1.16.1";
/// The name of the server in every answer.
const SERVER_TYPE: &str = "melodico";
const NAMESPACE: &str = "http://subsonic.org/restapi";
pub const XML_CONTENT_TYPE: &str = "text/xml; charset=utf-8";

/// The format of the answers: the parameter `f`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Xml,
    Json,
}

impl Format {
    /// The format that `f` names: JSON for `json`, else XML, the default.
    pub fn parse(f: Option<&str>) -> Format {
        if f == Some("json") {
            Format::Json
        } else {
            Format::Xml
        }
    }
}

/// The error codes of Subsonic and `OpenSubsonic`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    Generic = 0,
    MissingParameter = 10,
    ClientMustUpgrade = 20,
    ServerMustUpgrade = 30,
    WrongCredentials = 40,
    TokenNotSupported = 41,
    MechanismNotSupported = 42,
    ConflictingMechanisms = 43,
    InvalidApiKey = 44,
    NotAuthorized = 50,
    NotFound = 70,
}

/// The error of a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub(super) outcome: SubsonicResult,
    pub code: Code,
    pub message: String,
    /// Too many failed sign-ins from the address: the answer is a 429 with `Retry-After`.
    pub retry_after: Option<Duration>,
}

impl Error {
    pub fn new(code: Code, message: impl Into<String>) -> Error {
        let outcome = match code {
            Code::WrongCredentials
            | Code::TokenNotSupported
            | Code::MechanismNotSupported
            | Code::ConflictingMechanisms
            | Code::InvalidApiKey => SubsonicResult::Auth,
            Code::NotAuthorized => SubsonicResult::Forbidden,
            Code::NotFound => SubsonicResult::Missing,
            Code::Generic
            | Code::MissingParameter
            | Code::ClientMustUpgrade
            | Code::ServerMustUpgrade => SubsonicResult::Invalid,
        };
        Error {
            outcome,
            code,
            message: message.into(),
            retry_after: None,
        }
    }

    /// A required parameter that the request leaves out.
    pub fn missing(name: &str) -> Error {
        Error::new(
            Code::MissingParameter,
            format!("required parameter {name} is missing"),
        )
    }

    /// A failure of the server: the cause goes to the logs, not to the app.
    pub fn internal(cause: impl std::fmt::Display) -> Error {
        tracing::error!(error = %cause, "a request of an app failed");
        Self::internal_error()
    }

    pub(super) fn internal_error() -> Error {
        Error {
            outcome: SubsonicResult::Internal,
            ..Self::new(Code::Generic, "internal error")
        }
    }
}

impl From<melodico_core::library::Error> for Error {
    fn from(error: melodico_core::library::Error) -> Self {
        use melodico_core::library::Error as Library;
        match error {
            Library::NotFound => Error::new(Code::NotFound, "not found"),
            Library::Invalid(message) => Error::new(Code::Generic, message),
            Library::Internal(cause) => Error::internal(cause),
        }
    }
}

/// What a method answers: the elements inside `subsonic-response`, as JSON. In XML a scalar field is
/// an attribute, the field `value` the text of its element, an object a child element and an array
/// one child element for each item.
pub type Payload = Map<String, Value>;
/// The answer of a method.
pub type Reply = Result<Payload, Error>;

/// `value`, which must be a JSON object, as a payload.
pub fn payload(value: Value) -> Payload {
    match value {
        Value::Object(fields) => fields,
        _ => unreachable!("a payload is an object"),
    }
}

/// The object of `fields`, moved: `json!` copies the values it is given.
pub fn object<const N: usize>(fields: [(&str, Value); N]) -> Payload {
    fields
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

/// The HTTP response of `reply` in `format`. Errors are answered with 200 as Subsonic says, but too
/// many failed sign-ins with 429 and `Retry-After`, like the rest of melodico.
pub fn respond(reply: Reply, format: Format) -> Response {
    let retry = reply.as_ref().err().and_then(|error| error.retry_after);
    let mut response = encoded(render(reply, format), format);
    if let Some(retry) = retry {
        let seconds = (retry.as_secs() + u64::from(retry.subsec_nanos() > 0)).max(1);
        *response.status_mut() = StatusCode::TOO_MANY_REQUESTS;
        response
            .headers_mut()
            .insert(RETRY_AFTER, seconds.to_string().parse().expect("digits"));
    }
    response
}

fn encoded(body: String, format: Format) -> Response {
    let content_type = match format {
        Format::Xml => XML_CONTENT_TYPE,
        Format::Json => "application/json",
    };
    ([(CONTENT_TYPE, content_type)], body).into_response()
}

/// The body of `reply` in `format`.
pub fn render(reply: Reply, format: Format) -> String {
    let root = envelope(reply);
    match format {
        Format::Json => Value::from(object([("subsonic-response", root.into())])).to_string(),
        Format::Xml => xml(&root),
    }
}

/// The fields of `subsonic-response`.
fn envelope(reply: Reply) -> Payload {
    let mut root = payload(json!({
        "status": if reply.is_ok() { "ok" } else { "failed" },
        "version": VERSION,
        "type": SERVER_TYPE,
        "serverVersion": env!("CARGO_PKG_VERSION"),
        "openSubsonic": true,
    }));
    match reply {
        Ok(fields) => root.extend(fields),
        Err(error) => {
            let error = json!({ "code": error.code as u16, "message": error.message });
            root.insert("error".to_owned(), error);
        }
    }
    root
}

fn xml_writer() -> Writer<Vec<u8>> {
    let mut writer = Writer::new(Vec::new());
    put(
        &mut writer,
        Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)),
    );
    writer
}

fn xml(root: &Payload) -> String {
    let mut writer = xml_writer();
    element(&mut writer, "subsonic-response", root, Some(NAMESPACE));
    String::from_utf8(writer.into_inner()).expect("XML of UTF-8 text")
}

/// The elements whose scalar fields are child elements with text, as the schema of Subsonic has
/// them (`<biography>`, `<notes>`, `<largeImageUrl>`...).
const TEXT_FIELDS: [&str; 3] = ["artistInfo", "artistInfo2", "albumInfo"];
/// The order of the children of [`TEXT_FIELDS`] in the schema (a sequence): the fields of a payload
/// come by name.
const TEXT_FIELDS_ORDER: [&str; 8] = [
    "biography",
    "notes",
    "musicBrainzId",
    "lastFmUrl",
    "smallImageUrl",
    "mediumImageUrl",
    "largeImageUrl",
    "similarArtist",
];

/// `fields` as the element `name`, by the rules of [`Payload`]. Null fields are left out.
fn element(writer: &mut Writer<Vec<u8>>, name: &str, fields: &Payload, namespace: Option<&str>) {
    let mut start = BytesStart::new(name);
    if let Some(namespace) = namespace {
        start.push_attribute(("xmlns", namespace));
    }
    let mut text = None;
    let mut children = Vec::new();
    for (key, value) in fields {
        match value {
            Value::Null => {}
            Value::Object(_) => children.push((key, value)),
            Value::Array(items) => children.extend(items.iter().map(|item| (key, item))),
            scalar if TEXT_FIELDS.contains(&name) => children.push((key, scalar)),
            scalar if key == "value" => text = Some(scalar_text(scalar)),
            scalar => start.push_attribute((key.as_str(), scalar_text(scalar).as_str())),
        }
    }
    if TEXT_FIELDS.contains(&name) {
        let rank = |key: &str| TEXT_FIELDS_ORDER.iter().position(|field| *field == key);
        children.sort_by_key(|(key, _)| rank(key.as_str()).unwrap_or(usize::MAX));
    }
    if text.is_none() && children.is_empty() {
        put(writer, Event::Empty(start));
        return;
    }
    put(writer, Event::Start(start));
    if let Some(text) = text {
        put(writer, Event::Text(BytesText::new(&text)));
    }
    for (key, child) in children {
        match child {
            Value::Object(fields) => element(writer, key, fields, None),
            // Subsonic has no arrays of arrays.
            Value::Null | Value::Array(_) => {}
            scalar => {
                put(writer, Event::Start(BytesStart::new(key.as_str())));
                put(writer, Event::Text(BytesText::new(&scalar_text(scalar))));
                put(writer, Event::End(BytesEnd::new(key.as_str())));
            }
        }
    }
    put(writer, Event::End(BytesEnd::new(name)));
}

/// A string, a number or a boolean as text.
fn scalar_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn put(writer: &mut Writer<Vec<u8>>, event: Event<'_>) {
    writer.write_event(event).expect("writing to memory");
}

#[cfg(test)]
mod tests;
