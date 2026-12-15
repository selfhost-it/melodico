//! Which new file is which missing track. Rules 1 and 2 (same path) come from
//! [`crate::changes`]; this module applies the next two:
//!
//! 3. a new path with the fingerprint of a missing track is that track, moved;
//! 4. a new path whose duration (within 1 s), normalized title, main artist and codec match a
//!    track missing since this scan is that track, moved and changed. The title is the one the
//!    file gave (its tag, or else its name), not an imported one.
//!
//! Any other new path is a new track (rule 5).

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::path::Path;

use melodico_core::db::Db;

use crate::tags::title_from_name;

/// A missing track that a new file may be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    pub id: i64,
    pub album_id: i64,
    pub fingerprint: String,
    /// Missing since this scan: only these match by tags (rule 4).
    pub now: bool,
    pub probe: Probe,
}

/// What rule 4 compares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probe {
    pub duration_ms: i64,
    pub title: String,
    pub artist: Option<String>,
    pub codec: String,
}

impl Probe {
    fn matches(&self, other: &Probe) -> bool {
        (self.duration_ms - other.duration_ms).abs() <= 1000
            && normalize(&self.title) == normalize(&other.title)
            && self.artist.as_deref().map(normalize) == other.artist.as_deref().map(normalize)
            && self.codec == other.codec
    }
}

/// Lowercase, with runs of white space as one space.
pub fn normalize(text: &str) -> String {
    text.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The tracks `ids` as missing tracks; `now` tells which went missing in this scan.
pub async fn load(
    db: &Db,
    ids: impl IntoIterator<Item = (i64, bool)>,
) -> Result<Vec<Missing>, sqlx::Error> {
    let mut found = Vec::new();
    for (id, now) in ids {
        let row = sqlx::query!(
            r#"SELECT album_id, fingerprint, duration_ms, codec, path,
                      json_extract(file_tags, '$.title') AS "title?: String",
                      json_extract(file_tags, '$.artists[0]') AS "artist?: String"
               FROM tracks WHERE id = ?"#,
            id
        )
        .fetch_optional(db.read())
        .await?;
        found.extend(row.map(|r| {
            Missing {
                id,
                album_id: r.album_id,
                fingerprint: r.fingerprint,
                now,
                probe: Probe {
                    duration_ms: r.duration_ms,
                    // tracks.title may hold an imported title: take the file's, as the scan reads it.
                    title: r
                        .title
                        .unwrap_or_else(|| title_from_name(Path::new(&r.path))),
                    artist: r.artist,
                    codec: r.codec,
                },
            }
        }));
    }
    Ok(found)
}

/// Rule 3: pairs (new file, missing track) of equal fingerprints, as indexes into `new` and
/// `missing`. Each file and each track pairs once.
pub fn by_fingerprint(new: &[&str], missing: &[Missing]) -> Vec<(usize, usize)> {
    let mut by_print: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, track) in missing.iter().enumerate().rev() {
        by_print.entry(&track.fingerprint).or_default().push(i);
    }
    new.iter()
        .enumerate()
        .filter_map(|(n, print)| Some((n, by_print.get_mut(print)?.pop()?)))
        .collect()
}

/// Rule 4: pairs (new file, missing track) by what [`Probe`] compares, among the tracks missing
/// since this scan whose index is not in `taken`. `new` holds an index of the caller's and the
/// probe of a file.
pub fn by_tags<S: BuildHasher>(
    new: &[(usize, Probe)],
    missing: &[Missing],
    taken: &HashSet<usize, S>,
) -> Vec<(usize, usize)> {
    let mut free: Vec<usize> = (0..missing.len())
        .filter(|i| missing[*i].now && !taken.contains(i))
        .collect();
    let mut pairs = Vec::new();
    for (n, probe) in new {
        if let Some(at) = free.iter().position(|&i| missing[i].probe.matches(probe)) {
            pairs.push((*n, free.remove(at)));
        }
    }
    pairs
}

#[cfg(test)]
mod tests;
