//! The sort keys of the library written again with [`sort_key`] after migration 0023:
//! SQLite cannot fold accents, so this runs in Rust at each start while the table that migration
//! creates, `sort_keys_pending`, exists. The same transaction drops it, so a start stopped or failed
//! before the end tries again at the next one.

use sqlx::SqlitePool;

use crate::search::sort_key;

/// The names of each table and the update of their sort key.
const TABLES: [(&str, &str); 3] = [
    (
        "SELECT id, name FROM artists",
        "UPDATE artists SET sort_name = ?1 WHERE id = ?2 AND sort_name IS NOT ?1",
    ),
    (
        "SELECT id, title FROM albums",
        "UPDATE albums SET sort_title = ?1 WHERE id = ?2 AND sort_title IS NOT ?1",
    ),
    (
        "SELECT id, title FROM tracks",
        "UPDATE tracks SET sort_title = ?1 WHERE id = ?2 AND sort_title IS NOT ?1",
    ),
];

/// Writes every sort key from its name, and the sort titles that an import keeps in the overrides,
/// in one transaction, if migration 0023 asks for it. The transaction takes the write lock at once,
/// as those of [`Db::begin_write`](crate::db::Db::begin_write): it reads first.
pub(super) async fn rewrite(pool: &SqlitePool) -> sqlx::Result<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let pending: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name = 'sort_keys_pending')",
    )
    .fetch_one(&mut *tx)
    .await?;
    if !pending {
        return Ok(());
    }
    for (select, update) in TABLES {
        let rows: Vec<(i64, String)> = sqlx::query_as(select).fetch_all(&mut *tx).await?;
        for (id, name) in rows {
            sqlx::query(update)
                .bind(sort_key(&name))
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
    }
    // The title of an import overrides the title of the files, and its sort title too.
    for update in [
        "UPDATE albums SET override_values = json_set(override_values, '$.sort_title', sort_title)
         WHERE json_extract(override_values, '$.sort_title') IS NOT NULL",
        "UPDATE tracks SET override_values = json_set(override_values, '$.sort_title', sort_title)
         WHERE json_extract(override_values, '$.sort_title') IS NOT NULL",
    ] {
        sqlx::query(update).execute(&mut *tx).await?;
    }
    sqlx::query("DROP TABLE sort_keys_pending")
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
