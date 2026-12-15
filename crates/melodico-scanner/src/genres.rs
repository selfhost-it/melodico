//! The genres of a track: every `GENRE` value split on `;`, `,` and `/`. The first is
//! the main genre. `R&B` and `Drum & Bass` stay whole: `&` does not split.

use crate::credits::norm;

/// The genres of the `GENRE` values `values`, trimmed, in order, without repeats (by normalized
/// name).
pub fn split(values: &[String]) -> Vec<String> {
    let mut seen = Vec::new();
    let mut genres = Vec::new();
    for genre in values.iter().flat_map(|v| v.split([';', ',', '/'])) {
        let genre = genre.trim();
        let key = norm(genre);
        if !genre.is_empty() && !seen.contains(&key) {
            seen.push(key);
            genres.push(genre.to_owned());
        }
    }
    genres
}

#[cfg(test)]
mod tests;
