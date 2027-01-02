//! A document may be partial, reordered or still refer to the former names of files.
//! Match in descending order of evidence. Never break a tie by scan or document order.

use super::{State, retag::Verified};
use crate::identity::normalize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, PartialEq, Eq)]
pub struct Associations {
    /// Index in the document for each present track, in catalog order.
    pub tracks: Vec<Option<usize>>,
    pub edition: bool,
    pub ambiguous: bool,
}

mod evidence;
pub(super) use evidence::{Evidence, disagree};
use evidence::{Unique, candidate, compatible_duration, recording};

pub(super) fn tracks(doc: &Value) -> &[Value] {
    doc["tracks"].as_array().map_or(&[], Vec::as_slice)
}

fn index<'a>(list: &'a [Value], key: &str) -> HashMap<&'a str, Vec<usize>> {
    let mut index = HashMap::<_, Vec<usize>>::new();
    for (i, track) in list.iter().enumerate() {
        if let Some(value) = track[key].as_str() {
            index.entry(value).or_default().push(i);
        }
    }
    index
}

// A compilation can include several editions. Only a replacement can invalidate
// the document's album-level release. Existing recordings, including renames,
// retain their own tags even when a different release is more frequent.
fn changed_edition(file: &Value, tags: &Value, catalog: Option<&State>, live: usize) -> bool {
    let release = |doc: &Value| {
        doc["album"]["musicBrainzRelease"]["value"]
            .as_str()
            .map(normalize)
    };
    let Some(expected) = release(file) else {
        return false;
    };
    let album = release(tags);
    let mut originals = index(tracks(file), "fingerprint");
    let mut mismatch = false;
    for (i, track) in tracks(tags)[..live].iter().enumerate() {
        let verified = catalog.and_then(|s| s.verified_originals.get(&s.ids[i]));
        if let Some(fp) = verified
            .map(String::as_str)
            .or_else(|| track["fingerprint"].as_str())
            && let Some(entries) = originals.get_mut(fp)
            && entries.pop().is_some()
        {
            continue;
        }
        let actual = catalog
            .and_then(|s| s.track_releases.get(i))
            .unwrap_or(&album);
        mismatch |= actual.as_ref().is_some_and(|id| id != &expected);
    }
    // A new track accompanying all the original recordings is an addition.
    mismatch && (originals.is_empty() || originals.values().any(|ids| !ids.is_empty()))
}

/// `file` is a validated portable document. `tags` has the present tracks and original tags.
/// `known` carries previous associations by stable scanner identity, for tag changes that
/// also changed the fingerprint. Check potential replacements for edition changes before reuse.
pub fn associate(file: &Value, tags: &Value, known: &[Option<usize>]) -> Associations {
    associate_catalog(file, tags, known, None)
}

pub(super) fn associate_catalog(
    file: &Value,
    tags: &Value,
    known: &[Option<usize>],
    catalog: Option<&State>,
) -> Associations {
    let (old, present) = (tracks(file), tracks(tags));
    let live = catalog.map_or(present.len(), |s| s.ids.len() - s.missing.len());
    let mut result = Associations {
        tracks: vec![None; present.len()],
        ambiguous: false,
        edition: false,
    };
    if catalog.is_none_or(|s| s.approved_edition.is_none())
        && changed_edition(file, tags, catalog, live)
    {
        result.edition = true;
        return result;
    }

    let names = index(&present[..live], "path");
    let unavailable = index(&present[live..], "path");
    let retained: HashMap<_, _> = known
        .iter()
        .enumerate()
        .skip(live)
        .filter_map(|(j, prior)| prior.map(|i| (i, j)))
        .collect();
    let prints = index(&present[..live], "fingerprint");
    let old_names = index(old, "path");
    let mut taken: HashSet<_> = (live..present.len()).collect();
    let mut candidates = Vec::new();
    let mut unique = Unique::default();
    // A surviving path takes precedence over a copy in a different format.
    for (i, entry) in old.iter().enumerate() {
        let Some(path) = entry["path"].as_str() else {
            continue;
        };
        if old_names[path].len() != 1 {
            result.ambiguous = true;
            continue;
        }
        let Some(actual) = names.get(path) else {
            // A successful replacement has already inherited the old id and is
            // now live. Otherwise keep the missing row's binding for its return.
            let previous = retained
                .get(&i)
                .copied()
                .or_else(|| unavailable.get(path)?.first().map(|offset| live + offset));
            if let Some(j) = previous {
                let track = &present[j];
                if entry["fingerprint"] == track["fingerprint"] || known.get(j) == Some(&Some(i)) {
                    result.tracks[j] = Some(i);
                } else {
                    result.ambiguous = true;
                }
                let key = candidate(tags, catalog, j);
                result.ambiguous |= prints
                    .contains_key(track["fingerprint"].as_str().unwrap_or_default())
                    || key.is_some()
                        && present[..live].iter().enumerate().any(|(k, other)| {
                            candidate(tags, catalog, k) == key && compatible_duration(track, other)
                        });
            } else {
                candidates.push(i);
            }
            continue;
        };
        let [j] = actual.as_slice() else {
            result.ambiguous = true;
            continue;
        };
        let track = &present[*j];
        if catalog.is_some_and(|s| s.is_different_recording(*j, i)) {
            taken.insert(*j);
            continue;
        }
        if !disagree(track, entry)
            && !catalog.is_some_and(|s| s.rejected_source(*j, i))
            && (entry["fingerprint"] == track["fingerprint"]
                || known.get(*j) == Some(&Some(i))
                || (compatible_duration(entry, track)
                    && recording(file, entry).is_some_and(|r| {
                        Some(&r) == candidate(tags, catalog, *j).as_ref()
                            && unique.both(file, None, tags, catalog, &r, (entry, track))
                    })))
        {
            result.tracks[*j] = Some(i);
            taken.insert(*j);
        } else {
            result.ambiguous = true;
        }
    }

    let replacements = renamed(&mut result, candidates, old, present, &prints, &mut taken);
    replace(
        &mut result,
        replacements,
        file,
        tags,
        known,
        &taken,
        catalog,
    );
    result
}

