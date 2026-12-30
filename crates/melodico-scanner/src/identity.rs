//! Which new file is which missing track. Rules 1 and 2 (same path) come from
//! [`crate::changes`]; this module applies the next two:
//!
//! 3. a new path with the fingerprint of a missing track is that track, moved;
//! 4. a new path whose duration (within 1 s), normalized title, main artist and codec match a
//!    track missing since this scan is that track, moved and changed. The title is the one the
//!    file gave (its tag, or else its name), not an imported one. In one album, compare
//!    position and album too. A complete replacement can change codec and arrive in a
//!    later scan of the same album.
//!
//! Both rules require a unique match in each direction.
//!
//! Any other new path is a new track (rule 5).

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;
use std::path::Path;

use melodico_core::db::Db;

use crate::{folders, tags::title_from_name, write::dir_of};

/// A missing track that a new file may be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    pub id: i64,
    pub album_id: i64,
    pub fingerprint: String,
    /// Only tracks lost in this scan can move between albums by tags.
    pub now: bool,
    pub probe: Probe,
}

/// What rule 4 compares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    pub duration_ms: i64,
    pub title: String,
    pub artist: Option<String>,
    pub codec: String,
    pub album: Option<String>,
    pub disc: Option<u32>,
    pub number: Option<u32>,
    pub release: Option<String>,
    pub directory: String,
}

impl Probe {
    fn key(&self) -> (String, Option<String>) {
        (
            normalize(&self.title),
            self.artist.as_deref().map(normalize),
        )
    }

    pub(crate) fn has_position(&self) -> bool {
        self.artist.is_some() && self.album.is_some() && self.number.is_some()
    }

    fn matches(&self, other: &Probe, now: bool) -> bool {
        let same_folder = self.directory == other.directory;
        let same_album =
            self.album.as_deref().map(normalize) == other.album.as_deref().map(normalize);
        let same_position =
            self.disc.unwrap_or(1) == other.disc.unwrap_or(1) && self.number == other.number;
        let moved =
            now && self.codec == other.codec && (!same_folder || same_album && same_position);
        let replacement = same_folder && same_album && same_position && self.has_position();
        (moved || replacement)
            && self
                .release
                .as_ref()
                .zip(other.release.as_ref())
                .is_none_or(|(a, b)| a.eq_ignore_ascii_case(b))
            && self.duration_ms.abs_diff(other.duration_ms) <= 1000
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
    let tracks: Vec<_> = ids.into_iter().collect();
    if tracks.is_empty() {
        return Ok(Vec::new());
    }
    let ids = serde_json::json!(tracks).to_string();
    let rows = sqlx::query!(
        r#"SELECT t.id AS "id!", t.album_id, t.fingerprint, t.duration_ms, t.codec, t.path,
                  t.file_tags, json_extract(j.value, '$[1]') AS "now!: bool",
                  json_extract(t.file_tags, '$.title') AS "title?: String",
                  json_extract(t.file_tags, '$.artists[0]') AS "artist?: String"
           FROM json_each(?) j CROSS JOIN tracks t ON t.id = json_extract(j.value, '$[0]')"#,
        ids
    )
    .fetch_all(db.read())
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let tags: serde_json::Value = serde_json::from_str(&r.file_tags).unwrap_or_default();
            let dir = dir_of(&r.path);
            Missing {
                id: r.id,
                album_id: r.album_id,
                fingerprint: r.fingerprint,
                now: r.now,
                probe: Probe {
                    duration_ms: r.duration_ms,
                    // tracks.title may hold an imported title: take the file's, as the scan reads it.
                    title: r
                        .title
                        .unwrap_or_else(|| title_from_name(Path::new(&r.path))),
                    artist: r.artist,
                    codec: r.codec,
                    directory: folders::album_dir(dir).to_owned(),
                    album: tags["album"].as_str().map(str::to_owned),
                    release: tags["musicbrainz"]["release"].as_str().map(str::to_owned),
                    number: tags["track"].as_u64().and_then(|n| u32::try_from(n).ok()),
                    disc: tags["disc"]
                        .as_u64()
                        .and_then(|d| u32::try_from(d).ok())
                        .or_else(|| folders::disc_of(dir)),
                },
            }
        })
        .collect())
}

