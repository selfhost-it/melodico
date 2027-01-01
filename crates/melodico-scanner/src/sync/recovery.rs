//! Recheck the file against the original baseline. The database keeps the
//! previous visible values until a conflict resolution succeeds.
use super::{flush, folder, lock, published, write};
use crate::{
    covers,
    portable::{self, Document, State},
};
use melodico_core::{
    collection,
    config::media::Reason,
    db::Db,
    settings::storage::{Category, Destination},
};
use std::path::{Path, PathBuf};
use tokio::task::spawn_blocking;

pub async fn failures(db: &Db) -> sqlx::Result<Vec<(i64, PathBuf, Reason)>> {
    let rows = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT a.id,f.path,json_quote(coalesce(json_extract(d.state,'$.failure'),json_extract(d.state,'$.cover.failure')))
         FROM album_documents d JOIN albums a ON a.id=d.album_id JOIN folders f ON a.folder_id=f.id
         WHERE json_extract(d.state,'$.failure') IS NOT NULL
            OR (json_extract(d.state,'$.cover.pending') AND json_extract(d.state,'$.cover.failure') IS NOT NULL)
         UNION ALL SELECT u.album_id,f.path,u.failure FROM artist_updates u
           JOIN albums a ON a.id=u.album_id AND a.album_artist_id=u.artist_id
           JOIN folders f ON a.folder_id=f.id
           WHERE u.portrait AND NOT u.conflict AND u.failure IS NOT NULL AND a.track_count>0
         UNION ALL SELECT min(a.id),'.melodico/artists/'||s.uuid,s.failure FROM (
            SELECT artist_id,uuid,failure FROM shared_profiles WHERE pending AND NOT conflict
            UNION ALL SELECT artist_id,uuid,failure FROM shared_portraits WHERE pending AND NOT conflict
         ) s JOIN albums a ON a.album_artist_id=s.artist_id WHERE s.failure IS NOT NULL AND a.track_count>0
         GROUP BY s.uuid,s.failure",
    )
    .fetch_all(db.read())
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, path, reason)| {
            (
                id,
                path.into(),
                serde_json::from_str(&reason).unwrap_or(Reason::Io),
            )
        })
        .collect())
}

/// A successful probe retires the access warning only. A changed document
/// still requires a decision and a pending write still needs a successful retry.
pub async fn clear_access_error(db: &Db, album: i64, path: &Path) -> sqlx::Result<()> {
    let _guard = lock(album).await;
    let mut tx = db.begin_write().await?;
    sqlx::query("UPDATE album_documents SET state=json_set(state,'$.failure',NULL,'$.cover.failure',NULL)
        WHERE album_id=? AND (json_extract(state,'$.failure') IS NOT NULL
            OR json_extract(state,'$.cover.failure') IS NOT NULL) AND EXISTS
        (SELECT 1 FROM albums a JOIN folders f ON a.folder_id=f.id WHERE a.id=album_id AND f.path=?)")
        .bind(album).bind(path.to_string_lossy().as_ref()).execute(&mut *tx).await?;
    // A track may be in a disc folder. Clear only failures in the exact
    // folder checked. A renamed or ambiguous track may still need a decision.
    let prefix = if path.as_os_str().is_empty() {
        String::new()
    } else {
        format!("{}/", path.display())
    };
    sqlx::query(
        "UPDATE track_lyrics SET failure=NULL WHERE failure IS NOT NULL AND track_id IN (
        SELECT id FROM tracks WHERE album_id=?1 AND substr(path,1,length(?2))=?2
        AND instr(substr(path,length(?2)+1),'/')=0)",
    )
    .bind(album)
    .bind(prefix)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn pending(db: &Db) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar("SELECT album_id FROM album_documents WHERE json_extract(state,'$.pending')")
        .fetch_all(db.read())
        .await
}

/// Return only the version that can be used as the basis for this decision.
/// When a changed file was observed, persist its comparison for the next request.
pub async fn refresh(db: &Db, root: &Path, id: i64) -> sqlx::Result<Option<State>> {
    let Some(last) = portable::load(db.read().acquire().await?.as_mut(), id).await? else {
        return Ok(None);
    };
    let path = folder(db, id).await?;
    let root = root.to_path_buf();
    let document = spawn_blocking(move || {
        portable::directory(&root, &path).map_or(Document::Unreadable, |dir| portable::read(&dir))
    })
    .await
    .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    let mut tx = db.begin_write().await?;
    let mut next = portable::reconcile(
        Some(&last),
        portable::catalog(&mut tx, id).await?,
        document,
        &std::collections::HashMap::new(),
    );
    crate::artists::recover::protect(&mut tx, id, Some(&last), &mut next).await?;
    if next.pending
        && next.issue.is_none()
        && next.conflicts.is_empty()
        && next.observed_hash != next.baseline_hash
    {
        if let Ok(bytes) = super::encode(&last)
            && next.observed_hash.as_deref() == Some(covers::hash(&bytes).as_str())
        {
            published(&mut next, covers::hash(&bytes));
        } else {
            next.issue = Some("changed".into());
        }
    }
    if last != next {
        if last.visible != next.visible {
            portable::project(&mut tx, id, &next).await?;
        }
        portable::save(&mut tx, id, &next).await?;
    }
    tx.commit().await?;
    Ok(Some(next))
}

