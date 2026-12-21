//! Read only the fields we use. Null, absent or malformed optional values are all empty.
//! Keeping the original JSON also lets us archive fields unknown to this version.
use super::Error;
use serde_json::Value;

pub fn text(value: &Value) -> Option<&str> {
    value
        .as_str()
        .or_else(|| value["value"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub fn key(value: &Value) -> Option<&str> {
    text(&value["key"]).or_else(|| text(value))
}

pub fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

pub fn strings(value: &Value) -> Vec<String> {
    list(value).filter_map(text).map(str::to_owned).collect()
}

pub fn number(value: &Value) -> Option<u32> {
    value.as_u64()?.try_into().ok()
}

pub fn id(value: &str, kind: char) -> Option<String> {
    let value = value.trim();
    let value = value
        .strip_prefix(prefix(kind))
        .unwrap_or(value)
        .to_ascii_uppercase();
    let digits = value.strip_prefix("OL")?.strip_suffix(kind)?;
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(value)
}

pub fn prefix(kind: char) -> &'static str {
    match kind {
        'W' => "/works/",
        'M' => "/books/",
        'A' => "/authors/",
        _ => unreachable!(),
    }
}

pub fn required(value: Option<String>) -> Result<String, Error> {
    value.ok_or_else(|| Error::Invalid("missing or invalid identifier, title or name".into()))
}

pub fn redirect(body: &Value, kind: char) -> Result<Option<String>, Error> {
    match key(&body["type"]) {
        Some("/type/redirect") => {
            required(key(&body["location"]).and_then(|k| id(k, kind))).map(Some)
        }
        Some("/type/delete") => Err(Error::NotFound),
        _ => Ok(None),
    }
}

pub struct Entity {
    pub body: Value,
    pub id: String,
    pub aliases: Vec<String>,
    pub fetched_at: i64,
}
