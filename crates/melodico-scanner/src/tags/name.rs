//! The title of a file without a title tag, from its name.

use std::path::Path;

/// `NN - Title`, `NN. Title` and `Artist - Title` give `Title`; any other name stays whole,
/// without its extension.
pub fn title_from_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map_or_default(|s| s.to_string_lossy().into_owned());
    title_of(&stem).unwrap_or(&stem).to_owned()
}

fn title_of(stem: &str) -> Option<&str> {
    let digits = stem.len() - stem.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = if digits > 0 {
        let rest = &stem[digits..];
        rest.strip_prefix(" - ")
            .or_else(|| rest.strip_prefix(". "))?
    } else {
        stem.split_once(" - ")?.1
    };
    let title = rest.trim();
    (!title.is_empty()).then_some(title)
}

#[cfg(test)]
mod tests;
