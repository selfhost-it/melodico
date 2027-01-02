//! A scanner id can survive replacement at the same path. Preserve the last trusted
//! inputs separately so that a second comparison still tests the original recording.
use super::{
    State,
    matching::{disagree, tracks},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Prior {
    tags: Value,
    album: Option<String>,
    release: Option<String>,
    visible: Value,
    local: Value,
    fallback: Value,
    entry: Option<Value>,
    conflicts: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Different {
    fingerprint: Value,
    document: Value,
    recording: Value,
}

impl Prior {
    fn capture(old: &State, j: usize) -> Self {
        let prefix = format!("/tracks/{j}/");
        Self {
            tags: old.tags["tracks"][j].clone(),
            album: old.track_albums.get(j).cloned().flatten(),
            release: old.track_releases.get(j).cloned().flatten(),
            visible: old.visible["tracks"][j].clone(),
            local: old.local["tracks"][j].clone(),
            fallback: old.fallback["tracks"][j].clone(),
            entry: old
                .bindings
                .get(j)
                .copied()
                .flatten()
                .map(|k| old.file["tracks"][k].clone()),
            conflicts: old
                .conflicts
                .iter()
                .filter_map(|path| {
                    let key = path.strip_prefix(&prefix)?;
                    Some((
                        key.to_owned(),
                        old.alternatives.get(path).cloned().unwrap_or_default(),
                    ))
                })
                .collect(),
        }
    }

    fn restore(&self, state: &mut State, j: usize) {
        state.visible["tracks"][j] = self.visible.clone();
        state.local["tracks"][j] = self.local.clone();
        state.fallback["tracks"][j] = self.fallback.clone();
        for (key, value) in &self.conflicts {
            let path = format!("/tracks/{j}/{key}");
            state.conflicts.push(path.clone());
            state.alternatives.insert(path, value.clone());
        }
    }
}

impl State {
    pub(super) fn hold(&mut self, old: &Self, j: usize) -> bool {
        let id = old.ids[j];
        // Catalog-only albums and partial documents can have no saved track data.
        if old.bindings.get(j).copied().flatten().is_none()
            && old.visible["tracks"][j] == old.tags["tracks"][j]
            && ![&old.local, &old.fallback].iter().any(|doc| {
                doc["tracks"][j]
                    .as_object()
                    .is_some_and(|fields| !fields.is_empty())
            })
        {
            return false;
        }
        self.held.insert(
            id,
            old.held
                .get(&id)
                .cloned()
                .unwrap_or_else(|| Prior::capture(old, j)),
        );
        true
    }

    /// A partial or absent document can leave saved corrections only in the
    /// catalog. Keep document indices and the extra slots stable across decisions.
    pub fn review_document(&self) -> Cow<'_, Value> {
        if self.held.is_empty() {
            return Cow::Borrowed(&self.file);
        }
        let entries = tracks(&self.file);
        let paths: HashSet<_> = entries.iter().filter_map(|t| t["path"].as_str()).collect();
        let mut review = Cow::Borrowed(&self.file);
        for (i, id) in self.ids.iter().enumerate() {
            let Some(saved) = self.held.get(id) else {
                continue;
            };
            if saved.visible["path"]
                .as_str()
                .is_some_and(|p| paths.contains(p))
            {
                continue;
            }
            if matches!(review, Cow::Borrowed(_)) {
                if self.file.is_null() {
                    review = Cow::Owned(json!({"album":self.visible["album"]}));
                }
                let mut slots = entries.to_vec();
                slots.resize(entries.len() + self.ids.len(), Value::Null);
                review.to_mut()["tracks"] = Value::Array(slots);
            }
            review.to_mut()["tracks"][entries.len() + i] = saved.visible.clone();
        }
        review
    }

    /// Original album tags for a private correction with no document entry.
    pub fn held_album(&self, i: usize) -> Option<&str> {
        self.held.get(self.ids.get(i)?)?.album.as_deref()
    }

    pub fn held_release(&self, i: usize) -> Option<&str> {
        self.held.get(self.ids.get(i)?)?.release.as_deref()
    }

    /// Legacy snapshots can lack prior tags. The absence of a binding to a
    /// same-name entry remains evidence even when a read error masks the issue.
    pub(super) fn unbound(&self) -> HashSet<i64> {
        let mut blocked = HashSet::new();
        if self.bindings.contains(&None) {
            let paths: HashSet<_> = tracks(&self.file)
                .iter()
                .filter_map(|t| t["path"].as_str())
                .collect();
            for (i, id) in self.ids.iter().enumerate() {
                if self.bindings.get(i) == Some(&None)
                    && !self.held.contains_key(id)
                    && !self.different.contains_key(id)
                    && self.tags["tracks"][i]["path"]
                        .as_str()
                        .is_some_and(|p| paths.contains(p))
                {
                    blocked.insert(*id);
                }
            }
        }
        blocked
    }

    /// Like the player, withhold automatic lyrics recovery for untrusted pairs.
    pub(crate) fn disputed_lyrics(&self) -> HashSet<i64> {
        let mut blocked = self.unbound();
        blocked.extend(self.held.keys().chain(self.different.keys()));
        blocked
    }

    /// The caller checks permission, the exact revision and the pairing before deciding.
    pub fn can_confirm_recording(&self, i: usize, k: usize) -> bool {
        let tags = &self.tags["tracks"][i];
        let prior = self.held.get(&self.ids[i]);
        let doc = if k == tracks(&self.file).len() + i {
            let Some(saved) = prior else { return false };
            &saved.visible
        } else {
            let Some(entry) = tracks(&self.file).get(k) else {
                return false;
            };
            entry
        };
        let release = self.track_releases.get(i).and_then(Option::as_deref);
        let document_release = self.file["album"]["musicBrainzRelease"]["value"].as_str();
        let other_release = prior.and_then(|p| p.release.as_deref());
        !disagree(tags, doc)
            && !prior.is_some_and(|p| disagree(tags, &p.tags) || disagree(doc, &p.tags))
            && ![document_release, other_release]
                .into_iter()
                .flatten()
                .any(|r| release.is_some_and(|actual| !actual.eq_ignore_ascii_case(r)))
    }

    /// Prepare a verified pair for the normal field merge, including local corrections.
    pub fn confirm_recording(&mut self, i: usize, k: usize) {
        let id = self.ids[i];
        if !self.can_confirm_recording(i, k) {
            return;
        }
        self.different.remove(&id);
        if !self.held.contains_key(&id) {
            // Older snapshots only retained the new tags and the original document.
            // Import the document as a fresh source, never fabricate discarded edits.
            self.visible["tracks"][i] = self.tags["tracks"][i].clone();
            let entry = &self.file["tracks"][k];
            if let Some(fields) = entry.as_object() {
                for (key, value) in fields {
                    if value["source"] != "tags"
                        && !matches!(key.as_str(), "fingerprint" | "path" | "durationMs")
                    {
                        self.visible["tracks"][i][key] = value.clone();
                    }
                }
            }
        }
        // A held track has no binding until this explicit decision. Retain its
        // original tags and edits as inputs to the upcoming three-way merge.
        self.bindings[i] = Some(k);
    }

    /// Reject just this version of a recording. The previous data remains private.
    pub fn different_recording(&mut self, i: usize, k: usize) {
        let id = self.ids[i];
        if let Some(prior) = self.held.remove(&id) {
            self.archived.entry(id).or_default().push(prior);
        }
        self.different.insert(
            id,
            Different {
                fingerprint: self.tags["tracks"][i]["fingerprint"].clone(),
                document: self.file["tracks"][k].clone(),
                recording: self.tags["tracks"][i]["musicBrainzRecording"]["value"].clone(),
            },
        );
        self.bindings[i] = None;
        self.local["tracks"][i] = json!({});
        self.fallback["tracks"][i] = json!({});
        self.visible["tracks"][i] = self.tags["tracks"][i].clone();
    }

    /// A later edit to a rejected entry may change names to match the new tags.
    /// Require review again before inheriting fields from that old recording.
    pub(super) fn rejected_source(&self, i: usize, k: usize) -> bool {
        let entry = &self.file["tracks"][k];
        self.different.get(&self.ids[i]).is_some_and(|d| {
            d.document["fingerprint"] == entry["fingerprint"]
                && d.document["path"] == entry["path"]
                && d.fingerprint == self.tags["tracks"][i]["fingerprint"]
        })
    }

    pub fn is_different_recording(&self, i: usize, k: usize) -> bool {
        let t = &self.tags["tracks"][i];
        self.different.get(&self.ids[i]).is_some_and(|d| {
            d.fingerprint == t["fingerprint"]
                && d.document["path"] == t["path"]
                && d.document == self.file["tracks"][k]
        })
    }
}

/// Restore the previous comparison base in memory only. Never project these fields
/// until the association has passed all of the usual identity and edition checks.
pub(super) fn trusted<'a>(old: &'a State, next: &mut State) -> Cow<'a, State> {
    let mut returning = HashMap::new();
    if !old.archived.is_empty() || !old.different.is_empty() {
        for (i, id) in next.ids.iter().enumerate() {
            let tags = &next.tags["tracks"][i];
            if let Some(decision) = old.different.get(id)
                && decision.fingerprint == tags["fingerprint"]
                && decision.recording == tags["musicBrainzRecording"]["value"]
            {
                next.different.insert(*id, decision.clone());
            }
            let Some(entries) = old.archived.get(id) else {
                continue;
            };
            let mut entries = entries.clone();
            // Only a return of the original evidence may reactivate archived
            // edits. A choice for another recording must not erase the archive.
            if let Some(index) = entries.iter().rposition(|p| {
                p.tags["fingerprint"] == tags["fingerprint"]
                    && p.tags["musicBrainzRecording"]["value"]
                        == tags["musicBrainzRecording"]["value"]
                    && p.release == next.track_releases[i]
            }) {
                returning.insert(*id, entries.remove(index));
                if let Some(prior) = old.held.get(id) {
                    entries.push(prior.clone());
                }
            }
            if !entries.is_empty() {
                next.archived.insert(*id, entries);
            }
        }
    }
    if old.held.is_empty() && returning.is_empty() {
        return Cow::Borrowed(old);
    }
    let mut previous = old.clone();
    let paths: HashMap<_, _> = tracks(&old.file)
        .iter()
        .enumerate()
        .filter_map(|(k, entry)| Some((entry["path"].as_str()?, k)))
        .collect();
    for (j, id) in old.ids.iter().enumerate() {
        let Some(prior) = returning.get(id).or_else(|| old.held.get(id)) else {
            continue;
        };
        previous.held.insert(*id, prior.clone());
        prior.restore(&mut previous, j);
        previous.tags["tracks"][j] = prior.tags.clone();
        previous.track_albums[j].clone_from(&prior.album);
        previous.track_releases[j].clone_from(&prior.release);
        previous.bindings[j] = prior.entry.as_ref().and_then(|entry| {
            let k = *paths.get(entry["path"].as_str()?)?;
            previous.file["tracks"][k] = entry.clone();
            Some(k)
        });
    }
    Cow::Owned(previous)
}
