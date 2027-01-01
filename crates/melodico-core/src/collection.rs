//! Offline validation of collection documents. Only compiled-in schemas are ever evaluated.
//! The caller owns file access and decides whether it is safe to replace a document.

mod decode;

use std::{fmt, sync::LazyLock};

use jsonschema::{
    Validator,
    error::{TypeKind, ValidationErrorKind},
};
use serde_json::Value;

pub const FILE_NAME: &str = "melodico.json";
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const ALBUM_VERSION: u64 = 2;

pub const AUDIOBOOK_VERSION: u64 = 1;

static AUDIOBOOK_V1: LazyLock<Validator> = LazyLock::new(|| {
    schema(include_str!(
        "../../../docs/collection/schemas/audiobook-v1.json"
    ))
});
static ALBUM_V1: LazyLock<Validator> = LazyLock::new(|| {
    schema(include_str!(
        "../../../docs/collection/schemas/album-v1.json"
    ))
});
static ALBUM_V2: LazyLock<Validator> = LazyLock::new(|| {
    schema(include_str!(
        "../../../docs/collection/schemas/album-v2.json"
    ))
});

fn schema(text: &str) -> Validator {
    let source: Value = serde_json::from_str(text).expect("bundled JSON Schema");
    jsonschema::options()
        .should_validate_formats(true)
        .build(&source)
        .expect("valid local schema")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    TooLarge,
    TooComplex,
    InvalidJson,
    UnsupportedVersion(u64),
    InvalidField {
        path: String,
        expected: String,
        found: Option<&'static str>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("document exceeds the size limit"),
            Self::TooComplex => f.write_str("document exceeds the nesting or value limit"),
            Self::InvalidJson => f.write_str("invalid JSON"),
            Self::UnsupportedVersion(version) => write!(f, "unsupported schema version {version}"),
            Self::InvalidField {
                path,
                expected,
                found,
            } => {
                write!(f, "expected {expected} at {path}")?;
                if let Some(kind) = found {
                    write!(f, ", found {kind}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Error {}

// Never include arbitrary document values, paths or unchecked property names in diagnostics.
fn safe_name(name: &str) -> &str {
    if !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        name
    } else {
        "?"
    }
}

fn invalid(path: &str, expected: &str) -> Error {
    Error::InvalidField {
        path: path.into(),
        expected: expected.into(),
        found: None,
    }
}

fn diagnostic(error: &jsonschema::ValidationError<'_>) -> Error {
    let mut path = error.instance_path().to_string();
    let expected = match error.kind() {
        ValidationErrorKind::AdditionalProperties { unexpected } => {
            if let Some(name) = unexpected.first() {
                path.push('/');
                path.push_str(safe_name(name));
            }
            "a declared property".into()
        }
        ValidationErrorKind::Required { property } => {
            path.push('/');
            path.push_str(property.as_str().unwrap_or("?"));
            "required property".into()
        }
        ValidationErrorKind::Type {
            kind: TypeKind::Single(ty),
        } => ty.to_string(),
        kind => kind.keyword().to_owned(),
    };
    let found = matches!(error.kind(), ValidationErrorKind::Type { .. }).then(|| {
        match error.instance().as_ref() {
            Value::Array(_) => "array",
            Value::Object(_) => "object",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Bool(_) => "boolean",
            Value::Null => "null",
        }
    });
    Error::InvalidField {
        path,
        expected,
        found,
    }
}

fn bound_tree(value: &Value, depth: u8, remaining: &mut usize) -> Result<(), Error> {
    if depth > 16 || *remaining == 0 {
        return Err(Error::TooComplex);
    }
    *remaining -= 1;
    match value {
        Value::Array(values) => values
            .iter()
            .try_for_each(|v| bound_tree(v, depth + 1, remaining)),
        Value::Object(map) => map
            .values()
            .try_for_each(|v| bound_tree(v, depth + 1, remaining)),
        _ => Ok(()),
    }
}

/// Read only a bounded input. Validation never changes the version or touches the file.
pub fn read_album(bytes: &[u8]) -> Result<Value, Error> {
    read(bytes, validate_album)
}

/// Artist files use the exact same field constraints as the portable album.
/// Validate the envelope separately so neither a future format nor extra data
/// can be silently discarded on a later save.
pub fn read_artist(bytes: &[u8]) -> Result<Value, Error> {
    read(bytes, |doc| {
        if doc.as_object().map(serde_json::Map::len) != Some(4)
            || doc["format"] != "melodico"
            || doc["type"] != "artist"
            || doc["schemaVersion"] != 1
            || !doc["artist"]["id"].is_string()
            || doc["artist"].get("photo").is_some()
        {
            return Err(invalid("/", "artist document"));
        }
        validate_album(&serde_json::json!({
            "format":"melodico","schemaVersion":2,"type":"album","album":{},
            "artist":doc["artist"]
        }))
    })
}

pub fn encode_artist(profile: &Value) -> Result<Vec<u8>, Error> {
    let bytes = serialize(&serde_json::json!({
        "format":"melodico","schemaVersion":1,"type":"artist","artist":profile
    }))?;
    read_artist(&bytes)?;
    Ok(bytes)
}

pub fn read_audiobook(bytes: &[u8]) -> Result<Value, Error> {
    read(bytes, validate_audiobook)
}

fn read(bytes: &[u8], validate: fn(&Value) -> Result<(), Error>) -> Result<Value, Error> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let value = decode::read(bytes)?;
    validate(&value)?;
    Ok(value)
}

pub fn validate_album(value: &Value) -> Result<(), Error> {
    validate(value, "album")
}

pub fn validate_audiobook(value: &Value) -> Result<(), Error> {
    validate(value, "audiobook")
}

fn validate(value: &Value, kind: &str) -> Result<(), Error> {
    bound_tree(value, 0, &mut 200_000)?;
    if value["format"] != "melodico" {
        return Err(invalid("/format", "melodico"));
    }
    if value["type"] != kind {
        return Err(invalid("/type", kind));
    }
    let validator = match value["schemaVersion"].as_u64() {
        Some(AUDIOBOOK_VERSION) if kind == "audiobook" => &*AUDIOBOOK_V1,
        Some(1) => &*ALBUM_V1,
        Some(ALBUM_VERSION) if kind == "album" => &*ALBUM_V2,
        Some(version) => return Err(Error::UnsupportedVersion(version)),
        None => return Err(invalid("/schemaVersion", "integer")),
    };
    validator.validate(value).map_err(|e| diagnostic(&e))
}

/// Validate before and after conversion. Never modify the caller's original.
pub fn encode_album(value: &Value) -> Result<Vec<u8>, Error> {
    validate_album(value)?;
    let mut current = value.clone();
    if current["schemaVersion"] != ALBUM_VERSION {
        current["schemaVersion"] = ALBUM_VERSION.into();
        validate_album(&current)?;
    }
    serialize(&current)
}

/// A scan can repair paths and tags without upgrading a whole library at once.
pub fn encode_same_version(value: &Value) -> Result<Vec<u8>, Error> {
    validate_album(value)?;
    serialize(value)
}

pub fn encode_audiobook(value: &Value) -> Result<Vec<u8>, Error> {
    validate_audiobook(value)?;
    serialize(value)
}

fn serialize(value: &Value) -> Result<Vec<u8>, Error> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|_| Error::InvalidJson)?;
    bytes.push(b'\n');
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests;
