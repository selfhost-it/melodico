//! Private, shared alert history. A revision identifies a single incident.
//! Exported documents never contain dismissals or server identifiers.
mod books;
mod music;
pub mod recordings;
mod snapshot;

use melodico_core::{
    config::media::{MediaRoot, Reason},
    db::Db,
};
use serde::{Deserialize, Serialize};
use sqlx::{SqliteConnection, types::Json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct EditionStats {
    tracks: usize,
    discs: usize,
    duration_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SyncIssue {
    pub id: i64,
    pub library: MediaRoot,
    #[schema(required = true)]
    pub work_id: Option<i64>,
    pub title: String,
    pub creator: String,
    pub folder: String,
    pub kind: String,
    pub category: String,
    #[schema(required = true)]
    pub detail: Option<String>,
    #[schema(required = true)]
    pub reason: Option<Reason>,
    /// Only same-path pairs that can actually be reviewed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracks: Option<usize>,
    pub pending: usize,
    pub detected_at: i64,
    #[schema(required = true)]
    pub ignored_at: Option<i64>,
    #[schema(required = true)]
    pub resolved_at: Option<i64>,
    #[schema(required = true)]
    pub before: Option<EditionStats>,
    #[schema(required = true)]
    pub after: Option<EditionStats>,
}

#[derive(Default, Serialize, utoipa::ToSchema)]
pub struct SyncIssues {
    pub open: i64,
    pub ignored: i64,
    pub resolved: i64,
    pub items: Vec<SyncIssue>,
}

#[derive(Default, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum IssueState {
    #[default]
    Open,
    Ignored,
    Resolved,
}

impl IssueState {
    fn index(&self) -> i32 {
        match self {
            Self::Open => 0,
            Self::Ignored => 1,
            Self::Resolved => 2,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Access {
    pub root: MediaRoot,
    pub reason: Option<Reason>,
}

impl Access {
    fn name(self) -> &'static str {
        match self.root {
            MediaRoot::Music => "music",
            MediaRoot::Audiobooks => "audiobooks",
        }
    }
}

type Current = BTreeMap<String, (String, SyncIssue)>;

struct Record {
    item: SyncIssue,
    revision: String,
}

fn libraries(allowed: &[Access]) -> Json<Vec<&'static str>> {
    Json(allowed.iter().map(|a| a.name()).collect())
}

/// Expire history by resolution time, even on servers where nobody opens Settings.
pub(crate) async fn expire_resolved(
    conn: &mut SqliteConnection,
    library: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "DELETE FROM sync_issues WHERE library=? AND resolved_at IS NOT NULL
         AND resolved_at <= unixepoch('now','-30 days')",
    )
    .bind(library)
    .execute(conn)
    .await?;
    Ok(())
}

/// A recording can lose and regain a competing sidecar name between two
/// visits to Settings, even if neither recording has a cached transcript.
pub(crate) async fn after_scan(db: &Db) -> sqlx::Result<()> {
    sqlx::query("UPDATE sync_issues SET resolved_at=unixepoch()
        WHERE library='music' AND resolved_at IS NULL AND slot GLOB 'lyrics:*'
        AND json_extract(summary,'$.kind')='lyrics_ambiguous'
        AND NOT EXISTS (SELECT 1 FROM lyrics_ambiguous WHERE id=cast(substr(sync_issues.slot,8) AS INTEGER))")
        .execute(db.write()).await?;
    Ok(())
}

fn blocks_metadata(kind: &str) -> bool {
    matches!(
        kind,
        "changed" | "missing" | "edition" | "ambiguous" | "conflict"
    )
}

impl crate::portable::State {
    /// The document has priority over individual fields when both need a decision.
    pub fn metadata_conflict(&self) -> Option<&str> {
        self.issue
            .as_deref()
            .filter(|kind| blocks_metadata(kind))
            .or_else(|| (!self.conflicts.is_empty()).then_some("conflict"))
    }
}

/// Active metadata decisions for one album, including ignored ones. The document
/// and field slots are unique among unresolved notifications of a library.
pub async fn album_decisions(
    db: &Db,
    allowed: &[Access],
    id: i64,
    offset: u32,
    limit: u32,
) -> sqlx::Result<SyncIssues> {
    let mut result = SyncIssues::default();
    let Some(access) = allowed.iter().find(|a| a.root == MediaRoot::Music) else {
        return Ok(result);
    };
    snapshot::refresh(db, std::slice::from_ref(access)).await?;
    let rows = sqlx::query_as::<_, (i64, Json<SyncIssue>, i64, Option<i64>)>(
        "SELECT id,summary,detected_at,ignored_at FROM sync_issues
             WHERE library='music' AND resolved_at IS NULL
             AND slot IN ('document:' || ?1,'conflict:' || ?1)
             ORDER BY slot DESC",
    )
    .bind(id)
    .fetch_all(db.read())
    .await?;
    for (id, Json(item), detected_at, ignored_at) in rows {
        if !blocks_metadata(&item.kind) {
            continue;
        }
        if ignored_at.is_some() {
            result.ignored += 1;
        } else {
            result.open += 1;
        }
        result.items.push(SyncIssue {
            id,
            detected_at,
            ignored_at,
            ..item
        });
    }
    result.items = result
        .items
        .into_iter()
        .skip(offset as usize)
        .take(limit as usize)
        .collect();
    Ok(result)
}

pub async fn list(
    db: &Db,
    allowed: &[Access],
    state: IssueState,
    offset: u32,
    limit: u32,
) -> sqlx::Result<SyncIssues> {
    snapshot::refresh(db, allowed).await?;
    let mut tx = db.read().begin().await?;
    let (open, ignored, resolved) = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT count(*) FILTER(WHERE ignored_at IS NULL AND resolved_at IS NULL),
         count(*) FILTER(WHERE ignored_at IS NOT NULL AND resolved_at IS NULL),
         count(resolved_at) FROM sync_issues WHERE library IN (SELECT value FROM json_each(?))",
    )
    .bind(libraries(allowed))
    .fetch_one(&mut *tx)
    .await?;
    let mut result = SyncIssues {
        open,
        ignored,
        resolved,
        items: Vec::new(),
    };
    if limit > 0 {
        let rows = sqlx::query_as::<_,(i64,Json<SyncIssue>,i64,Option<i64>,Option<i64>)>(
            "SELECT id,summary,detected_at,ignored_at,resolved_at FROM sync_issues
            WHERE library IN (SELECT value FROM json_each(?))
            AND CASE WHEN resolved_at IS NOT NULL THEN 2 WHEN ignored_at IS NOT NULL THEN 1 ELSE 0 END=?
            ORDER BY coalesce(resolved_at,ignored_at,detected_at) DESC,id DESC LIMIT ? OFFSET ?")
            .bind(libraries(allowed)).bind(state.index()).bind(limit.min(100)).bind(offset)
            .fetch_all(&mut *tx).await?;
        result.items = rows
            .into_iter()
            .map(
                |(id, Json(item), detected_at, ignored_at, resolved_at)| SyncIssue {
                    id,
                    detected_at,
                    ignored_at,
                    resolved_at,
                    ..item
                },
            )
            .collect();
    }
    tx.commit().await?;
    Ok(result)
}

async fn current(
    conn: &mut SqliteConnection,
    allowed: &[Access],
    id: i64,
) -> sqlx::Result<Option<Record>> {
    let row = sqlx::query_as::<_, (Json<SyncIssue>, String)>(
        "SELECT summary,revision FROM sync_issues WHERE id=? AND resolved_at IS NULL
         AND library IN (SELECT value FROM json_each(?))",
    )
    .bind(id)
    .bind(libraries(allowed))
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|(Json(item), revision)| Record { item, revision }))
}

