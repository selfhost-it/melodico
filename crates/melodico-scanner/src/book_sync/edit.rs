use super::{GATE, State, catalog, flush, now, project, set, snapshot, write};
use melodico_core::{
    books::import::{self, Applied, CoverChoice, Plan},
    db::Db,
    library::Error,
    settings::storage::{Category, Destination},
};
use serde_json::{Value, json};
use sqlx::SqliteConnection;
use std::path::Path;

pub async fn authorized(tx: &mut SqliteConnection, user: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM users WHERE id=? AND role='admin'
        AND lib_audiobooks AND disabled=0)",
    )
    .bind(user)
    .fetch_one(tx)
    .await
}

async fn edit(
    tx: &mut SqliteConnection,
    id: i64,
    mut state: State,
    cover: &CoverChoice,
    archived_hash: Option<&str>,
) -> sqlx::Result<()> {
    let date = now(tx).await?;
    let fields = &mut state.visible["audiobook"];
    let prior = fields.clone();
    for (key, value) in prior.as_object().into_iter().flatten() {
        if value["source"] == "openlibrary" {
            let tag = &state.tags["audiobook"][key];
            set(fields, key, tag);
            state.local.insert(key.clone(), tag.clone());
        }
    }
    state.fallback = catalog::imported(tx, id).await?;
    for (key, value) in state.fallback.as_object().into_iter().flatten() {
        if fields[key]["source"] != "manual" {
            set(fields, key, value);
            state.local.insert(key.clone(), value.clone());
        }
    }
    if *fields != prior {
        fields["updatedAt"] = json!(date);
    }
    let images = Category::AudiobookCovers.read(tx).await? == Destination::Album;
    match cover {
        CoverChoice::Imported(image) => {
            if archived_hash != Some(image.hash.as_str()) || state.cover.updated_at.is_none() {
                state.cover.updated_at = Some(date.clone());
            }
            state.cover.pending = images;
            state.cover.failure = None;
        }
        CoverChoice::Files => {
            state.cover.pending = images && state.cover.managed.is_some();
            state.cover.failure = None;
            if state.cover.managed.is_some() {
                set(&mut state.visible, "cover", &Value::Null);
            } else {
                state.cover.conflict = false;
            }
        }
        _ => {}
    }
    state.pending = Category::AudiobookMetadata.read(tx).await? == Destination::Album;
    if !state.pending {
        state.failure = None;
    }
    project(tx, id, &state).await
}

pub async fn apply(
    db: &Db,
    root: Option<&Path>,
    data: &Path,
    plan: &Plan<'_>,
) -> Result<Option<(Applied, String)>, Error> {
    let _guard = GATE.lock().await;
    let _settings = db.transfer_gate.lock().await;
    let mut tx = db.begin_write().await?;
    if !authorized(&mut tx, plan.user_id).await? {
        return Ok(None);
    }
    let mut state = snapshot(&mut tx, plan.book_id).await?;
    let archived = sqlx::query_scalar::<_, Option<String>>(
        "SELECT json_extract(override_values,'$.cover_hash') FROM audiobooks WHERE id=?",
    )
    .bind(plan.book_id)
    .fetch_one(&mut *tx)
    .await?;
    let result = import::apply_on(&mut tx, plan).await?;
    // Two administrators can confirm the same selection in the same second.
    let revision: String = sqlx::query_scalar("SELECT lower(hex(randomblob(16)))")
        .fetch_one(&mut *tx)
        .await?;
    state.import_revision = Some(revision.clone());
    edit(
        &mut tx,
        plan.book_id,
        state,
        &plan.cover,
        archived.as_deref(),
    )
    .await?;
    tx.commit().await?;
    if let Some(root) = root {
        write::cover(db, root, data, plan.book_id).await?;
        flush(db, root, plan.book_id).await?;
    }
    Ok(Some((result, revision)))
}

pub enum Undo {
    Done,
    Forbidden,
    Stale,
}

pub async fn undo(
    db: &Db,
    root: Option<&Path>,
    data: &Path,
    id: i64,
    user: i64,
    revision: &str,
) -> Result<Undo, Error> {
    let _guard = GATE.lock().await;
    let _settings = db.transfer_gate.lock().await;
    let mut tx = db.begin_write().await?;
    if !authorized(&mut tx, user).await? {
        return Ok(Undo::Forbidden);
    }
    let mut state = snapshot(&mut tx, id).await?;
    if state.import_revision.take().as_deref() != Some(revision) {
        return Ok(Undo::Stale);
    }
    let result = sqlx::query("DELETE FROM audiobook_imports WHERE book_id=?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if result.rows_affected() == 0 {
        return Ok(Undo::Stale);
    }
    sqlx::query("UPDATE audiobooks SET override_values='{}' WHERE id=? AND missing_since IS NULL")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    state.fallback = json!({});
    edit(&mut tx, id, state, &CoverChoice::Files, None).await?;
    tx.commit().await?;
    if let Some(root) = root {
        write::cover(db, root, data, id).await?;
        flush(db, root, id).await?;
    }
    Ok(Undo::Done)
}