/// Rule 3: pairs (new file, missing track) of equal fingerprints, as indexes into `new` and
/// `missing`. Each file and each track pairs once.
pub fn by_fingerprint(new: &[&str], missing: &[Missing]) -> Vec<(usize, usize)> {
    let mut by_print = HashMap::new();
    for (i, track) in missing.iter().enumerate() {
        by_print
            .entry(track.fingerprint.as_str())
            .and_modify(|id| *id = None)
            .or_insert(Some(i));
    }
    let mut unique = HashMap::new();
    for (n, print) in new.iter().enumerate() {
        unique
            .entry(*print)
            .and_modify(|id| *id = None)
            .or_insert(Some(n));
    }
    new.iter()
        .enumerate()
        .filter(|(_, print)| unique[**print].is_some())
        .filter_map(|(n, print)| by_print.get(print)?.map(|m| (n, m)))
        .collect()
}

/// Rule 4: pairs of new files and missing tracks. A retained track from an earlier
/// scan needs the full replacement match within its original album.
pub fn by_tags<S: BuildHasher>(
    new: &[(usize, Probe)],
    missing: &[Missing],
    taken: &HashSet<usize, S>,
) -> Vec<(usize, usize)> {
    let mut free = HashMap::<_, Vec<usize>>::new();
    for (i, track) in missing.iter().enumerate() {
        if (track.now || track.probe.has_position()) && !taken.contains(&i) {
            free.entry(track.probe.key()).or_default().push(i);
        }
    }
    let mut pairs = Vec::new();
    let mut counts = HashMap::<_, usize>::new();
    for (n, probe) in new {
        let mut candidate = None;
        let mut count = 0;
        for &i in free.get(&probe.key()).into_iter().flatten() {
            if missing[i].probe.matches(probe, missing[i].now) {
                *counts.entry(i).or_default() += 1;
                count += 1;
                candidate = Some(i);
            }
        }
        if let Some(i) = candidate
            && count == 1
        {
            pairs.push((*n, i));
        }
    }
    pairs.retain(|(_, i)| counts[i] == 1);
    pairs
}

/// An existing compatible copy in the same album makes a replacement
/// ambiguous even when only one new file arrived in the current scan.
pub(crate) async fn exclude_existing(
    db: &Db,
    probes: &[(usize, Probe)],
    missing: &[Missing],
    pairs: &mut Vec<(usize, usize)>,
) -> sqlx::Result<()> {
    if pairs.is_empty() {
        return Ok(());
    }
    let incoming: HashMap<_, _> = probes.iter().map(|(n, p)| (*n, &p.directory)).collect();
    let mut albums = HashMap::<_, HashMap<_, Vec<usize>>>::new();
    for &(n, i) in pairs.iter() {
        let track = &missing[i];
        if track.probe.has_position() && incoming[&n] == &track.probe.directory {
            albums
                .entry(track.album_id)
                .or_default()
                .entry(track.probe.key())
                .or_default()
                .push(i);
        }
    }
    if albums.is_empty() {
        return Ok(());
    }
    let ids = serde_json::json!(albums.keys().collect::<Vec<_>>()).to_string();
    let rows = sqlx::query_scalar!(
        r#"SELECT id AS "id!" FROM tracks WHERE missing_since IS NULL
           AND album_id IN (SELECT value FROM json_each(?))"#,
        ids
    )
    .fetch_all(db.read())
    .await?;
    let gone: HashSet<_> = missing.iter().map(|m| m.id).collect();
    let present = rows
        .into_iter()
        .filter(|id| !gone.contains(id))
        .map(|id| (id, false));
    let mut blocked = HashSet::new();
    for track in load(db, present).await? {
        let Some(indices) = albums
            .get(&track.album_id)
            .and_then(|a| a.get(&track.probe.key()))
        else {
            continue;
        };
        for &i in indices {
            if missing[i].probe.matches(&track.probe, false) {
                blocked.insert(i);
            }
        }
    }
    pairs.retain(|(_, i)| !blocked.contains(i));
    Ok(())
}

#[cfg(test)]
mod tests;
