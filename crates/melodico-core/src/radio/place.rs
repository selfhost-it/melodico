//! The place of a station on the map, from its `state`.

/// The place named by `state`: spaces collapsed, and words capitalized when the text is all
/// lower or all upper case, so "milano" and "MILANO" are one place with "Milano". None when
/// `state` names no place or only the country.
pub fn place(state: &str, country: &str) -> Option<String> {
    let place = state.split_whitespace().collect::<Vec<_>>().join(" ");
    if !place.chars().any(char::is_alphabetic)
        || place.to_lowercase() == country.trim().to_lowercase()
    {
        return None;
    }
    let lower = place.chars().any(char::is_lowercase);
    let upper = place.chars().any(char::is_uppercase);
    Some(if lower && upper {
        place
    } else {
        capitalized(&place)
    })
}

/// `text` with the first letter of each word in upper case and the others in lower case. A word
/// starts after any character that is not a letter or a digit: "reggio emilia-romagna" gives
/// "Reggio Emilia-Romagna".
fn capitalized(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    for c in text.chars() {
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
        start = !c.is_alphanumeric();
    }
    out
}

#[cfg(test)]
mod tests;
