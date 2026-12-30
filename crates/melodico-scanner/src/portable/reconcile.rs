//! A three-way comparison uses the previous document, previous tags and the visible
//! fields independently. Only the server keeps track ids and conflict pointers.

use super::{
    Document, State,
    catalog::overlay,
    matching::{associate_catalog, same_recording, tracks},
    retag::Verified,
};
use melodico_core::collection::Error;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};

struct Component<'a> {
    path: String,
    old_path: String,
    before: &'a Value,
    file: &'a Value,
    shown: &'a Value,
    previous_tags: &'a Value,
    tags: &'a Value,
    fallback: &'a Value,
    local: &'a Value,
}

struct Merge<'a> {
    previous: &'a State,
    concurrent: bool,
    changed: bool,
    conflicts: Vec<String>,
    alternatives: std::collections::BTreeMap<String, Value>,
}

impl Merge<'_> {
    fn component(&mut self, c: &Component<'_>) -> Value {
        let mut out = c.tags.clone();
        overlay(&mut out, c.fallback);
        let mut fields = BTreeSet::new();
        for src in [c.file, c.before, c.local, c.tags, c.previous_tags, c.shown] {
            if let Some(obj) = src.as_object() {
                fields.extend(obj.keys());
            }
        }
        for key in fields {
            if ["path", "fingerprint", "durationMs"].contains(&key.as_str()) {
                continue;
            }
            let old = &c.before[key];
            let incoming = &c.file[key];
            let shown = &c.shown[key];
            let prior = format!("{}/{}", c.old_path, key);
            let conflict = self.previous.conflicts.contains(&prior);
            if key == "lyrics" {
                // A new transcript can reach disk before its updated album reference.
                // A scan of the unchanged old document must not undo the pending edit.
                if self.previous.pending
                    && incoming == old
                    && !shown.is_null()
                    && c.shown["fingerprint"] == c.tags["fingerprint"]
                {
                    out[key] = shown.clone();
                    continue;
                }
                if incoming["instrumental"] == true
                    && c.file["fingerprint"] != c.tags["fingerprint"]
                {
                    continue;
                }
            }
            if key == "updatedAt" && incoming == old && !shown.is_null() {
                out[key] = shown.clone();
                continue;
            }
            if key == "lyrics" || key == "updatedAt" {
                if !incoming.is_null() {
                    out[key] = incoming.clone();
                } else if !shown.is_null() && old.is_null() {
                    out[key] = shown.clone();
                }
                continue;
            }
            let external = old["value"] != incoming["value"];
            let changed_tags = !c.previous_tags.is_null() && c.tags[key] != c.previous_tags[key];
            let mut field = if incoming.is_null() {
                out[key].clone()
            } else if incoming == old
                && !c.previous_tags.is_null()
                && !conflict
                && self.previous.issue.as_deref() != Some("edition")
                && c.local.get(key).is_none()
            {
                shown.clone()
            } else {
                incoming.clone()
            };
            if external
                && !old.is_null()
                && !incoming.is_null()
                && incoming["source"] == old["source"]
            {
                field["source"] = json!("manual");
            }
            let local = c.local.get(key);
            let protected = local.is_some() || conflict || self.concurrent;
            if protected {
                // Undo means follow the recording, including later tag edits.
                let kept = match local {
                    _ if conflict || self.concurrent => shown,
                    Some(v) if v.is_null() || v["source"] == "tags" => &c.tags[key],
                    Some(v) => v,
                    None => shown,
                };
                if (external || conflict || self.concurrent) && kept["value"] != field["value"] {
                    let pointer = format!("{}/{}", c.path, key);
                    if old == incoming
                        && let Some(previous) = self.previous.alternatives.get(&prior)
                    {
                        field = previous.clone();
                    }
                    self.alternatives.insert(pointer.clone(), field);
                    self.conflicts.push(pointer);
                }
                field = kept.clone();
            }
            if changed_tags && !protected && (field["source"] == "tags" || field.is_null()) {
                field = c.tags[key].clone();
                self.changed |= shown != &field;
            }
            if field.is_null() {
                if let Some(obj) = out.as_object_mut() {
                    obj.remove(key);
                }
            } else {
                out[key] = field;
            }
        }
        out
    }
}

