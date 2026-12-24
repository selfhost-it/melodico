//! What changed since the last scan: the files found against the tracks the database
//! knows, in four sets: unchanged, changed, new and missing.

use std::collections::HashMap;
use std::hash::BuildHasher;

use melodico_core::db::Db;

use crate::Scope;
use crate::walk::Found;

/// A track the database knows, by its path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    pub id: i64,
    pub size: i64,
    pub mtime: i64,
    /// Missing since an earlier scan.
    pub missing: bool,
}

/// The four sets.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Same path, size and time: nothing to read.
    pub unchanged: usize,
    /// Same path with another size or time, or a missing track back at its path: the track id
    /// and the file.
    pub changed: Vec<(i64, Found)>,
    /// Paths the database does not know.
    pub new: Vec<Found>,
    /// Tracks present until now whose file is gone.
    pub missing: Vec<i64>,
}

struct Track {
    id: i64,
    path: String,
    file_size: i64,
    file_mtime: i64,
    missing: bool,
}

fn by_path(rows: Vec<Track>) -> HashMap<String, Known> {
    rows.into_iter()
        .map(|r| {
            let known = Known {
                id: r.id,
                size: r.file_size,
                mtime: r.file_mtime,
                missing: r.missing,
            };
            (r.path, known)
        })
        .collect()
}

/// Every track of the database, by path.
pub async fn known(db: &Db) -> Result<HashMap<String, Known>, sqlx::Error> {
    let rows = sqlx::query_as!(
        Track,
        r#"SELECT id AS "id!", path, file_size, file_mtime,
                  missing_since IS NOT NULL AS "missing!: bool"
           FROM tracks"#
    )
    .fetch_all(db.read())
    .await?;
    Ok(by_path(rows))
}

/// The paths to classify and the global facts needed by the guard and move detection.
pub(crate) struct Snapshot {
    pub paths: HashMap<String, Known>,
    pub was_missing: Vec<i64>,
    pub present: usize,
    pub outside: usize,
}

pub(crate) async fn snapshot(db: &Db, scope: &Scope) -> sqlx::Result<Snapshot> {
    let Some(folders) = scope.folders_json() else {
        let paths = known(db).await?;
        let was_missing: Vec<_> = paths.values().filter(|k| k.missing).map(|k| k.id).collect();
        return Ok(Snapshot {
            present: paths.len() - was_missing.len(),
            paths,
            was_missing,
            outside: 0,
        });
    };

    // Keep all three reads on one snapshot. A move can start outside the folders walked.
    let mut tx = db.read().begin().await?;
    let total = sqlx::query_scalar!("SELECT COUNT(*) FROM tracks")
        .fetch_one(&mut *tx)
        .await?;
    let was_missing =
        sqlx::query_scalar!(r#"SELECT id AS "id!" FROM tracks WHERE missing_since IS NOT NULL"#)
            .fetch_all(&mut *tx)
            .await?;
    // Drive both lookups from each folder. In binary order its descendants form the range
    // [folder + "/", folder + "0"). Also match the path itself, as Scope::contains does.
    let rows = sqlx::query_as!(
        Track,
        r#"SELECT t.id AS "id!", t.path, t.file_size, t.file_mtime,
                  t.missing_since IS NOT NULL AS "missing!: bool"
           FROM json_each(?) AS d CROSS JOIN tracks AS t
           WHERE t.path = d.value OR (t.path >= d.value || '/' AND t.path < d.value || '0')"#,
        folders
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let paths = by_path(rows);
    let present = usize::try_from(total).expect("track count fits usize") - was_missing.len();
    let outside = present - paths.values().filter(|k| !k.missing).count();
    Ok(Snapshot {
        paths,
        was_missing,
        present,
        outside,
    })
}

/// Sorts `files` against `known`. A known track under an unreadable path (see
/// [`crate::walk::Walk::unreadable`]) is not missing.
pub fn classify<S: BuildHasher>(
    files: Vec<Found>,
    mut known: HashMap<String, Known, S>,
    unreadable: &[String],
) -> Changes {
    let mut changes = Changes::default();
    for file in files {
        match known.remove(&file.path) {
            Some(k) if !k.missing && same(k.size, file.size) && k.mtime == file.mtime => {
                changes.unchanged += 1;
            }
            Some(k) => changes.changed.push((k.id, file)),
            None => changes.new.push(file),
        }
    }
    changes.missing = known
        .into_iter()
        .filter(|(path, k)| !k.missing && !unreadable.iter().any(|dir| is_under(path, dir)))
        .map(|(_, k)| k.id)
        .collect();
    changes.missing.sort_unstable();
    changes
}

fn same(stored: i64, size: u64) -> bool {
    u64::try_from(stored).is_ok_and(|stored| stored == size)
}

/// True if `path` is `dir` or inside it; `""` is the music folder.
pub(crate) fn is_under(path: &str, dir: &str) -> bool {
    dir.is_empty()
        || path
            .strip_prefix(dir)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

#[cfg(test)]
mod tests;
