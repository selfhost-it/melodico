//! Checks the answers of `/rest` against the `OpenSubsonic` schemas in
//! `tests/fixtures/opensubsonic`: the keywords those schemas use (`$ref`, `allOf`, `oneOf`,
//! `type`, `enum`, `format` `date-time`, `minimum`, `maximum`, `minItems`, `required`,
//! `properties`, `items`).

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Asserts that `value` matches the schema `name`, as `Child` or
/// `SubsonicResponse/SubsonicSuccessResponse`.
pub fn assert_valid(name: &str, value: &Value) {
    let path = schemas().join(format!("{name}.json"));
    let mut errors = Vec::new();
    check(&path, &load(&path), value, "$", &mut errors);
    assert!(errors.is_empty(), "{name}: {}\n{value}", errors.join("\n"));
}

fn schemas() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/opensubsonic/schemas")
}

fn load(path: &Path) -> Value {
    let text = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_slice(&text).unwrap()
}

/// Adds to `errors` where `value`, at `at`, does not match `schema`, a part of the file `file`.
fn check(file: &Path, schema: &Value, value: &Value, at: &str, errors: &mut Vec<String>) {
    if let Some(reference) = schema["$ref"].as_str() {
        let target = file.parent().unwrap().join(reference);
        return check(&target, &load(&target), value, at, errors);
    }
    for part in schema["allOf"].as_array().into_iter().flatten() {
        check(file, part, value, at, errors);
    }
    if let Some(options) = schema["oneOf"].as_array() {
        let fits = |option: &&Value| {
            let mut found = Vec::new();
            check(file, option, value, at, &mut found);
            found.is_empty()
        };
        let count = options.iter().filter(fits).count();
        if count != 1 {
            errors.push(format!("{at}: {count} options of oneOf match"));
        }
    }
    if let Some(kind) = schema["type"].as_str()
        && !is(kind, value)
    {
        errors.push(format!("{at}: not {kind}: {value}"));
        return;
    }
    if let Some(options) = schema["enum"].as_array()
        && !options.contains(value)
    {
        errors.push(format!("{at}: {value} not in {options:?}"));
    }
    if schema["format"] == "date-time" && !value.as_str().is_some_and(date_time) {
        errors.push(format!("{at}: not a date-time: {value}"));
    }
    let number = value.as_f64();
    if let (Some(min), Some(number)) = (schema["minimum"].as_f64(), number)
        && number < min
    {
        errors.push(format!("{at}: {number} below {min}"));
    }
    if let (Some(max), Some(number)) = (schema["maximum"].as_f64(), number)
        && number > max
    {
        errors.push(format!("{at}: {number} above {max}"));
    }
    if let (Some(min), Some(list)) = (schema["minItems"].as_u64(), value.as_array())
        && (list.len() as u64) < min
    {
        errors.push(format!("{at}: fewer than {min} items"));
    }
    for name in schema["required"].as_array().into_iter().flatten() {
        let name = name.as_str().unwrap();
        if value.get(name).is_none() {
            errors.push(format!("{at}: no {name}"));
        }
    }
    for (name, property) in schema["properties"].as_object().into_iter().flatten() {
        if let Some(field) = value.get(name) {
            check(file, property, field, &format!("{at}.{name}"), errors);
        }
    }
    if let (Some(items), Some(list)) = (schema.get("items"), value.as_array()) {
        for (index, item) in list.iter().enumerate() {
            check(file, items, item, &format!("{at}[{index}]"), errors);
        }
    }
}

fn is(kind: &str, value: &Value) -> bool {
    match kind {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        other => panic!("type {other} is not handled"),
    }
}

/// ISO 8601 with date and time, in UTC (`Z`) or with an offset: `2026-12-09T10:00:00Z`.
fn date_time(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 20
        && bytes[4] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && (text.ends_with('Z') || text[19..].contains(['+', '-']))
}
