use super::{State, set};
use crate::portable::Document;
use melodico_core::collection::Error;
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn values(fields: &Value) -> impl Iterator<Item = &String> {
    fields
        .as_object()
        .into_iter()
        .flat_map(serde_json::Map::keys)
}

// An unchanged file cannot undo a local correction. A direct edit with stale
// attribution becomes manual only when we have a prior document to compare.
fn merge(state: &mut State, new: &Value, tags: &Value, publish: bool, stamp: &str) {
    let old = &state.file["audiobook"];
    let next = &new["audiobook"];
    let prior = &state.visible["audiobook"];
    let mut book = tags.clone();
    let mut retagged = false;
    let keys = values(old)
        .chain(values(next))
        .chain(values(prior))
        .chain(values(&state.fallback))
        .chain(values(tags))
        .collect::<BTreeSet<_>>();
    state.conflicts.clear();
    for key in keys {
        if key == "updatedAt" {
            continue;
        }
        let changed = old[key] != next[key];
        let mut incoming = next[key].clone();
        if incoming.is_null() {
            incoming = state.fallback.get(key).unwrap_or(&tags[key]).clone();
        } else if changed
            && !old[key].is_null()
            && old[key]["source"] == incoming["source"]
            && old[key]["value"] != incoming["value"]
        {
            incoming["source"] = json!("manual");
        } else if !changed
            && !old[key].is_null()
            && !state.local.contains_key(key)
            && !prior[key].is_null()
        {
            incoming = prior[key].clone();
        }
        let corrected = state.local.get(key);
        let diverged = state.pending && state.observed != state.baseline;
        let conflict = if diverged {
            prior[key]["value"] != incoming["value"]
        } else {
            changed && corrected.is_some_and(|v| v["value"] != incoming["value"])
        };
        if conflict {
            state.conflicts.insert(key.clone(), incoming);
            set(&mut book, key, &prior[key]);
            continue;
        }
        if let Some(local) = corrected {
            incoming = local.clone();
        }
        if incoming["source"] == "tags"
            && !state.tags.is_null()
            && tags[key] != state.tags["audiobook"][key]
            && incoming != tags[key]
        {
            incoming = tags[key].clone();
            if corrected.is_some() {
                state.local.insert(key.clone(), incoming.clone());
            }
            retagged = true;
        }
        set(&mut book, key, &incoming);
    }
    let changed = values(prior)
        .chain(values(&book))
        .any(|k| k != "updatedAt" && prior[k] != book[k]);
    let date = if retagged
        || (changed && next == old)
        || (next["updatedAt"].is_null() && prior["updatedAt"].is_null())
    {
        json!(stamp)
    } else if next != old && !next["updatedAt"].is_null() && state.conflicts.is_empty() {
        next["updatedAt"].clone()
    } else {
        prior["updatedAt"].clone()
    };
    book["updatedAt"] = date;
    state.visible["audiobook"] = book;
    state.pending |= retagged && publish && !new.is_null();
}

/// Only the scanner can replace tags and verified file associations. A retry
/// compares the document against those same recordings before publishing.
pub(crate) fn reconcile(state: &mut State, doc: Document, tags: Value, publish: bool, stamp: &str) {
    let before = state.conflicts.clone();
    state.issue = None;
    state.detail = None;
    if state.visible.is_null() {
        state.visible = tags.clone();
    }
    let update = match doc {
        Document::Valid { value, hash } => {
            state.observed = Some(hash);
            Some(value)
        }
        Document::Invalid(error) => {
            state.issue = Some(
                if matches!(error, Error::UnsupportedVersion(_)) {
                    "future"
                } else {
                    "invalid"
                }
                .into(),
            );
            state.detail = Some(error.to_string());
            None
        }
        Document::Unreadable => {
            state.issue = Some("unreadable".into());
            None
        }
        Document::Missing => {
            state.observed = None;
            if state.baseline.is_some() {
                state.issue = Some("missing".into());
                None
            } else if !state.file.is_null() {
                // Acknowledged deletion, keep the last values until an explicit edit.
                None
            } else {
                Some(Value::Null)
            }
        }
    };
    if let Some(value) = update {
        let changed = state.pending && state.observed != state.baseline;
        let previous = state.file.clone();
        merge(state, &value, &tags["audiobook"], publish, stamp);
        for (key, incoming) in before {
            if previous["audiobook"][&key] == value["audiobook"][&key]
                && state.visible["audiobook"][&key]["value"] != incoming["value"]
            {
                state.conflicts.insert(key, incoming);
            }
        }
        if changed && state.conflicts.is_empty() {
            state.issue = Some("changed".into());
        }
        if !changed {
            state.baseline.clone_from(&state.observed);
        }
        state.file = value;
    } else if state.tags.is_null() {
        merge(state, &Value::Null, &tags["audiobook"], false, stamp);
    }
    state.tags = tags;
}
