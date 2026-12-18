use serde_json::Value;

use super::metadata::File;

pub(super) struct Chapter {
    pub title: String,
    pub start: i64,
    pub end: i64,
}

fn milliseconds(value: &Value) -> Option<i64> {
    let raw = value.as_str()?;
    let (seconds, fraction) = raw.split_once('.').unwrap_or((raw, ""));
    let whole = seconds.parse::<i64>().ok()?.checked_mul(1000)?;
    if seconds.starts_with('-') || !fraction.bytes().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    let mut digits = fraction.bytes().map(|digit| i64::from(digit - b'0'));
    let ms = digits.next().unwrap_or(0) * 100
        + digits.next().unwrap_or(0) * 10
        + digits.next().unwrap_or(0)
        + i64::from(digits.next().is_some_and(|digit| digit >= 5));
    whole.checked_add(ms)
}

fn title(tags: &Value) -> Option<String> {
    tags.as_object()?.iter().find_map(|(key, value)| {
        if key.eq_ignore_ascii_case("title") {
            value
                .as_str()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        } else {
            None
        }
    })
}

/// Chapter positions in a file's timeline. Chapter numbers in fallback labels are relative to the
/// whole book, even when preceding files already contain embedded chapters.
pub(super) fn read(file: &File, first_index: i64) -> Vec<Chapter> {
    let duration = file.read.audio.duration_ms;
    let mut chapters: Vec<_> = file.extra["chapters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|raw| {
            let start = milliseconds(&raw["start_time"])?;
            let end = milliseconds(&raw["end_time"])?.min(duration);
            (start < end).then(|| (start, end, title(&raw["tags"])))
        })
        .collect();
    if chapters.is_empty() {
        chapters.push((0, duration, file.read.tags.title.clone()));
    }
    chapters.sort_by_key(|(start, _, _)| *start);
    (first_index..)
        .zip(chapters)
        .map(|(index, (start, end, title))| Chapter {
            title: title.unwrap_or_else(|| format!("Capitolo {}", index + 1)),
            // An unmarked intro belongs to this file's first chapter.
            start: if index == first_index { 0 } else { start },
            end,
        })
        .collect()
}
