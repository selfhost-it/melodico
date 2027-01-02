use super::{
    State,
    matching::{Evidence, tracks},
    retag::Verified,
};
use serde_json::Value;
use std::collections::HashMap;

pub(super) fn lookup(
    old: &State,
    fresh: &State,
    current: &State,
    verified: &Verified,
) -> (Vec<Option<usize>>, Vec<Option<usize>>, Vec<bool>) {
    let file = &fresh.file;
    let ids: HashMap<_, _> = old.ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let mut paths = HashMap::new();
    for (i, t) in tracks(file).iter().enumerate() {
        if let Some(path) = t["path"].as_str() {
            paths.insert(path, i);
        }
    }
    let previous: Vec<_> = fresh.ids.iter().map(|id| ids.get(id).copied()).collect();
    let mut evidence = Evidence::default();
    // An explicit choice applies only to the same audio and document. Compare
    // old field values against the held baseline even after confirmation.
    let confirmed = |i: usize, j: usize| {
        current.held.contains_key(&old.ids[j])
            && current.bindings[j].is_some()
            && current.tags["tracks"][j] == fresh.tags["tracks"][i]
            && current.observed_hash == fresh.observed_hash
    };
    let accepted: Vec<_> = previous
        .iter()
        .enumerate()
        .map(|(i, j)| {
            j.is_some_and(|j| confirmed(i, j) || evidence.same(old, j, fresh, i, verified))
        })
        .collect();
    let known = previous
        .iter()
        .enumerate()
        .map(|(i, index)| {
            let j = (*index)?;
            if !accepted[i] {
                return None;
            }
            if confirmed(i, j) {
                return current.bindings[j].filter(|k| *k < tracks(file).len());
            }
            if old.bindings.get(j) == Some(&None) {
                return None;
            }
            let source = old
                .bindings
                .get(j)
                .copied()
                .flatten()
                .and_then(|k| old.file["tracks"].get(k))
                .unwrap_or(&old.visible["tracks"][j]);
            let k = *paths.get(source["path"].as_str()?)?;
            (source["fingerprint"] == file["tracks"][k]["fingerprint"]).then_some(k)
        })
        .collect();
    (previous, known, accepted)
}

// The sampled fingerprint can stay identical across an ID-only tag edit.
// In that case the document must explicitly name the new recording.
pub(super) fn replacement(previous: &Value, incoming: &Value, tags: &Value) -> bool {
    incoming["fingerprint"] == tags["fingerprint"]
        && (previous["fingerprint"] != tags["fingerprint"]
            || (incoming["musicBrainzRecording"]["value"].is_string()
                && tags["musicBrainzRecording"]["value"].is_string()))
}
