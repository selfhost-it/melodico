//! Audiobook folder snapshots. Private SQLite state holds the last successful observation,
//! corrections and pending operations separately from the public document.
mod access;
pub use access::{clear_access_error, failures, queued, results, saves};
pub(crate) mod catalog;
mod edit;
mod reconcile;
mod resolve;
pub use resolve::{comparison, resolve};
pub(crate) mod write;
pub(crate) use catalog::{field, snapshot};
pub use edit::{Undo, apply, undo};
pub(crate) use reconcile::reconcile;
pub use write::{flush, refresh, retry};

use crate::portable::{self, Document};
use melodico_core::{collection, config::media::Reason};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{SqliteConnection, types::Json};
use std::{collections::BTreeMap, path::Path};
use tokio::sync::Mutex;

// Serialize local publication against the short, final catalog reconciliation.
// Audio analysis and provider calls run outside this critical section.
pub static GATE: Mutex<()> = Mutex::const_new(());

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cover {
    pub managed: Option<String>,
    pub observed: Option<String>,
    pub updated_at: Option<String>,
    pub pending: bool,
    pub conflict: bool,
    pub failure: Option<Reason>,
}

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub tags: Value,
    pub visible: Value,
    pub file: Value,
    pub fallback: Value,
    pub local: BTreeMap<String, Value>,
    pub conflicts: BTreeMap<String, Value>,
    pub baseline: Option<String>,
    pub observed: Option<String>,
    pub pending: bool,
    pub failure: Option<Reason>,
    pub issue: Option<String>,
    pub detail: Option<String>,
    pub cover: Cover,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_revision: Option<String>,
}

impl State {
    pub fn published(&mut self, hash: String) {
        self.file = self.visible.clone();
        self.baseline = Some(hash.clone());
        self.observed = Some(hash);
        self.pending = false;
        self.failure = None;
        self.local.clear();
        self.conflicts.clear();
        self.issue = None;
        self.detail = None;
    }

    pub fn blocked(&self) -> bool {
        self.issue.is_some() || !self.conflicts.is_empty()
    }
}

pub(crate) fn read(root: &Path, folder: &Path) -> Document {
    portable::directory(root, folder).map_or(Document::Unreadable, |dir| {
        portable::read_with(&dir, collection::read_audiobook)
    })
}

pub async fn load(conn: &mut SqliteConnection, id: i64) -> sqlx::Result<Option<State>> {
    Ok(
        sqlx::query_scalar::<_, Json<State>>("SELECT state FROM book_documents WHERE book_id=?")
            .bind(id)
            .fetch_optional(conn)
            .await?
            .map(|s| s.0),
    )
}

pub async fn save(conn: &mut SqliteConnection, id: i64, state: &State) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO book_documents(book_id,state) VALUES(?,?)
        ON CONFLICT(book_id) DO UPDATE SET state=excluded.state WHERE state<>excluded.state",
    )
    .bind(id)
    .bind(Json(state))
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn project(conn: &mut SqliteConnection, id: i64, state: &State) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE audiobooks SET title=coalesce(json_extract(?1,'$.title.value'),title),
        authors=coalesce(json_extract(?1,'$.authors.value'),'[]'),
        narrators=coalesce(json_extract(?1,'$.narrators.value'),'[]'),
        year=json_extract(?1,'$.year.value'),description=json_extract(?1,'$.description.value'),
        genre=json_extract(?1,'$.genres.value[0]'),series=json_extract(?1,'$.series.value'),
        series_index=json_extract(?1,'$.seriesIndex.value') WHERE id=?2 AND missing_since IS NULL",
    )
    .bind(Json(&state.visible["audiobook"]))
    .bind(id)
    .execute(&mut *conn)
    .await?;
    save(conn, id, state).await
}

pub(crate) fn set(object: &mut Value, key: &str, value: &Value) {
    if value.is_null() {
        if let Some(fields) = object.as_object_mut() {
            fields.remove(key);
        }
    } else {
        object[key] = value.clone();
    }
}

pub(crate) async fn now(conn: &mut SqliteConnection) -> sqlx::Result<String> {
    sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')")
        .fetch_one(conn)
        .await
}

pub(crate) fn document(book: Value, files: Value) -> Value {
    let mut doc = json!({"format":"melodico","schemaVersion":collection::AUDIOBOOK_VERSION,"type":"audiobook"});
    doc["audiobook"] = book;
    if files.as_array().is_some_and(|files| !files.is_empty()) {
        doc["files"] = files;
    }
    doc
}

#[cfg(test)]
mod tests;
