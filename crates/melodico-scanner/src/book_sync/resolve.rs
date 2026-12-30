use super::{State, edit, project, read, save, write};
use crate::portable::Document;
use melodico_core::{db::Db, settings::storage::Destination};
use std::path::Path;

/// Caller holds both book and destination guards. A stale choice never
/// acknowledges a new document or replaces a different recording.
pub async fn resolve(
    db: &Db,
    root: &Path,
    id: i64,
    user: i64,
    mut state: State,
    destination: Destination,
    restore: bool,
) -> sqlx::Result<bool> {
    if !edit::authorized(db.read().acquire().await?.as_mut(), user).await? {
        return Ok(false);
    }
    state.issue = None;
    state.detail = None;
    state.conflicts.clear();
    state.baseline.clone_from(&state.observed);
    state.failure = None;
    state.pending = false;
    if destination == Destination::Album {
        if !write::publish_document(db, root, id, &mut state).await? {
            if state.failure.is_some() {
                let mut conn = db.write().acquire().await?;
                if let Some(mut pending) = super::load(&mut conn, id).await? {
                    pending.failure = state.failure;
                    save(&mut conn, id, &pending).await?;
                }
            }
            return Ok(false);
        }
    } else {
        let path = write::folder(db, id).await?;
        let recordings = state.tags["files"].clone();
        let observed = state.observed.clone();
        let root = root.to_owned();
        let same = tokio::task::spawn_blocking(move || {
            if write::verify(&root, &path, &recordings).is_err() {
                return false;
            }
            match read(&root, &path) {
                Document::Missing => observed.is_none(),
                Document::Valid { hash, .. } => Some(&hash) == observed.as_ref(),
                _ => false,
            }
        })
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        if !same {
            return Ok(false);
        }
    }
    let mut tx = db.begin_write().await?;
    if restore {
        state.import_revision = None;
        crate::audiobooks::project_timeline(&mut tx, id, &state.visible["files"]).await?;
        sqlx::query("DELETE FROM audiobook_imports WHERE book_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE audiobooks SET override_values=json_remove(override_values,'$.year','$.authors','$.description') WHERE id=?")
            .bind(id).execute(&mut *tx).await?;
    }
    project(&mut tx, id, &state).await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn comparison(db: &Db, root: &Path, id: i64) -> sqlx::Result<Option<State>> {
    match write::refresh(db, root, id).await {
        Ok(state) => Ok(Some(state)),
        Err(sqlx::Error::RowNotFound) => Ok(None),
        Err(e) => Err(e),
    }
}
