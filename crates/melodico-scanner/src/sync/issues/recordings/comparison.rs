//! Only a unique pair at an existing catalog path can be confirmed. A group
//! is a suggestion for the administrator, never evidence for automatic reuse.
use crate::{identity::normalize, portable::State};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
enum RecordingReason {
    Title,
    Artist,
    Album,
    Disc,
    Number,
    Duration,
    RecordingId,
    ReleaseId,
    Multiple,
    Identity,
}

#[derive(Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
enum RecordingGroup {
    Position,
    Guests,
}

#[derive(Serialize, utoipa::ToSchema)]
struct RecordingValues {
    path: String,
    #[schema(required = true)]
    title: Option<String>,
    #[schema(required = true)]
    artist: Option<String>,
    #[schema(required = true)]
    album: Option<String>,
    #[schema(required = true)]
    disc: Option<u64>,
    #[schema(required = true)]
    number: Option<u64>,
    #[schema(required = true)]
    duration_ms: Option<u64>,
    #[schema(required = true)]
    recording_id: Option<String>,
    #[schema(required = true)]
    release_id: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(super) struct RecordingRow {
    track_id: i64,
    saved: RecordingValues,
    current: RecordingValues,
    reasons: Vec<RecordingReason>,
    #[schema(required = true)]
    group: Option<RecordingGroup>,
    can_confirm: bool,
}

fn text(field: &Value) -> Option<String> {
    field["value"].as_str().map(str::to_owned)
}

fn artists(track: &Value) -> Vec<&str> {
    let Some(main) = track["artists"]["value"].as_array() else {
        return Vec::new();
    };
    let guests = track["guests"]["value"].as_array().into_iter().flatten();
    main.iter()
        .chain(guests)
        .filter_map(Value::as_str)
        .collect()
}

fn combined_credit(saved: &Value, current: &Value) -> bool {
    let names = artists(saved);
    let current = artists(current);
    let [credit] = current.as_slice() else {
        return false;
    };
    let tagged = normalize(credit);
    match names.as_slice() {
        [] => false,
        [artist] => tagged
            .strip_prefix(&normalize(artist))
            .and_then(|suffix| suffix.strip_prefix(", "))
            .is_some_and(|guests| !guests.trim().is_empty()),
        // All separate credits must be present in the combined tag.
        _ => normalize(&names.join(", ")) == tagged,
    }
}

impl RecordingValues {
    fn new(track: &Value, album: Option<String>, release_id: Option<String>) -> Self {
        let names = artists(track);
        Self {
            path: track["path"].as_str().unwrap_or_default().into(),
            title: text(&track["title"]),
            artist: (!names.is_empty()).then(|| names.join(" · ")),
            album,
            disc: track["disc"]["value"].as_u64(),
            number: track["number"]["value"].as_u64(),
            duration_ms: track["durationMs"].as_u64(),
            recording_id: text(&track["musicBrainzRecording"]),
            release_id,
        }
    }

    fn differences(&self, current: &Self, multiple: bool) -> Vec<RecordingReason> {
        use RecordingReason as R;
        let differs = |a: &Option<String>, b: &Option<String>| {
            a.as_deref().map(normalize) != b.as_deref().map(normalize)
        };
        let mut reasons: Vec<_> = [
            (differs(&self.title, &current.title), R::Title),
            (differs(&self.artist, &current.artist), R::Artist),
            (differs(&self.album, &current.album), R::Album),
            (self.disc.unwrap_or(1) != current.disc.unwrap_or(1), R::Disc),
            (
                self.number != current.number || self.number.is_none(),
                R::Number,
            ),
            (
                self.duration_ms != current.duration_ms || self.duration_ms.is_none(),
                R::Duration,
            ),
            (
                differs(&self.recording_id, &current.recording_id),
                R::RecordingId,
            ),
            (differs(&self.release_id, &current.release_id), R::ReleaseId),
            (multiple, R::Multiple),
        ]
        .into_iter()
        .filter_map(|(diff, reason)| diff.then_some(reason))
        .collect();
        if reasons.is_empty() {
            reasons.push(R::Identity);
        }
        reasons
    }

