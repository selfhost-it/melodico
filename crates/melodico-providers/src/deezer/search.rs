//! The search of an album of the library on Deezer: by words, by id or by link, each
//! album found scored against the album of the library. See docs/deezer.md.

use serde::Serialize;
use tokio::task::JoinSet;

use super::models::{Album, Track};
use super::{Archive, Error};

/// The albums of a search by words that melodico reads in full: each costs two requests to Deezer
/// the first time, then none.
pub const MAX_RESULTS: usize = 10;
/// Two durations at most this far apart, in seconds, are the same track.
const SAME_DURATION: u32 = 2;

/// The album of the library a search is for.
#[derive(Clone, Debug, Default)]
pub struct Local {
    pub title: String,
    /// None when the files name no artist.
    pub artist: Option<String>,
    /// The durations of its tracks, in seconds.
    pub durations: Vec<u32>,
}

/// An album found on Deezer, with how well it matches the album of the library.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[schema(as = DeezerAlbumMatch)]
pub struct Found {
    /// The Deezer id.
    pub id: u64,
    pub title: String,
    pub artist: String,
    /// `YYYY-MM-DD`.
    pub release_date: Option<String>,
    /// `album`, `ep`, `single` or `compile`.
    pub record_type: Option<String>,
    pub label: Option<String>,
    pub track_count: u32,
    /// Seconds: the tracks together.
    pub duration: u32,
    /// "Corrispondenza", from 0 to 100.
    pub score: u8,
    /// The tracks of the library as long as a track of this album, within 2 s.
    pub same_durations: u32,
    /// Whether Deezer has a cover of it.
    pub has_cover: bool,
}

