//! Migrations at open: a snapshot before migrating a database that has some, and a refusal to
//! open a database that a newer melodico migrated.

use std::path::{Path, PathBuf};

use sqlx::migrate::{Migrate, Migrator};
use sqlx::{SqliteConnection, SqlitePool};

use super::FILE;

/// The migrations of `crates/melodico-core/migrations`, built into the binary.
pub(super) static MIGRATOR: Migrator = sqlx::migrate!();

mod sort_keys;

/// Where sqlx records the applied migrations.
const TABLE: &str = "_sqlx_migrations";

/// Applies pending migrations and returns whether this is a fresh database.
pub(super) async fn run(
    pool: &SqlitePool,
    migrator: &Migrator,
    data_dir: &Path,
) -> Result<bool, String> {
    let backups = data_dir.join("backups");
    let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
    conn.ensure_migrations_table(TABLE)
        .await
        .map_err(|e| e.to_string())?;
    let applied = conn
        .list_applied_migrations(TABLE)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(unknown) = applied.iter().find(|m| !migrator.version_exists(m.version)) {
        return Err(format!(
            "{} was migrated by a newer melodico (migration {} is unknown to this version): run that \
             version again, or restore a snapshot from {}",
            data_dir.join(FILE).display(),
            unknown.version,
            backups.display()
        ));
    }
    let pending = migrator.iter().any(|m| {
        m.migration_type.is_up_migration() && applied.iter().all(|a| a.version != m.version)
    });
    if let (true, Some(last)) = (pending, applied.last()) {
        let file = snapshot(&mut conn, &backups, last.version).await?;
        tracing::info!(snapshot = %file.display(), "database saved before migrating");
    }
    // The pool has one connection: give it back before `run` asks for it.
    drop(conn);
    migrator.run(pool).await.map_err(|e| e.to_string())?;
    sort_keys::rewrite(pool)
        .await
        .map_err(|e| format!("sort keys: {e}"))?;
    Ok(applied.is_empty())
}

/// Copies the database to `backups/pre-migration-<version>-<UTC time>.db`.
async fn snapshot(
    conn: &mut SqliteConnection,
    backups: &Path,
    version: i64,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(backups).map_err(|e| format!("{}: {e}", backups.display()))?;
    let now = sqlx::query_scalar!(r#"SELECT strftime('%Y%m%dT%H%M%SZ', 'now') AS "now!: String""#)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| e.to_string())?;
    let name = format!("pre-migration-{version}-{now}.db");
    let file = backups.join(&name);
    // A start that failed in this same second has already saved this state.
    if !file.exists() {
        let target = file
            .to_str()
            .ok_or_else(|| format!("{}: not valid UTF-8", backups.display()))?;
        sqlx::query("VACUUM INTO ?")
            .bind(target)
            .execute(&mut *conn)
            .await
            .map_err(|e| format!("snapshot {}: {e}", file.display()))?;
    }
    // Keep the first snapshot of this version and this one: a migration that fails at every restart
    // leaves two snapshots, not one per restart. The first one is the state before any attempt; a
    // failed migration without a transaction may have changed the database since.
    let prefix = format!("pre-migration-{version}-");
    let entries = std::fs::read_dir(backups).map_err(|e| format!("{}: {e}", backups.display()))?;
    let mut older: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix) && n != name)
                && path.extension().is_some_and(|e| e == "db")
        })
        .collect();
    // The UTC time in the name sorts the snapshots from the oldest.
    older.sort();
    for path in older.iter().skip(1) {
        std::fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(file)
}

#[cfg(test)]
mod tests;
