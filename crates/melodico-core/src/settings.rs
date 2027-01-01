//! The `settings` table: one JSON value per key. The settings page writes them; the code
//! that uses each one reads it where it needs it, so a change applies without a restart.

mod references;
pub mod storage;
pub use references::References;

use crate::db::Db;

/// Reads the JSON value of a single setting. A missing key uses its caller's default.
pub async fn value(db: &Db, key: &str) -> sqlx::Result<Option<String>> {
    value_on(db.read().acquire().await?.as_mut(), key).await
}

/// Read a setting on the caller's connection, for example as part of a snapshot.
pub async fn value_on(
    connection: &mut sqlx::SqliteConnection,
    key: &str,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", key)
        .fetch_optional(connection)
        .await
}

/// Writes `values`, `(key, JSON value)`, in one transaction.
pub async fn save(db: &Db, values: &[(&str, String)]) -> sqlx::Result<()> {
    // Wait for authorized file writes before taking the SQLite writer. A later
    // file write must check its destination after these changes have committed.
    let _exclusive = if values.iter().any(|(key, _)| key.starts_with("storage.")) {
        Some(exclusive(db).await)
    } else {
        None
    };
    let mut tx = db.begin_write().await?;
    save_on(&mut tx, values).await?;
    tx.commit().await
}

/// Obtain before starting the transaction that changes a storage destination.
pub async fn exclusive(
    db: &Db,
) -> (
    tokio::sync::MutexGuard<'_, ()>,
    tokio::sync::RwLockWriteGuard<'_, ()>,
) {
    (
        db.transfer_gate.lock().await,
        db.storage_writes.write().await,
    )
}

/// Save settings in the same transaction as the job that will use them.
/// The caller holds the exclusive guard for any storage changes.
pub async fn save_on(
    tx: &mut sqlx::SqliteConnection,
    values: &[(&str, String)],
) -> sqlx::Result<()> {
    for (key, value) in values {
        sqlx::query!(
            "INSERT INTO settings (key, value) VALUES (?, ?)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = unixepoch()",
            key,
            value
        )
        .execute(&mut *tx)
        .await?;
    }
    // A deliberate switch to internal storage retires queued publications. Keep
    // the local field edits and the last observed document for later comparisons.
    let disabled = |name: &str| {
        values
            .iter()
            .any(|(key, value)| *key == name && value == "\"data\"")
    };
    let metadata = disabled("storage.music.metadata");
    let covers = disabled("storage.music.covers");
    let lyrics = disabled("storage.music.lyrics");
    let profiles = disabled("storage.music.artist_metadata");
    let portraits = disabled("storage.music.artist_photos");
    if profiles {
        sqlx::query("UPDATE shared_profiles SET pending=0,failure=NULL WHERE pending")
            .execute(&mut *tx)
            .await?;
    }
    if portraits {
        sqlx::query("UPDATE shared_portraits SET pending=0,failure=NULL,conflict=0 WHERE pending OR failure IS NOT NULL")
            .execute(&mut *tx).await?;
    }
    references::retire(tx, metadata || lyrics, metadata || covers).await?;
    if metadata {
        sqlx::query("UPDATE album_documents SET state=json_set(state,'$.pending',json('false'),'$.failure',NULL,'$.export_recordings',NULL,
            '$.baseline_hash',json_extract(state,'$.observed_hash')) WHERE json_extract(state,'$.pending') OR json_extract(state,'$.failure') IS NOT NULL")
            .execute(&mut *tx).await?;
    }
    if covers {
        sqlx::query("UPDATE album_documents SET state=json_set(state,'$.cover.pending',json('false'),'$.cover.failure',NULL)
            WHERE json_extract(state,'$.cover.pending')").execute(&mut *tx).await?;
    }
    if lyrics {
        sqlx::query("UPDATE track_lyrics SET pending=0, failure=NULL, issue=NULLIF(issue,'lyrics_pending') WHERE pending=1")
            .execute(&mut *tx).await?;
    }
    let book_metadata = disabled("storage.audiobooks.metadata");
    let book_covers = disabled("storage.audiobooks.covers");
    if book_metadata {
        sqlx::query("UPDATE book_documents SET state=json_set(state,'$.pending',json('false'),'$.failure',NULL,
            '$.baseline',json_extract(state,'$.observed')) WHERE json_extract(state,'$.pending') OR json_extract(state,'$.failure') IS NOT NULL")
            .execute(&mut *tx).await?;
    }
    if book_covers {
        sqlx::query("UPDATE book_documents SET state=json_set(state,'$.cover.pending',json('false'),'$.cover.failure',NULL)
            WHERE json_extract(state,'$.cover.pending')").execute(&mut *tx).await?;
    }
    for (disabled, category, parts) in [
        (book_metadata, "audiobook_metadata", r#"["book_metadata"]"#),
        (book_covers, "audiobook_covers", r#"["book_cover"]"#),
        (profiles, "artist_metadata", r#"["artist_metadata"]"#),
        (portraits, "artist_photos", r#"["artist_photos"]"#),
        (metadata, "music_metadata", r#"["metadata"]"#),
        (covers, "music_covers", r#"["cover","portrait"]"#),
        (lyrics, "music_lyrics", r#"["lyrics"]"#),
    ] {
        if disabled {
            sqlx::query(
                "UPDATE collection_transfer SET categories=(SELECT json_group_array(value)
                FROM json_each(categories) WHERE value<>?)",
            )
            .bind(category)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "UPDATE collection_failures SET categories=(SELECT json_group_array(value)
                FROM json_each(categories) WHERE value<>?)",
            )
            .bind(category)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "DELETE FROM collection_failures WHERE kind IN (SELECT value FROM json_each(?))",
            )
            .bind(parts)
            .execute(&mut *tx)
            .await?;
        }
    }
    Ok(())
}