/// A successful explicit recheck can be followed by another outage before
/// the next list request. Retire only the root warning, never work conflicts.
pub async fn root_recovered(db: &Db, root: MediaRoot) -> sqlx::Result<()> {
    let access = Access { root, reason: None };
    sqlx::query(
        "UPDATE sync_issues SET resolved_at=unixepoch()
         WHERE library=? AND slot='root' AND resolved_at IS NULL",
    )
    .bind(access.name())
    .execute(db.write())
    .await?;
    Ok(())
}

pub async fn ignore(db: &Db, allowed: &[Access], id: i64) -> sqlx::Result<bool> {
    snapshot::refresh(db, allowed).await?;
    let result=sqlx::query("UPDATE sync_issues SET ignored_at=unixepoch()
        WHERE id=? AND resolved_at IS NULL AND ignored_at IS NULL AND library IN (SELECT value FROM json_each(?))")
        .bind(id).bind(libraries(allowed)).execute(db.write()).await?;
    Ok(result.rows_affected() == 1)
}

/// Only a validated document for the exact edition displayed may be reused.
/// Refresh can also surface a new comparison. It never writes to the collection.
pub async fn recheck(
    db: &Db,
    allowed: &[Access],
    id: i64,
    music: Option<&std::path::Path>,
    books: Option<&std::path::Path>,
    confirm: bool,
) -> sqlx::Result<bool> {
    snapshot::refresh(db, allowed).await?;
    let Some(record) = current(db.read().acquire().await?.as_mut(), allowed, id).await? else {
        return Ok(false);
    };
    let item = record.item;
    let Some(album) = item.work_id else {
        return Ok(false);
    };
    if item.category != "metadata" || (confirm && item.kind != "edition") {
        return Ok(false);
    }
    if item.library == MediaRoot::Audiobooks {
        let Some(root) = books.filter(|_| !confirm) else {
            return Ok(false);
        };
        let _guard = crate::book_sync::GATE.lock().await;
        let _settings = db.transfer_gate.lock().await;
        return match crate::book_sync::refresh(db, root, album).await {
            Ok(_) => Ok(true),
            Err(sqlx::Error::RowNotFound) => Ok(false),
            Err(e) => Err(e),
        };
    }
    let Some(root) = music else {
        return Ok(false);
    };
    let _guard = super::lock(album).await;
    let Some(mut latest) = super::recovery::refresh(db, root, album).await? else {
        return Ok(false);
    };
    if !confirm {
        return Ok(true);
    }
    if latest.issue.as_deref() != Some("edition") || latest.edition_signature() != record.revision {
        return Ok(false);
    }
    // A replacement may not have reached the scanner yet.
    if !music::unchanged(root, &item.folder, &latest).await {
        return Ok(false);
    }
    let mut tx = db.begin_write().await?;
    if current(&mut tx, allowed, id).await?.is_none()
        || crate::portable::load(&mut tx, album).await?.as_ref() != Some(&latest)
    {
        return Ok(false);
    }
    latest.approved_edition = Some(record.revision.clone());
    let Some(hash) = latest.observed_hash.clone() else {
        return Ok(false);
    };
    let document = crate::portable::Document::Valid {
        value: latest.file.clone(),
        hash,
    };
    let next = crate::portable::reconcile(
        Some(&latest),
        crate::portable::catalog(&mut tx, album).await?,
        document,
        &std::collections::HashMap::default(),
    );
    if next.approved_edition.is_none() {
        return Ok(false);
    }
    crate::portable::project(&mut tx, album, &next).await?;
    crate::portable::save(&mut tx, album, &next).await?;
    tx.commit().await?;
    Ok(true)
}
