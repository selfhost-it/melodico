use super::{Book, chapters::Chapter, identity::Match, store};
use crate::{
    book_sync::{self, State, field},
    portable::Document,
};
use melodico_core::settings::storage::{Category, Destination};
use serde_json::{Value, json};
use sqlx::SqliteConnection;
use std::collections::HashMap;

fn tags(book: &Book) -> Value {
    let m = &book.meta;
    let mut fields = json!({});
    for (name, value) in [
        ("title", json!(m.title)),
        ("authors", json!(m.authors)),
        ("narrators", json!(m.narrators)),
        ("year", json!(m.year)),
        ("description", json!(m.description)),
        ("genres", json!(m.genres)),
        ("series", json!(m.series)),
        ("seriesIndex", json!(m.series_index)),
        ("publishers", json!(m.publisher.iter().collect::<Vec<_>>())),
        ("languages", json!(m.language.iter().collect::<Vec<_>>())),
        ("isbn", json!(m.isbn.iter().collect::<Vec<_>>())),
    ] {
        field(&mut fields, name, value, "tags");
    }
    let mut offset = 0;
    let mut files = vec![];
    for file in &book.files {
        let chapters=file.chapters.iter().map(|chapter|{
            let mut item=json!({"startMs":offset+chapter.start,"endMs":offset+chapter.end,"fileOffsetMs":chapter.start});
            field(&mut item,"title",json!(chapter.title),"tags");
            item
        }).collect::<Vec<_>>();
        files.push(
            json!({"path":file.path.rsplit('/').next(),"durationMs":file.duration_ms,
            "fingerprint":file.fingerprint,"chapters":chapters}),
        );
        offset += file.duration_ms;
    }
    book_sync::document(fields, json!(files))
}

// Match the whole sequence before applying anything. Never cross book boundaries
// and never choose arbitrarily between two identical copies after a rename.
fn bind(doc: &Value, tags: &Value, prior: &Value) -> Option<Vec<usize>> {
    let files = tags["files"].as_array()?;
    let Some(list) = doc["files"].as_array() else {
        return Some((0..files.len()).collect());
    };
    if files.len() != list.len() {
        return None;
    }
    let mut names = HashMap::new();
    let mut fingerprints = HashMap::new();
    for (i, f) in files.iter().enumerate() {
        names.insert(f["path"].as_str()?, i);
        fingerprints
            .entry(f["fingerprint"].as_str()?)
            .and_modify(|v| *v = None)
            .or_insert(Some(i));
    }
    let mut used = vec![false; files.len()];
    let mut order = vec![];
    for item in list {
        let name = item["path"].as_str()?;
        let i = if let Some(&i) = names.get(name) {
            let f = &files[i];
            if f["fingerprint"] != item["fingerprint"] {
                let retag = prior["files"].as_array()?.iter().any(|old| {
                    old["path"] == name
                        && old["fingerprint"] == item["fingerprint"]
                        && old["durationMs"] == f["durationMs"]
                });
                if !retag {
                    return None;
                }
            }
            i
        } else {
            (*fingerprints.get(item["fingerprint"].as_str()?)?)?
        };
        if std::mem::replace(&mut used[i], true) {
            return None;
        }
        order.push(i);
    }
    Some(order)
}

fn timeline(doc: &Value, tags: &Value, prior: &Value) -> Option<(Vec<usize>, Value, bool)> {
    let order = bind(doc, tags, prior)?;
    let mut offset = 0;
    let mut changed = false;
    let mut files = vec![];
    for (n, &i) in order.iter().enumerate() {
        let item = &doc["files"][n];
        let mut file = tags["files"][i].clone();
        let duration = file["durationMs"].as_i64()?;
        let original_start = file["chapters"][0]["startMs"].as_i64()?;
        changed |= !item.is_null()
            && (item["path"] != file["path"] || item["fingerprint"] != file["fingerprint"]);
        if let Some(chapters) = item["chapters"].as_array() {
            let mut previous = None;
            let mut next = chapters.clone();
            for (j, chapter) in next.iter_mut().enumerate() {
                let start = chapter["startMs"].as_i64()?;
                let end = chapter["endMs"].as_i64()?;
                if start != offset + chapter["fileOffsetMs"].as_i64()?
                    || end < start
                    || end > offset + duration
                    || previous.map_or(start != offset, |last| start <= last)
                {
                    return None;
                }
                previous = Some(start);
                let from_tags = &file["chapters"][j]["title"];
                if chapter.get("title").is_none() {
                    book_sync::set(chapter, "title", from_tags);
                }
            }
            file["chapters"] = json!(next);
        } else {
            for chapter in file["chapters"].as_array_mut()? {
                for key in ["startMs", "endMs"] {
                    chapter[key] = json!(chapter[key].as_i64()? - original_start + offset);
                }
            }
        }
        files.push(file);
        offset += duration;
    }
    Some((order, json!(files), changed))
}