pub async fn retry(db: &Db, root: &Path, id: i64) -> sqlx::Result<Option<Reason>> {
    let _guard = lock(id).await;
    if Category::MusicMetadata
        .read(db.read().acquire().await?.as_mut())
        .await?
        == Destination::Data
    {
        return Ok(None);
    }
    if let Some(state) = refresh(db, root, id).await?
        && state.pending
        && state.issue.is_none()
        && state.conflicts.is_empty()
    {
        return flush(db, root, id).await;
    }
    Ok(None)
}

/// Commit user choices only after checking the exact file shown for comparison.
pub async fn apply(
    db: &Db,
    root: &Path,
    id: i64,
    mut state: State,
    destination: Destination,
) -> sqlx::Result<bool> {
    let artist = state.conflicts.iter().any(|p| p.starts_with("/artist/"));
    if artist {
        state.visible["artist"]["updatedAt"] =
            serde_json::json!(jiff::Timestamp::now().to_string());
    }
    let original_root = root.to_path_buf();
    let path = folder(db, id).await?;
    let root = root.to_path_buf();
    let expected = state.observed_hash.clone();
    if destination == Destination::Album {
        let Some(permit) = Category::MusicMetadata.album_permit(db).await? else {
            return Ok(false);
        };
        // The comparison may predate a change to a related destination.
        let current = portable::load(db.read().acquire().await?.as_mut(), id).await?;
        if current
            .as_ref()
            .is_none_or(|saved| saved.references != state.references)
        {
            return Ok(false);
        }
        let Ok(bytes) = collection::encode_album(&state.visible) else {
            return Ok(false);
        };
        let result = spawn_blocking(move || {
            let _permit = permit;
            write(&root, &path, &bytes, expected.as_deref())
        })
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        let hash = match result {
            Ok(hash) => hash,
            Err(error) => {
                // Keep the unresolved comparison and its visible values intact.
                if error.kind() != std::io::ErrorKind::AlreadyExists {
                    let mut tx = db.begin_write().await?;
                    if let Some(mut before) = portable::load(&mut tx, id).await?
                        && Category::MusicMetadata.read(&mut tx).await? == Destination::Album
                    {
                        before.failure = Some(super::reason(&error));
                        portable::save(&mut tx, id, &before).await?;
                    }
                    tx.commit().await?;
                }
                return Ok(false);
            }
        };
        state.repair_version = None;
        state.patch = portable::Patch::Full;
        published(&mut state, hash);
    } else {
        // A catalog-only decision has no conditional write to catch external edits.
        // Recheck the file, including its absence for a removed document.
        let observed = expected.clone();
        let same = spawn_blocking(move || {
            let Ok(dir) = portable::directory(&root, &path) else {
                return false;
            };
            match portable::read(&dir) {
                Document::Missing => observed.is_none(),
                Document::Valid { hash, .. } => observed.as_ref() == Some(&hash),
                _ => false,
            }
        })
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        if !same {
            return Ok(false);
        }
        state.pending = false;
        state.failure = None;
        state.baseline_hash = expected;
    }
    state.conflicts.clear();
    state.alternatives.clear();
    state.issue = None;
    state.detail = None;
    let mut tx = db.begin_write().await?;
    portable::project(&mut tx, id, &state).await?;
    if artist {
        crate::artists::recover::resolved(&mut tx, id, &state).await?;
    }
    // A portrait-only scan can run before the next document scan. Its
    // comparison must already see the profile accepted in this decision.
    if !state.keep_database {
        crate::artists::recover::observe(&mut tx, id, &state).await?;
    }
    portable::save(&mut tx, id, &state).await?;
    tx.commit().await?;
    if artist {
        crate::artists::background(db, Some(&original_root), None, None);
    }
    Ok(true)
}

pub async fn scheduled(db: &Db, id: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT triggered_by='schedule' FROM jobs WHERE id=?")
        .bind(id)
        .fetch_one(db.read())
        .await
}
