//! The `settings` table: one JSON value per key. The settings page writes them; the code
//! that uses each one reads it where it needs it, so a change applies without a restart.

use crate::db::Db;

/// Reads the JSON value of a single setting. A missing key uses its caller's default.
pub async fn value(db: &Db, key: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", key)
        .fetch_optional(db.read())
        .await
}

/// Writes `values`, `(key, JSON value)`, in one transaction.
pub async fn save(db: &Db, values: &[(&str, String)]) -> sqlx::Result<()> {
    let mut tx = db.begin_write().await?;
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
    tx.commit().await
}
