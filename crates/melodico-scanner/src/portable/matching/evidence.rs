use super::{HashMap, State, Value, Verified, normalize, tracks};

#[derive(Hash, PartialEq, Eq)]
pub(super) struct Recording {
    title: String,
    artist: String,
    album: String,
    disc: u64,
    number: u64,
}

pub(super) fn recording(doc: &Value, track: &Value) -> Option<Recording> {
    from_tags(doc["album"]["title"]["value"].as_str(), track)
}

fn from_tags(album: Option<&str>, track: &Value) -> Option<Recording> {
    Some(Recording {
        title: normalize(track["title"]["value"].as_str()?),
        artist: normalize(track["artists"]["value"][0].as_str()?),
        album: normalize(album?),
        disc: track["disc"]["value"].as_u64().unwrap_or(1),
        number: track["number"]["value"].as_u64()?,
    })
}

pub(super) fn compatible_duration(a: &Value, b: &Value) -> bool {
    a["durationMs"]
        .as_u64()
        .zip(b["durationMs"].as_u64())
        .is_some_and(|(x, y)| x.abs_diff(y) <= 1000)
}

pub(super) fn candidate(tags: &Value, catalog: Option<&State>, index: usize) -> Option<Recording> {
    let track = &tags["tracks"][index];
    if let Some(album) = catalog.and_then(|s| s.track_albums.get(index)) {
        return from_tags(album.as_deref(), track);
    }
    recording(tags, track)
}

pub(in crate::portable) fn disagree(a: &Value, b: &Value) -> bool {
    a["musicBrainzRecording"]["value"]
        .as_str()
        .zip(b["musicBrainzRecording"]["value"].as_str())
        .is_some_and(|(x, y)| !x.eq_ignore_ascii_case(y))
}

// Build these only if we actually need to identify a changed recording by tags.
// Two copies at the same track position must never inherit one another's credits.
type Durations = HashMap<Recording, Vec<u64>>;
#[derive(Default)]
pub(super) struct Unique(Option<(Durations, Durations)>);

fn one(durations: &Durations, key: &Recording, target: &Value) -> bool {
    let Some(ms) = target["durationMs"].as_u64() else {
        return false;
    };
    durations.get(key).is_some_and(|group| {
        let start = group.partition_point(|d| *d < ms.saturating_sub(1000));
        let end = group.partition_point(|d| *d <= ms.saturating_add(1000));
        end == start + 1
    })
}

fn counts(doc: &Value, state: Option<&State>, sources: bool) -> Durations {
    let mut out = Durations::new();
    let live = state
        .filter(|_| !sources)
        .map_or(tracks(doc).len(), |s| s.ids.len() - s.missing.len());
    for i in 0..live {
        if let Some(key) = candidate(doc, state, i)
            && let Some(ms) = doc["tracks"][i]["durationMs"].as_u64()
        {
            out.entry(key).or_default().push(ms);
        }
    }
    for group in out.values_mut() {
        group.sort_unstable();
    }
    out
}

impl Unique {
    pub(super) fn both(
        &mut self,
        old: &Value,
        a: Option<&State>,
        fresh: &Value,
        b: Option<&State>,
        key: &Recording,
        pair: (&Value, &Value),
    ) -> bool {
        let (before, after) = self
            .0
            .get_or_insert_with(|| (counts(old, a, true), counts(fresh, b, false)));
        one(before, key, pair.1) && one(after, key, pair.0)
    }
}

#[derive(Default)]
pub(in crate::portable) struct Evidence {
    tags: Unique,
    document: Unique,
}

impl Evidence {
    /// Compare with the last trusted tags or their previously accepted correction.
    /// The current file is never its own evidence while an association is pending.
    pub(in crate::portable) fn same(
        &mut self,
        old: &State,
        j: usize,
        fresh: &State,
        i: usize,
        verified: &Verified,
    ) -> bool {
        let a = &old.tags["tracks"][j];
        let b = &fresh.tags["tracks"][i];
        let prior = old
            .bindings
            .get(j)
            .copied()
            .flatten()
            .map(|idx| &old.file["tracks"][idx]);
        if disagree(a, b) || prior.is_some_and(|entry| disagree(entry, b)) {
            return false;
        }
        if a["fingerprint"] == b["fingerprint"] {
            return true;
        }
        if !compatible_duration(a, b) {
            return false;
        }
        if (a["musicBrainzRecording"]["value"].is_string()
            && b["musicBrainzRecording"]["value"].is_string())
            || verified.get(&fresh.ids[i]).is_some_and(|(before, after)| {
                a["fingerprint"] == *before && b["fingerprint"] == *after
            })
        {
            return true;
        }
        let Some(key) = candidate(&fresh.tags, Some(fresh), i) else {
            return false;
        };
        if candidate(&old.tags, Some(old), j).as_ref() == Some(&key) {
            return self
                .tags
                .both(&old.tags, Some(old), &fresh.tags, Some(fresh), &key, (a, b));
        }
        let Some(prior) = prior else { return false };
        compatible_duration(prior, b)
            && recording(&old.file, prior).as_ref() == Some(&key)
            && self
                .document
                .both(&old.file, None, &fresh.tags, Some(fresh), &key, (prior, b))
    }
}