/// The Deezer album that `query` names: its id, or a link `deezer.com/(xx/)album/<id>`.
pub fn album_id(query: &str) -> Option<u64> {
    let query = query.trim();
    if is_number(query) {
        return query.parse().ok();
    }
    let rest = query
        .strip_prefix("https://")
        .or_else(|| query.strip_prefix("http://"))
        .unwrap_or(query);
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    if host != "deezer.com" && !host.ends_with(".deezer.com") {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    // The language of the page: `/it/album/…`.
    if parts.len() == 3 && parts[0].len() == 2 && parts[0].bytes().all(|b| b.is_ascii_alphabetic())
    {
        parts.remove(0);
    }
    match parts[..] {
        ["album", id] if is_number(id) => id.parse().ok(),
        _ => None,
    }
}

fn is_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

impl Archive {
    /// The albums that `query` finds on Deezer, the best match for `local` first: the album that
    /// an id or a link names, or the first [`MAX_RESULTS`] of a search by words. Albums are read
    /// through the archive, so a second search asks Deezer only for the words. An empty query
    /// finds nothing and calls nothing.
    pub async fn find(&self, query: &str, local: &Local) -> Result<Vec<Found>, Error> {
        let query = query.trim();
        let ids: Vec<u64> = match album_id(query) {
            Some(id) => vec![id],
            None if query.is_empty() => return Ok(Vec::new()),
            None => {
                let found = self.deezer.search_albums(query).await?;
                found.into_iter().map(|a| a.id).take(MAX_RESULTS).collect()
            }
        };
        let mut reads = JoinSet::new();
        for (i, id) in ids.into_iter().enumerate() {
            let archive = self.clone();
            reads.spawn(async move { (i, id, archive.album(id).await) });
        }
        let mut found = Vec::new();
        let mut left_out = None;
        while let Some(read) = reads.join_next().await {
            let (i, id, album) = read.map_err(|e| Error::Client(e.to_string()))?;
            match album {
                Ok((album, tracks)) => found.push((i, score(local, &album, &tracks))),
                // An id of nothing, or an album that Deezer no longer has.
                Err(Error::NotFound) => {}
                // One album that Deezer cannot give whole or as expected: the others still count.
                Err(e @ (Error::Invalid(_) | Error::Api { .. } | Error::Status(_))) => {
                    tracing::warn!(id, error = %e, "Deezer search: album left out");
                    left_out.get_or_insert(e);
                }
                Err(e) => return Err(e),
            }
        }
        // Nothing to show and an album left out, as for an id or a link: Deezer did not answer as
        // it should, which is not "no album found".
        if let (true, Some(e)) = (found.is_empty(), left_out) {
            return Err(e);
        }
        // The best match first; between equals, the order of Deezer.
        found.sort_by(|(i, a), (j, b)| b.score.cmp(&a.score).then(i.cmp(j)));
        Ok(found.into_iter().map(|(_, found)| found).collect())
    }
}

/// How well the Deezer `album` matches `local`, from the matching criteria (docs/deezer.md) and the share of
/// durations of step 1 of "Metadati da Deezer": the likeness of the title, and of the artist when the files name
/// one, counts for 40 %, the share of the files as long as a track of the album for 30 %, the number
/// of tracks for 15 %, the total duration for 15 %. Another edition of the same album (Deluxe, Live,
/// Remixes) differs in its title, its tracks or their length, so it scores less than the edition of
/// the files.
pub(super) fn score(local: &Local, album: &Album, tracks: &[Track]) -> Found {
    let title = similarity(&local.title, &album.title);
    let text = local.artist.as_deref().map_or(title, |artist| {
        f64::midpoint(title, similarity(artist, &album.artist.name))
    });
    let count = closeness(count_of(local.durations.len()), count_of(tracks.len()));
    let same_durations = local
        .durations
        .iter()
        .filter(|d| {
            tracks
                .iter()
                .any(|t| d.abs_diff(t.duration) <= SAME_DURATION)
        })
        .count();
    // The share of the files as long as a track of the album; none without files.
    let durations = if local.durations.is_empty() {
        0.0
    } else {
        f64::from(count_of(same_durations)) / f64::from(count_of(local.durations.len()))
    };
    let duration: u32 = tracks.iter().map(|t| t.duration).sum();
    let total = closeness(local.durations.iter().sum(), duration);
    Found {
        id: album.id,
        title: album.title.clone(),
        artist: album.artist.name.clone(),
        release_date: album.release_date.clone(),
        record_type: album.record_type.clone(),
        label: album.label.clone(),
        track_count: count_of(tracks.len()),
        duration,
        score: percent(0.4 * text + 0.3 * durations + 0.15 * count + 0.15 * total),
        same_durations: count_of(same_durations),
        has_cover: album.cover_xl.as_deref().is_some_and(|url| !url.is_empty()),
    }
}

/// From 0 to 100.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a value from 0 to 1, rounded"
)]
fn percent(value: f64) -> u8 {
    (100.0 * value.clamp(0.0, 1.0)).round() as u8
}

fn count_of(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// 1 for two equal amounts, down to 0 as one grows apart from the other.
fn closeness(a: u32, b: u32) -> f64 {
    if a == b {
        return 1.0;
    }
    1.0 - f64::from(a.abs_diff(b)) / f64::from(a.max(b))
}

/// The likeness of two names, from 0 to 1: the Dice coefficient of their pairs of letters, case,
/// spaces and punctuation aside.
pub(super) fn similarity(a: &str, b: &str) -> f64 {
    let (a, b) = (letters(a), letters(b));
    if a == b {
        return 1.0;
    }
    let (x, mut y) = (pairs(&a), pairs(&b));
    let total = count_of(x.len() + y.len());
    if x.is_empty() || y.is_empty() {
        return 0.0;
    }
    let mut common = 0;
    for pair in x {
        if let Some(i) = y.iter().position(|p| *p == pair) {
            y.swap_remove(i);
            common += 1;
        }
    }
    2.0 * f64::from(common) / f64::from(total)
}

fn letters(s: &str) -> Vec<char> {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn pairs(letters: &[char]) -> Vec<(char, char)> {
    letters.windows(2).map(|w| (w[0], w[1])).collect()
}

#[cfg(test)]
mod tests;
