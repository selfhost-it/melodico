//! A document may contain work from several independent destinations.
//! Remember the previous references until publication. Revoking a destination
//! cancels only its own changes, even when the document is still queued.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::SqliteConnection;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct References {
    pub lyrics: BTreeMap<i64, Value>,
    pub cover: Option<PreviousCover>,
    pub photo: Option<PreviousCover>,
    pub standalone: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviousCover {
    value: Value,
}

impl References {
    pub fn remember_cover(&mut self, old: &Value) {
        self.cover
            .get_or_insert_with(|| PreviousCover { value: old.clone() });
    }

    pub fn remember_photo(&mut self, old: &Value) {
        self.photo
            .get_or_insert_with(|| PreviousCover { value: old.clone() });
    }

    pub fn is_empty(&self) -> bool {
        self.lyrics.is_empty() && self.cover.is_none() && self.photo.is_none()
    }

    /// Returns true if this was the only reason for publishing the document.
    pub fn retire(&mut self, visible: &mut Value, ids: &[i64], lyrics: bool, cover: bool) -> bool {
        if lyrics && !self.lyrics.is_empty() {
            for (index, id) in ids.iter().enumerate() {
                if let Some(previous) = self.lyrics.remove(id)
                    && let Some(track) = visible["tracks"].get_mut(index)
                {
                    restore(track, "lyrics", previous);
                }
            }
            self.lyrics.clear();
        }
        if cover && let Some(previous) = self.cover.take() {
            restore(visible, "cover", previous.value);
        }
        if cover && let Some(previous) = self.photo.take() {
            restore(&mut visible["artist"], "photo", previous.value);
        }
        self.standalone && self.is_empty()
    }
}

fn restore(component: &mut Value, key: &str, old: Value) {
    if let Some(obj) = component.as_object_mut() {
        if old.is_null() {
            obj.remove(key);
        } else {
            obj.insert(key.into(), old);
        }
    }
}

#[derive(Deserialize)]
struct Queued {
    ids: Vec<i64>,
    references: References,
}

pub(super) async fn retire(
    db: &mut SqliteConnection,
    lyrics: bool,
    covers: bool,
) -> sqlx::Result<()> {
    if !lyrics && !covers {
        return Ok(());
    }
    let rows = sqlx::query_as::<_, (i64, String)>(
        "SELECT album_id,state FROM album_documents
        WHERE json_extract(state,'$.references') IS NOT NULL AND json_extract(state,'$.pending')",
    )
    .fetch_all(&mut *db)
    .await?;
    for (id, raw) in rows {
        let mut queued: Queued =
            serde_json::from_str(&raw).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        let mut state: Value =
            serde_json::from_str(&raw).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        if queued
            .references
            .retire(&mut state["visible"], &queued.ids, lyrics, covers)
        {
            state["pending"] = Value::Bool(false);
            state["failure"] = Value::Null;
        }
        state["references"] = serde_json::to_value(queued.references)
            .map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
        sqlx::query("UPDATE album_documents SET state=? WHERE album_id=?")
            .bind(state.to_string())
            .bind(id)
            .execute(&mut *db)
            .await?;
    }
    Ok(())
}
