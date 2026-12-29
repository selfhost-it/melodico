//! Evidence of missing positions comes only from the numbers in the files themselves.
mod report;
pub use report::{IncompleteAlbum, IncompletePage, accept, count, page};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// A range of missing tracks on one disc, or of missing discs if `disc` is null.
#[derive(Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct AlbumGap {
    pub disc: Option<u32>,
    pub first: u32,
    pub last: u32,
}

// Large or sparsely populated totals are too uncertain
// for a warning. A total never determines how much memory we allocate.
const MAX: u32 = 200;
type Numbers = [Option<u32>; 4];

fn gaps(tags: &[Numbers]) -> Option<Vec<AlbumGap>> {
    let [_, _, disc, disc_total] = *tags.first()?;
    let mut discs = BTreeMap::new();
    if let Some(total) = disc_total
        && (!(1..=MAX).contains(&total) || (disc.is_none() && total > 1))
    {
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut restart = false;
    for &[track, total, d, dt] in tags {
        if dt != disc_total || d.is_some() != disc.is_some() {
            return None;
        }
        let d = d.unwrap_or(1);
        let track = track?;
        if !(1..=disc_total.unwrap_or(MAX)).contains(&d) || !(1..=MAX).contains(&track) {
            return None;
        }
        let (expected, tracks) = discs.entry(d).or_insert_with(|| (total, BTreeSet::new()));
        if total != *expected
            || total.is_some_and(|n| n < track || n > MAX)
            || !tracks.insert(track)
        {
            return None;
        }
        restart |= !seen.insert(track);
    }
    // With disjoint positions and one total across multiple discs, only
    // a complete continuous sequence can be classified with confidence.
    let distinct_totals = discs.values().map(|(n, _)| *n).collect::<BTreeSet<_>>();
    if discs.len() > 1 && distinct_totals.len() == 1 {
        let total = distinct_totals.first().copied().flatten()?;
        // A shared album total is also common when numbering restarts on each disc.
        if tags.len() == total as usize && disc_total.is_none_or(|n| discs.len() == n as usize) {
            return Some(Vec::new());
        }
    }
    if discs.len() > 1 && !restart {
        return None;
    }
    if discs
        .values()
        .any(|(total, tracks)| total.is_none_or(|n| tracks.len() * 2 < n as usize))
        || disc_total.is_some_and(|n| discs.len() * 2 < n as usize)
    {
        return None;
    }
    let mut result = Vec::new();
    if let Some(n) = disc_total {
        ranges(&mut result, None, n, discs.keys().copied());
    }
    for (disc, (total, tracks)) in discs {
        ranges(&mut result, Some(disc), total?, tracks.into_iter());
    }
    Some(result)
}

fn ranges(
    out: &mut Vec<AlbumGap>,
    disc: Option<u32>,
    total: u32,
    positions: impl Iterator<Item = u32>,
) {
    let mut first = 1;
    for position in positions.chain([total + 1]) {
        if position > first {
            out.push(AlbumGap {
                disc,
                first,
                last: position - 1,
            });
        }
        first = position + 1;
    }
}

#[cfg(test)]
mod tests;