    fn suggestion(
        &self,
        current: &Self,
        reasons: &[RecordingReason],
        combined: bool,
    ) -> Option<RecordingGroup> {
        use RecordingReason as R;
        for value in [self, current] {
            for field in [&value.title, &value.artist, &value.album] {
                if field.as_deref()?.trim().is_empty() {
                    return None;
                }
            }
            if value.duration_ms? == 0 {
                return None;
            }
        }
        if reasons.iter().all(|reason| match reason {
            R::Number => self.number.is_some() != current.number.is_some(),
            R::Disc => self.disc.is_some() != current.disc.is_some(),
            _ => false,
        }) {
            return Some(RecordingGroup::Position);
        }
        if combined && matches!(reasons, [R::Artist]) {
            return Some(RecordingGroup::Guests);
        }
        None
    }
}

fn tracks(doc: &Value) -> &[Value] {
    doc["tracks"].as_array().map_or(&[], Vec::as_slice)
}

pub(super) fn pairs(state: &State) -> Vec<(usize, usize)> {
    if state.issue.as_deref() != Some("ambiguous") || state.export_recordings.is_some() {
        return Vec::new();
    }
    let document = state.review_document();
    let mut paths = HashMap::new();
    for (j, track) in tracks(&document).iter().enumerate() {
        if let Some(path) = track["path"].as_str() {
            paths
                .entry(path)
                .and_modify(|slot| *slot = None)
                .or_insert(Some(j));
        }
    }
    let used: HashSet<_> = state.bindings.iter().flatten().copied().collect();
    tracks(&state.tags)
        .iter()
        .enumerate()
        .filter_map(|(i, track)| {
            let j = (*paths.get(track["path"].as_str()?)?)?;
            if state.bindings.get(i)?.is_some()
                || state.missing.contains(state.ids.get(i)?)
                || used.contains(&j)
                || state.is_different_recording(i, j)
            {
                return None;
            }
            Some((i, j))
        })
        .collect()
}

// Repeated titles (even with different durations) and copies stay individual.
fn duplicates(doc: &Value) -> HashSet<usize> {
    let mut names = HashMap::new();
    let mut prints = HashMap::new();
    let mut positions = HashMap::new();
    let mut result = HashSet::new();
    for (i, t) in tracks(doc).iter().enumerate() {
        if let Some(title) = t["title"]["value"].as_str()
            && let Some(previous) = names.insert(normalize(title), i)
        {
            result.extend([previous, i]);
        }
        let disc = t["disc"]["value"].as_u64().unwrap_or(1);
        if let Some(number) = t["number"]["value"].as_u64()
            && let Some(previous) = positions.insert((disc, number), i)
        {
            result.extend([previous, i]);
        }
        if let Some(fp) = t["fingerprint"].as_str()
            && let Some(previous) = prints.insert(fp, i)
        {
            result.extend([previous, i]);
        }
    }
    result
}

pub(super) fn rows(s: &State, pairs: &[(usize, usize)]) -> Vec<RecordingRow> {
    let document = s.review_document();
    let old = duplicates(&document);
    let live = duplicates(&s.tags);
    pairs
        .iter()
        .map(|&(i, j)| {
            // Sparse entries beyond the sidecar come from held corrections.
            // Their album and release belong to the previous recording.
            let (album, release) = if j >= tracks(&s.file).len() {
                (
                    s.held_album(i).map(str::to_owned),
                    s.held_release(i).map(str::to_owned),
                )
            } else {
                (
                    text(&document["album"]["title"]),
                    text(&document["album"]["musicBrainzRelease"]),
                )
            };
            let saved = RecordingValues::new(&document["tracks"][j], album, release);
            let current = RecordingValues::new(
                &s.tags["tracks"][i],
                s.track_albums.get(i).cloned().flatten(),
                s.track_releases.get(i).cloned().flatten(),
            );
            let reasons = saved.differences(&current, old.contains(&j) || live.contains(&i));
            let can_confirm = s.can_confirm_recording(i, j);
            let group = if can_confirm {
                let combined = combined_credit(&document["tracks"][j], &s.tags["tracks"][i]);
                saved.suggestion(&current, &reasons, combined)
            } else {
                None
            };
            RecordingRow {
                track_id: s.ids[i],
                saved,
                current,
                reasons,
                group,
                can_confirm,
            }
        })
        .collect()
}