/// Verify recordings and infer chapter title origins before recording a new
/// document baseline. Rechecks and comparisons can precede the next scan.
pub(crate) fn document_timeline(
    value: &Value,
    raw: &Value,
    state: &State,
) -> Option<(Vec<usize>, Value, bool)> {
    let (order, mut files, mut repair) = match timeline(value, raw, &state.tags) {
        Some(layout) => layout,
        // Retain a unique retagged match on a read-only server across later scans.
        None if *value == state.file => timeline(&state.visible, raw, &state.tags)?,
        None => return None,
    };
    for (n, &i) in order.iter().enumerate() {
        let old = &state.file["files"][n];
        let prior = &state.tags["files"][i];
        let same = prior["path"] == raw["files"][i]["path"];
        for (j, chapter) in files[n]["chapters"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let before = &old["chapters"][j]["title"];
            let shown = &state.visible["files"][n]["chapters"][j]["title"];
            let tag = &raw["files"][i]["chapters"][j]["title"];
            let incoming = &mut chapter["title"];
            if !before.is_null()
                && before["source"] == incoming["source"]
                && before["value"] != incoming["value"]
            {
                incoming["source"] = json!("manual");
            } else if before == incoming && shown["source"] == "manual" {
                incoming.clone_from(shown);
            } else if same
                && incoming["source"] == "tags"
                && !tag.is_null()
                && prior["chapters"][j]["title"] != *tag
            {
                incoming.clone_from(tag);
                repair = true;
            }
            if incoming.is_null() {
                book_sync::set(chapter, "title", &Value::Null);
            }
        }
    }
    Some((order, files, repair))
}

fn apply(book: &mut Book, matched: &mut Match<'_>, order: &[usize], files: &Value) {
    let mut original = std::mem::take(&mut book.files);
    let ids = matched.file_ids.clone();
    for (n, &i) in order.iter().enumerate() {
        let mut f = std::mem::take(&mut original[i]);
        matched.file_ids[n] = ids[i];
        f.chapters = files[n]["chapters"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|chapter| {
                let start = chapter["fileOffsetMs"].as_i64().unwrap_or_default();
                Chapter {
                    start,
                    end: start + chapter["endMs"].as_i64().unwrap_or_default()
                        - chapter["startMs"].as_i64().unwrap_or_default(),
                    title: chapter["title"]["value"].as_str().map(str::to_owned),
                }
            })
            .collect();
        book.files.push(f);
    }
}

fn cover(state: &mut State, book: &Book, date: &str, previous: &Value) {
    let hash = book.cover.hash.clone();
    let cover = &mut state.cover;
    if cover.managed.is_some() {
        cover.conflict = hash != cover.managed;
    } else if hash.is_none() {
        cover.conflict = false;
    }
    if !cover.pending
        && !cover.conflict
        && book.cover.source == "folder"
        && let Some(reference) = &book.cover.reference
    {
        let name = reference.rsplit('/').next().unwrap_or_default();
        let incoming = &state.file["cover"];
        if incoming["path"] == name
            && (hash == cover.observed || cover.observed.is_none())
            && (previous != incoming || state.visible["cover"].is_null())
        {
            state.visible["cover"] = incoming.clone();
        } else if hash != cover.observed || state.visible["cover"]["path"] != name {
            state.visible["cover"] = json!({"path":name,"source":"manual","updatedAt":date});
        }
    }
    cover.observed = hash;
}

async fn previous_state(db: &mut SqliteConnection, id: i64) -> sqlx::Result<State> {
    let mut state = State::default();
    if let Some(previous) = book_sync::load(db, id).await? {
        state = previous;
    } else {
        // Preserve a previously archived image's date on the first scan after upgrade.
        state.cover.updated_at = sqlx::query_scalar(
            "SELECT strftime('%Y-%m-%dT%H:%M:%SZ',imported_at,'unixepoch')
                FROM audiobook_imports JOIN audiobooks b ON b.id=book_id
                WHERE book_id=? AND json_extract(b.override_values,'$.cover_hash') IS NOT NULL",
        )
        .bind(id)
        .fetch_optional(&mut *db)
        .await?;
    }
    state.fallback = book_sync::catalog::imported(db, id).await?;
    Ok(state)
}

pub(super) async fn save(
    db: &mut SqliteConnection,
    mut matched: Match<'_>,
    mut book: Book,
    doc: Document,
    date: &str,
    queue: &mut Vec<i64>,
) -> sqlx::Result<()> {
    let raw = tags(&book);
    let mut state = State::default();
    if let Some(old) = matched.previous {
        state = previous_state(db, old.id).await?;
    }
    let publish = Category::AudiobookMetadata.read(db).await? == Destination::Album;
    let mut ambiguous = false;
    let mut layout = None;
    if let Document::Valid { value, .. } = &doc {
        layout = document_timeline(value, &raw, &state);
        ambiguous = layout.is_none();
    }
    let pending = state.pending;
    let repair_allowed = publish && !ambiguous && matches!(&doc, Document::Valid { .. });
    let previous_cover = state.file["cover"].clone();
    if ambiguous {
        state.issue = Some("ambiguous".into());
        state.detail = None;
        state.tags = raw.clone();
        if state.visible.is_null() {
            state.visible = raw.clone();
        }
    } else {
        book_sync::reconcile(&mut state, doc, raw.clone(), publish, date);
    }
    if state.issue.as_deref().is_some_and(|kind| kind != "changed")
        || layout.is_none() && !state.file.is_null()
    {
        layout = timeline(&state.visible, &raw, &Value::Null);
    }
    if let Some((order, files, repair)) = layout {
        book.portable_chapters = true;
        apply(&mut book, &mut matched, &order, &files);
        state.visible["files"] = files;
        state.pending |= repair_allowed && repair;
    } else {
        state.visible["files"] = raw["files"].clone();
    }
    cover(&mut state, &book, date, &previous_cover);
    let id = store::save(db, matched, &book, &state.visible["audiobook"]).await?;
    book_sync::save(db, id, &state).await?;
    if state.pending && !pending && !state.blocked() {
        queue.push(id);
    }
    Ok(())
}
