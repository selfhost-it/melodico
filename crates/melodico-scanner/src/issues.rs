//! Music scan diagnostics stay separate from the counters sent to every user.
//! The walk and the parallel readers share one bounded buffer, locked only on errors.
pub(crate) use melodico_core::library::health::unreadable::{
    IssueCategory as Category, IssuePhase as Phase, MAX_ISSUES,
};
use std::collections::BinaryHeap;
use std::sync::{Arc, Mutex};

use crate::{ScanError, Scope, progress::Observer};
use melodico_core::db::Db;
use melodico_core::library::health::is_relative_path;

use serde::Serialize;

#[derive(Clone, Debug, Default)]
pub(crate) struct Issues(Arc<Mutex<Collected>>);

#[derive(Debug, Default)]
struct Collected {
    total: usize,
    details: BinaryHeap<Issue>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, sqlx::FromRow)]
struct Issue {
    // Includes the parent when a name could not be decoded.
    path: String,
    phase: Phase,
    category: Category,
}

impl Collected {
    // Keep the same bounded sample regardless of which worker finishes first.
    fn keep(&mut self, issue: Issue) {
        if self.details.len() < MAX_ISSUES {
            self.details.push(issue);
        } else if let Some(mut largest) = self.details.peek_mut()
            && issue < *largest
        {
            *largest = issue;
        }
    }
}

impl Issues {
    pub fn record(&self, path: &str, phase: Phase, category: Category) {
        let mut buffer = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        buffer.total += 1;
        buffer.keep(Issue {
            // Keep the scanner's exact relative name for subsequent scoped deletions.
            // The API applies its stricter cross-platform path filter when reading.
            path: if std::path::Path::new(path)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                path.to_owned()
            } else {
                String::new()
            },
            phase,
            category,
        });
    }

    fn take(&self) -> Collected {
        std::mem::take(
            &mut *self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    pub fn extend(&self, other: &Self) {
        let other = other.take();
        if other.total == 0 {
            return;
        }

        let mut buffer = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        buffer.total += other.total;
        for issue in other.details {
            buffer.keep(issue);
        }
    }
}

impl Issues {
    /// Retain the details of other folders first. A small watcher scan must not evict
    /// unrelated findings. If details were lost, only a new full pass can give the all clear.
    pub async fn save(
        self,
        db: &Db,
        scope: &Scope,
        at: i64,
        observer: &dyn Observer,
    ) -> Result<(), ScanError> {
        let batch = self.take();
        let mut details = batch.details.into_sorted_vec();
        let mut tx = db.begin_write().await?;
        let (folders, folder_count) = match scope {
            Scope::Full => (None, 0),
            Scope::Partial(folders) => {
                let sample = folders
                    .iter()
                    .filter(|path| is_relative_path(path))
                    .take(20)
                    .collect::<Vec<_>>();
                (
                    Some(serde_json::to_string(&sample).expect("folder names serialize")),
                    folders.len(),
                )
            }
        };
        let found = i64::try_from(batch.total).unwrap_or(i64::MAX);
        let folder_count = i64::try_from(folder_count).unwrap_or(i64::MAX);
        if unchanged(
            &details,
            &mut tx,
            scope,
            folders.as_deref(),
            folder_count,
            found,
        )
        .await?
        {
            if observer.cancelled() {
                return Err(ScanError::Cancelled);
            }
            return Ok(());
        }
        let (remaining, prior_loss) = match scope {
            Scope::Full => {
                sqlx::query("DELETE FROM scan_issues")
                    .execute(&mut *tx)
                    .await?;
                (MAX_ISSUES, false)
            }
            Scope::Partial(_) => {
                sqlx::query(
                    "DELETE FROM scan_issues WHERE EXISTS (
                     SELECT 1 FROM json_each(?) AS f
                     WHERE scan_issues.path = f.value OR substr(scan_issues.path,1,length(f.value)+1) = f.value || '/')",
                )
                .bind(scope.folders_json())
                .execute(&mut *tx)
                .await?;
                let count = melodico_core::library::health::unreadable::count(&mut tx).await?;
                let prior_loss = sqlx::query_scalar::<_, bool>(
                    "SELECT truncated FROM scan_issue_scope WHERE id=1",
                )
                .fetch_optional(&mut *tx)
                .await?
                .unwrap_or(false);
                (
                    MAX_ISSUES.saturating_sub(usize::try_from(count).unwrap_or(MAX_ISSUES)),
                    prior_loss,
                )
            }
        };
        details.truncate(remaining);
        if !details.is_empty() {
            sqlx::query(
                "INSERT INTO scan_issues(path,phase,category,observed_at)
                         SELECT value->>'$.path',value->>'$.phase',value->>'$.category',?
                         FROM json_each(?)",
            )
            .bind(at)
            .bind(serde_json::to_string(&details).expect("scan issues serialize"))
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "INSERT OR REPLACE INTO scan_issue_scope
                 (id, checked_at, folders, folder_count, found, truncated)
             VALUES (1, ?, ?, ?, ?, ?)",
        )
        .bind(at)
        .bind(folders)
        .bind(folder_count)
        .bind(found)
        .bind(prior_loss || batch.total > remaining)
        .execute(&mut *tx)
        .await?;
        if observer.cancelled() {
            return Err(ScanError::Cancelled);
        }
        tx.commit().await?;
        Ok(())
    }
}

// Compare the bounded multisets, preserving duplicates and timestamps.
async fn unchanged(
    details: &[Issue],
    conn: &mut sqlx::SqliteConnection,
    scope: &Scope,
    folders: Option<&str>,
    folder_count: i64,
    found: i64,
) -> sqlx::Result<bool> {
    let same_scope: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM scan_issue_scope
               WHERE id=1 AND folders IS ? AND folder_count=? AND found=?)",
    )
    .bind(folders)
    .bind(folder_count)
    .bind(found)
    .fetch_one(&mut *conn)
    .await?;
    if !same_scope {
        return Ok(false);
    }
    if found == 0 && scope.is_full() {
        return Ok(true);
    }
    let mut saved = sqlx::query_as::<_, Issue>("SELECT path,phase,category FROM scan_issues")
        .fetch_all(conn)
        .await?;
    let total_saved = saved.len();
    saved.retain(|issue| scope.contains(&issue.path));
    let capacity = MAX_ISSUES.saturating_sub(total_saved - saved.len());
    saved.sort_unstable();
    Ok(saved.iter().eq(details.iter().take(capacity)))
}

#[cfg(test)]
mod tests;
