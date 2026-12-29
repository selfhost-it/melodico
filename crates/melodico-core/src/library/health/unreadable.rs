//! The latest music scan diagnostics. This is a snapshot, separate from job progress.
use super::{HealthQuery, is_relative_path};
use crate::db::Db;
use crate::library::Error;
use crate::library::page::{KeyType, Order};
use sqlx::{FromRow, QueryBuilder, Row, SqliteConnection};

use serde::Serialize;
use std::io::ErrorKind;

pub const MAX_ISSUES: usize = 1_000;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum IssuePhase {
    Walk,
    Fingerprint,
    Tags,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum IssueCategory {
    Permission,
    Read,
    Format,
    Name,
    Unknown,
}

impl From<ErrorKind> for IssueCategory {
    fn from(kind: ErrorKind) -> Self {
        match kind {
            ErrorKind::PermissionDenied => Self::Permission,
            ErrorKind::InvalidData | ErrorKind::UnexpectedEof => Self::Format,
            _ => Self::Read,
        }
    }
}

/// A skipped name has only its parent. A null path denotes an unavailable name.
#[derive(Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct ScanIssue {
    pub id: i64,
    pub path: Option<String>,
    pub phase: IssuePhase,
    pub category: IssueCategory,
    pub observed_at: i64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct IssueScope {
    pub checked_at: i64,
    /// Null for a full scan, otherwise the first 20 safe folder paths.
    pub folders: Option<Vec<String>>,
    pub folder_count: i64,
    /// All findings of this scope, even those discarded at the storage limit.
    pub found: i64,
    /// A complete scan clears this warning when it fits.
    pub truncated: bool,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct IssuePage {
    pub items: Vec<ScanIssue>,
    pub next: Option<String>,
    /// Retained details across scopes, at most `max_details`.
    pub total: i64,
    pub max_details: usize,
    pub latest: Option<IssueScope>,
}

pub async fn count(conn: &mut SqliteConnection) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM scan_issues")
        .fetch_one(conn)
        .await
}

pub async fn page(db: &Db, query: &HealthQuery) -> Result<IssuePage, Error> {
    const ORDER: Order = Order {
        name: "scan_issues",
        expr: "observed_at",
        key: KeyType::Int,
        desc: true,
    };
    let mut q = QueryBuilder::new(
        "SELECT id,path,phase,category,observed_at,observed_at AS sort_key FROM scan_issues WHERE 1",
    );
    if let Some(cursor) = &query.cursor {
        ORDER.push_after(&mut q, "id", &ORDER.after(cursor)?);
    }
    ORDER.push_sort(&mut q, "id", query.limit());
    let mut tx = db.read().begin().await?;
    let total = count(&mut tx).await?;
    let latest = sqlx::query(
        "SELECT checked_at,folders,folder_count,found,truncated FROM scan_issue_scope WHERE id=1",
    )
    .fetch_optional(&mut *tx)
    .await?
    .map(|row| -> Result<IssueScope, Error> {
        let folders = row.try_get::<Option<&str>, _>("folders")?.map(|json| {
            let mut list = serde_json::from_str::<Vec<String>>(json).unwrap_or_default();
            list.retain(|path| is_relative_path(path));
            list
        });
        Ok(IssueScope {
            checked_at: row.try_get("checked_at")?,
            folders,
            folder_count: row.try_get("folder_count")?,
            found: row.try_get("found")?,
            truncated: row.try_get("truncated")?,
        })
    })
    .transpose()?;
    let rows = q.build().fetch_all(&mut *tx).await?;
    tx.commit().await?;
    let mut page = ORDER.collect::<ScanIssue>(&rows, query.limit(), total)?;
    for item in &mut page.items {
        item.path = item.path.take().filter(|path| is_relative_path(path));
    }
    Ok(IssuePage {
        items: page.items,
        next: page.next,
        total,
        max_details: MAX_ISSUES,
        latest,
    })
}
