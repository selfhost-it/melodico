//! What sets no key: the `MELODICO_*` variables that melodico ignores, for a warning at start, and the error of an
//! unknown key in a section or in the file.

use std::env;

use figment::Error;
use figment::error::Kind;

use super::load::{every_secret, is_key};

const PREFIX: &str = "MELODICO_";

/// The warning about the `MELODICO_*` variables that set no key, if there are any: a typo, or a variable of
/// another tool. Their names only: a mistyped variable can hold a secret. An empty one counts as not set.
pub fn unknown_variables() -> Option<String> {
    let mut names: Vec<String> = env::vars_os()
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, _)| name.to_string_lossy().into_owned())
        .filter(|name| is_unknown(name))
        .collect();
    names.sort();
    (!names.is_empty()).then(|| {
        format!(
            "unknown environment variables, ignored: {}",
            names.join(", ")
        )
    })
}

fn is_unknown(variable: &str) -> bool {
    let Some((prefix, key)) = variable.split_at_checked(PREFIX.len()) else {
        return false;
    };
    prefix.eq_ignore_ascii_case(PREFIX)
        && !is_key(&key.replace("__", "."))
        // The command line reads it.
        && variable != "MELODICO_CONFIG"
        && !every_secret().any(|(_, secret, _)| secret == variable)
}

/// `error` for people: an unknown key with its variable or its file, and the keys of its section; any other
/// error as figment writes it.
pub(super) fn explain(error: &Error) -> String {
    let (Kind::UnknownField(_, known), [section @ .., _]) = (&error.kind, &error.path[..]) else {
        return error.to_string();
    };
    let key = error.path.join(".");
    let source = error.metadata.as_ref().and_then(|m| m.source.as_ref());
    let key = match source.and_then(|source| source.file_path()) {
        Some(file) => format!("{key} ({})", file.display()),
        None => format!("{PREFIX}{} ({key})", error.path.join("__").to_uppercase()),
    };
    let known = list(known);
    if section.is_empty() {
        format!("{key}: unknown key; the keys are {known}")
    } else {
        format!("{key}: unknown key; [{}] has {known}", section.join("."))
    }
}

/// `a, b and c`.
fn list(names: &[&str]) -> String {
    match names {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => names.concat(),
    }
}

#[cfg(test)]
mod tests;