fn renamed(
    result: &mut Associations,
    candidates: Vec<usize>,
    old: &[Value],
    present: &[Value],
    prints: &HashMap<&str, Vec<usize>>,
    taken: &mut HashSet<usize>,
) -> Vec<usize> {
    let mut fingerprints = HashMap::<_, Vec<usize>>::new();
    let mut replacements = Vec::new();
    for i in candidates {
        let fingerprint = old[i]["fingerprint"].as_str().unwrap_or_default();
        if let Some(targets) = prints.get(fingerprint) {
            if let [j] = targets.as_slice()
                && !taken.contains(j)
            {
                fingerprints.entry(*j).or_default().push(i);
            } else {
                result.ambiguous = true;
            }
        } else {
            replacements.push(i);
        }
    }
    for (j, sources) in fingerprints {
        taken.insert(j);
        if let [i] = sources.as_slice()
            && !disagree(&old[*i], &present[j])
        {
            result.tracks[j] = Some(*i);
        } else {
            result.ambiguous = true;
        }
    }

    replacements
}

fn replace(
    result: &mut Associations,
    replacements: Vec<usize>,
    file: &Value,
    tags: &Value,
    known: &[Option<usize>],
    taken: &HashSet<usize>,
    catalog: Option<&State>,
) {
    let (old, present) = (tracks(file), tracks(tags));
    // When the server knows the old tags the portable title may already be a correction.
    // The scan planner has checked the original tags before carrying a track id forward.
    let mut possible = HashMap::<_, Vec<usize>>::new();
    let mut previous = HashMap::new();
    for j in 0..present.len() {
        if taken.contains(&j) {
            continue;
        }
        if let Some(Some(i)) = known.get(j) {
            previous.insert(*i, j);
        }
        if let Some(key) = candidate(tags, catalog, j) {
            possible.entry(key).or_default().push(j);
        }
    }
    let mut pairs = HashMap::new();
    let mut counts = HashMap::<usize, usize>::new();
    for i in replacements {
        if let Some(&j) = previous.get(&i) {
            pairs.insert(i, j);
            *counts.entry(j).or_default() += 1;
            continue;
        }
        let Some(group) = recording(file, &old[i]).and_then(|r| possible.get(&r)) else {
            result.ambiguous = true;
            continue;
        };
        let mut matches = group
            .iter()
            .filter(|j| compatible_duration(&old[i], &present[**j]));
        let Some(&j) = matches.next() else {
            result.ambiguous = true;
            continue;
        };
        *counts.entry(j).or_default() += 1;
        if let Some(&second) = matches.next() {
            result.ambiguous = true;
            *counts.entry(second).or_default() += 1;
            for k in matches {
                *counts.entry(*k).or_default() += 1;
            }
        } else {
            pairs.insert(i, j);
        }
    }
    for (i, j) in pairs {
        if counts[&j] == 1 && !disagree(&old[i], &present[j]) {
            result.tracks[j] = Some(i);
        } else {
            result.ambiguous = true;
        }
    }
}