fn lookup(
    old: &State,
    fresh: &State,
    file: &Value,
    verified: &Verified,
) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
    let ids: HashMap<_, _> = old.ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let mut paths = HashMap::new();
    for (i, t) in tracks(file).iter().enumerate() {
        if let Some(path) = t["path"].as_str() {
            paths.insert(path, i);
        }
    }
    let previous: Vec<_> = fresh.ids.iter().map(|id| ids.get(id).copied()).collect();
    let known = previous
        .iter()
        .enumerate()
        .map(|(i, index)| {
            let j = (*index)?;
            if !same_recording(old, j, fresh, i, verified) {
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
    (previous, known)
}

fn entry(doc: &Value, i: Option<usize>) -> &Value {
    i.map_or(&Value::Null, |i| &doc["tracks"][i])
}

fn prior_index(old: &State, i: Option<usize>) -> Option<usize> {
    let j = i?;
    old.bindings.get(j).copied().unwrap_or_else(|| {
        let path = &old.visible["tracks"][j]["path"];
        tracks(&old.file).iter().position(|t| t["path"] == *path)
    })
}

fn shared(old: &State, next: &mut State) {
    // A catalog-only import can replace the main credit while the folder
    // still describes its predecessor. Keep the corresponding profile too.
    let local_credit = old.local["album"].get("artists").is_some()
        && old.visible["album"]["artists"] == next.visible["album"]["artists"]
        && old.visible["artist"]["id"] != old.file["artist"]["id"];
    if local_credit
        && old.visible["album"]["musicBrainzArtists"].is_null()
        && let Some(album) = next.visible["album"].as_object_mut()
    {
        album.remove("musicBrainzArtists");
    }
    for key in ["cover", "artist", "unassignedArtistPhoto"] {
        if (old.pending && old.visible[key] != old.file[key]) || (local_credit && key != "cover") {
            if !old.visible[key].is_null() {
                next.visible[key] = old.visible[key].clone();
            }
        } else if !next.file[key].is_null() {
            next.visible[key] = next.file[key].clone();
            if key == "artist" {
                for field in [
                    "name",
                    "genres",
                    "biography",
                    "deezerId",
                    "musicBrainzArtist",
                ] {
                    let before = &old.file[key][field];
                    let after = &next.file[key][field];
                    if !after.is_null()
                        && !before.is_null()
                        && after["source"] == before["source"]
                        && (before["value"] != after["value"]
                            || old.visible[key][field]["source"] == "manual")
                    {
                        next.visible[key][field]["source"] = json!("manual");
                    }
                }
            }
        }
    }
}

fn merge(old: &State, next: &mut State, verified: &Verified) {
    let (previous, known) = lookup(old, next, &next.file, verified);
    next.verified_originals = super::retag::originals(old, next, &previous, &known, verified);
    if let Some(signature) = &old.approved_edition
        && next.edition_signature() == *signature
    {
        next.approved_edition = Some(signature.clone());
    }
    let links = associate_catalog(&next.file, &next.tags, &known, Some(next));
    next.bindings = links.tracks;
    if links.edition {
        next.issue.get_or_insert_with(|| "edition".into());
        next.visible = next.tags.clone();
        next.local["album"] = old.local["album"].clone();
        next.fallback["album"] = old.fallback["album"].clone();
        for (i, j) in previous.into_iter().enumerate() {
            if j.is_some() {
                next.local["tracks"][i] = entry(&old.local, j).clone();
                next.fallback["tracks"][i] = entry(&old.fallback, j).clone();
            }
        }
        return;
    }
    if links.ambiguous && next.issue.is_none() {
        next.issue = Some("ambiguous".into());
    }
    let mut merge = Merge {
        previous: old,
        concurrent: old.pending && old.file != next.file,
        changed: false,
        conflicts: Vec::new(),
        alternatives: std::collections::BTreeMap::new(),
    };
    next.fallback["album"] = old.fallback["album"].clone();
    next.local["album"] = old.local["album"].clone();
    next.visible["album"] = merge.component(&Component {
        path: "/album".into(),
        old_path: "/album".into(),
        file: &next.file["album"],
        before: &old.file["album"],
        shown: &old.visible["album"],
        tags: &next.tags["album"],
        previous_tags: &old.tags["album"],
        fallback: &next.fallback["album"],
        local: &next.local["album"],
    });
    shared(old, next);
    for (i, j) in previous.into_iter().enumerate() {
        let index = next.bindings[i];
        let incoming = entry(&next.file, index);
        let tags = &next.tags["tracks"][i];
        let mut j = j;
        if j.is_some_and(|k| !same_recording(old, k, next, i, verified)) {
            next.fallback["tracks"][i] = json!({});
            if incoming["fingerprint"] != tags["fingerprint"] {
                next.bindings[i] = None;
                next.visible["tracks"][i] = tags.clone();
                next.issue.get_or_insert_with(|| "ambiguous".into());
                continue;
            }
            // An updated document explicitly names the new recording. Its old
            // database corrections still belong to the previous one.
            j = None;
        }
        let prior = entry(&old.tags, j);
        if j.is_some() {
            next.local["tracks"][i] = entry(&old.local, j).clone();
            next.fallback["tracks"][i] = entry(&old.fallback, j).clone();
        }
        if !incoming.is_null()
            && (incoming["path"] != tags["path"] || incoming["fingerprint"] != tags["fingerprint"])
            && (prior.is_null()
                || prior["path"] != tags["path"]
                || prior["fingerprint"] != tags["fingerprint"])
        {
            merge.changed = true;
        }
        next.visible["tracks"][i] = merge.component(&Component {
            path: format!("/tracks/{i}"),
            old_path: format!("/tracks/{}", j.unwrap_or(usize::MAX)),
            file: incoming,
            before: entry(&old.file, prior_index(old, j)),
            shown: entry(&old.visible, j),
            tags,
            previous_tags: prior,
            fallback: &next.fallback["tracks"][i],
            local: &next.local["tracks"][i],
        });
    }
    next.conflicts = merge.conflicts;
    next.alternatives = merge.alternatives;
    next.changed =
        merge.changed && !next.keep_database && !next.file.is_null() && next.issue.is_none();
}

/// Select a whole trusted input before merging any field. A failed read never replaces
/// the last good input. An unreadable folder cannot establish a removal.
pub(crate) fn reconcile(
    old: Option<&State>,
    mut next: State,
    document: Document,
    verified: &Verified,
) -> State {
    let initial = old.is_none();
    let empty = State {
        fallback: next.fallback.clone(),
        local: next.local.clone(),
        ..State::default()
    };
    let old = old.unwrap_or(&empty);
    next.file.clone_from(&old.file);
    next.baseline_hash.clone_from(&old.baseline_hash);
    next.cover.clone_from(&old.cover);
    next.references.clone_from(&old.references);
    next.observed_hash.clone_from(&old.observed_hash);
    next.pending = old.pending;
    if old.pending {
        next.patch = old.patch;
        next.repair_version = old.repair_version;
        next.export_recordings.clone_from(&old.export_recordings);
    }
    next.failure = old.failure;
    next.keep_database = old.keep_database;
    match document {
        Document::Missing => {
            next.observed_hash = None;
            if !old.file.is_null() && !old.keep_database {
                next.issue = Some("missing".into());
            }
            if !next.pending {
                next.baseline_hash = None;
            }
        }
        Document::Invalid(error) => {
            next.issue = Some(
                if matches!(error, Error::UnsupportedVersion(_)) {
                    "future"
                } else {
                    "invalid"
                }
                .into(),
            );
            next.detail = Some(error.to_string());
        }
        Document::Unreadable => next.issue = Some("unreadable".into()),
        Document::Valid { value, hash } => {
            next.file = value;
            next.observed_hash = Some(hash.clone());
            next.keep_database = false;
            if !next.pending {
                next.baseline_hash = Some(hash);
            }
        }
    }
    if !initial || !next.file.is_null() {
        merge(old, &mut next, verified);
    }
    next
}
