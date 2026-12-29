use super::{Line, MAX_BYTES, MAX_LINES, valid_text};

/// Parse plain text or LRC. Repeated timestamps expand to individual lines and
/// a positive offset advances their display. Untimed annotations in a synced
/// file don't participate in seeking. An empty timed cue is an interlude,
/// while a blank plain line separates two paragraphs.
pub fn parse(text: &str) -> Vec<Line> {
    if !valid_text(text) {
        return Vec::new();
    }
    let mut plain = Vec::new();
    let mut synced = Vec::new();
    let mut offset = 0_i32;
    let mut remaining = MAX_BYTES;
    let mut starts = Vec::new();
    let mut paragraph = false;
    for mut row in text
        .trim_start_matches('\u{feff}')
        .lines()
        .flat_map(|line| line.split('\r'))
        .map(str::trim)
    {
        if row.is_empty() {
            paragraph = !plain.is_empty();
            continue;
        }
        if let Some((key, value)) = metadata(row) {
            if key.eq_ignore_ascii_case("offset")
                && let Ok(ms) = value.trim().parse()
            {
                offset = ms;
            }
            continue;
        }
        starts.clear();
        while let Some((time, rest)) = row.strip_prefix('[').and_then(|s| s.split_once(']'))
            && let Some(start) = timestamp(time)
        {
            if starts.len() >= MAX_LINES {
                return Vec::new();
            }
            starts.push(start);
            row = rest.trim_start();
        }
        if starts.is_empty() {
            if synced.is_empty() {
                if paragraph {
                    plain.push(Line {
                        start: None,
                        value: String::new(),
                    });
                    paragraph = false;
                }
                if plain.len() >= MAX_LINES {
                    return Vec::new();
                }
                plain.push(Line {
                    start: None,
                    value: row.to_owned(),
                });
            }
            continue;
        }

        let value = without_word_times(row);
        // A short sequence of timestamps can repeat a very large line thousands of times.
        if synced.len() + starts.len() > MAX_LINES || value.len() > remaining / starts.len() {
            return Vec::new();
        }
        remaining -= value.len() * starts.len();
        synced.extend(starts.iter().map(|&start| Line {
            start: Some(start),
            value: value.clone(),
        }));
    }
    if synced.iter().all(|line| line.value.is_empty()) {
        return plain;
    }
    synced.sort_by_key(|line| line.start);
    for line in &mut synced {
        line.start = line
            .start
            .map(|ms| ms.saturating_add_signed(-i64::from(offset)));
    }
    synced
}

fn metadata(row: &str) -> Option<(&str, &str)> {
    let (key, value) = row.strip_prefix('[')?.strip_suffix(']')?.split_once(':')?;
    key.chars()
        .all(|c| c.is_ascii_alphabetic())
        .then_some((key, value))
}

// mm:ss, mm:ss.f, mm:ss.ff and mm:ss.fff. Some tools use ':' before the fraction.
fn timestamp(text: &str) -> Option<u64> {
    let (minutes, rest) = text.split_once(':')?;
    if minutes.len() > 6 || !minutes.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (seconds, millis) = match rest.split_once(['.', ':']) {
        Some((seconds, fraction)) => {
            let factor = match fraction.len() {
                1 => 100,
                2 => 10,
                3 => 1,
                _ => return None,
            };
            if !fraction.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            (seconds, fraction.parse::<u64>().ok()? * factor)
        }
        None => (rest, 0),
    };
    if seconds.len() != 2 || !seconds.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds = seconds.parse::<u64>().ok()?;
    let minutes = minutes.parse::<u64>().ok()?;
    (seconds < 60).then_some((minutes * 60 + seconds) * 1000 + millis)
}

/// Keep literal angle brackets, removing only the word cues of enhanced LRC.
fn without_word_times(row: &str) -> String {
    let mut parts = row.split('<');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        if let Some((time, rest)) = part.split_once('>')
            && timestamp(time).is_some()
        {
            out.push_str(rest);
        } else {
            out.push('<');
            out.push_str(part);
        }
    }
    out.trim().to_owned()
}
