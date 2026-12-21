//! Recognize direct catalog lookups before sending a full-text query.
use super::raw::id;
use url::Url;

#[derive(Debug, PartialEq, Eq)]
pub enum Query {
    Words(String),
    Isbn(String),
    Work(String),
    Edition(String),
}

pub fn parse(input: &str) -> Query {
    let input = input.trim();
    if let Some(id) = id(input, 'W') {
        return Query::Work(id);
    }
    if let Some(id) = id(input, 'M') {
        return Query::Edition(id);
    }
    if let Some(number) = isbn(input) {
        return Query::Isbn(number);
    }
    let url = if input.starts_with("openlibrary.org/") {
        format!("https://{input}")
    } else {
        input.to_owned()
    };
    if let Ok(url) = Url::parse(&url)
        && matches!(url.scheme(), "http" | "https")
        && url.host_str() == Some("openlibrary.org")
        && let Some(mut parts) = url.path_segments()
        && let (Some(kind), Some(key)) = (parts.next(), parts.next())
    {
        let key = key.trim_end_matches(".json");
        let direct = match kind {
            "works" => id(key, 'W').map(Query::Work),
            "books" => id(key, 'M').map(Query::Edition),
            "isbn" => isbn(key).map(Query::Isbn),
            _ => None,
        };
        if let Some(query) = direct {
            return query;
        }
    }
    Query::Words(input.to_owned())
}

pub(super) fn clean(value: &str) -> String {
    value
        .to_ascii_uppercase()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect()
}

pub fn isbn(input: &str) -> Option<String> {
    let clean = clean(input);
    let code = clean.strip_prefix("ISBN:").unwrap_or(&clean);
    let len = code.len();
    let modulus = match len {
        10 => 11,
        13 => 10,
        _ => return None,
    };
    let mut sum = 0;
    for (i, c) in code.bytes().enumerate() {
        let digit = match c {
            b'0'..=b'9' => usize::from(c - b'0'),
            b'X' if len == 10 && i == 9 => 10,
            _ => return None,
        };
        let weight = if len == 10 {
            10 - i
        } else if i % 2 == 0 {
            1
        } else {
            3
        };
        sum += digit * weight;
    }
    sum.is_multiple_of(modulus).then(|| code.to_owned())
}

#[cfg(test)]
mod tests;
