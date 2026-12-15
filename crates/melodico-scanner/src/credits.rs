//! The artists of a track: the main artist and the guests, split from the tags, and the
//! normalized names that tell two spellings of one artist apart from two artists.

use unicode_normalization::UnicodeNormalization;

/// What splits an `ARTIST` value: the feat. words before the guests, `;`, and a slash between
/// spaces.
const SEPARATORS: [&str; 7] = [
    " feat. ",
    " feat ",
    " ft. ",
    " ft ",
    " featuring ",
    ";",
    " / ",
];

/// The same words at the start of a bracket in a title: `(feat. X)`, `[ft X]`.
const FEAT_IN_TITLE: [&str; 5] = ["feat. ", "feat ", "ft. ", "ft ", "featuring "];

/// The artists of a track and the title shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Credits {
    /// The main artist: the first one.
    pub main: Option<String>,
    /// The guests, in order, without the main artist and without repeats.
    pub guests: Vec<String>,
    /// The title without its `(feat. X)` or `[feat. X]` part.
    pub title: String,
}

/// The credits of a track from its `artists` tag values (`ARTISTS`, else `ARTIST`) and its title.
///
/// Several values are a multi-value tag: they are the artists, the first the main one. A single
/// value is split on the feat. words, `;` and a slash between spaces (`AC/DC` stays whole);
/// `&`, `,`, `x`, `e` and `and` never split, since band names hold them.
pub fn credits(artists: &[String], title: &str) -> Credits {
    let names: Vec<String> = match artists {
        [one] => split(one),
        many => many.iter().map(|a| a.trim().to_owned()).collect(),
    };
    let (title, in_title) = strip_feat(title);
    let mut seen = Vec::new();
    let mut all = Vec::new();
    for name in names
        .into_iter()
        .chain(in_title.iter().flat_map(|g| split(g)))
    {
        let key = norm(&name);
        if !name.is_empty() && !seen.contains(&key) {
            seen.push(key);
            all.push(name);
        }
    }
    let main = if artists.is_empty() || all.is_empty() {
        None
    } else {
        Some(all.remove(0))
    };
    Credits {
        main,
        guests: all,
        title,
    }
}

/// A name for comparisons: NFKC, lower case, runs of white space as one space.
pub fn norm(name: &str) -> String {
    name.nfkc()
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `value` split on the feat. words, `;` and ` / `, trimmed, empty parts left out.
pub fn split(value: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = value;
    loop {
        let next = SEPARATORS
            .iter()
            .filter_map(|sep| find(rest, sep).map(|at| (at, sep.len())))
            .min();
        let Some((at, len)) = next else {
            parts.push(rest);
            break;
        };
        parts.push(&rest[..at]);
        rest = &rest[at + len..];
    }
    parts
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `title` without its brackets that start with a feat. word, and what those brackets named.
/// A title that would be left empty stays whole.
pub fn strip_feat(title: &str) -> (String, Vec<String>) {
    let mut title = title.trim().to_owned();
    let mut guests = Vec::new();
    let mut from = 0;
    while let Some((open, close_char)) = title[from..].char_indices().find_map(|(at, c)| match c {
        '(' => Some((from + at, ')')),
        '[' => Some((from + at, ']')),
        _ => None,
    }) {
        let inner_at = open + 1;
        let inner = title[inner_at..].trim_start();
        let skip = title.len() - inner_at - inner.len();
        let word = FEAT_IN_TITLE.iter().find(|w| {
            inner.len() >= w.len() && inner.as_bytes()[..w.len()].eq_ignore_ascii_case(w.as_bytes())
        });
        let close = title[inner_at..].find(close_char).map(|at| inner_at + at);
        let (Some(word), Some(close)) = (word, close) else {
            from = inner_at;
            continue;
        };
        let start = inner_at + skip + word.len();
        if start > close {
            from = inner_at;
            continue;
        }
        let guest = title[start..close].trim().to_owned();
        let rest = format!(
            "{} {}",
            title[..open].trim_end(),
            title[close + 1..].trim_start()
        );
        let rest = rest.trim().to_owned();
        if rest.is_empty() {
            break;
        }
        if !guest.is_empty() {
            guests.push(guest);
        }
        from = title[..open].trim_end().len().min(rest.len());
        title = rest;
    }
    (title, guests)
}

/// The byte offset of `needle` (ASCII) in `hay`, ignoring ASCII case.
fn find(hay: &str, needle: &str) -> Option<usize> {
    let (hay_bytes, needle) = (hay.as_bytes(), needle.as_bytes());
    hay.char_indices().map(|(at, _)| at).find(|&at| {
        hay_bytes
            .get(at..at + needle.len())
            .is_some_and(|w| w.eq_ignore_ascii_case(needle))
    })
}

#[cfg(test)]
mod tests;
