//! Read-only diagnostics of the music catalog. The scanner uses the same retention setting.

pub mod copies;
pub mod unreadable;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, Sqlite, SqliteConnection};

use super::Error;
use super::page::{KeyType, Order};
use crate::db::Db;

/// The setting with the days a missing track is kept.
pub const MISSING_DAYS: &str = "scan.missing_days";
const DEFAULT_DAYS: i64 = 365;

/// The days a missing track is kept: the setting, or 365.
pub async fn missing_days(db: &mut SqliteConnection) -> sqlx::Result<i64> {
    let value = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?", MISSING_DAYS)
        .fetch_optional(&mut *db)
        .await?;
    let Some(value) = value else {
        return Ok(DEFAULT_DAYS);
    };
    match value.trim().parse::<i64>() {
        Ok(days) if days >= 0 => Ok(days),
        _ => {
            tracing::warn!(
                setting = MISSING_DAYS,
                "invalid setting: {DEFAULT_DAYS} days apply"
            );
            Ok(DEFAULT_DAYS)
        }
    }
}

/// The cursor and page size shared by health reports.
#[derive(Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct HealthQuery {
    pub cursor: Option<String>,
    /// Clamped to 1 through 100. The default is the maximum, which is 50 for files within a copy group.
    pub limit: Option<u16>,
}

impl HealthQuery {
    pub fn limit(&self) -> u16 {
        self.limit.unwrap_or(100).clamp(1, 100)
    }
}

#[derive(Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct MissingTrack {
    pub id: i64,
    /// Relative to the music folder, null for an invalid catalog path.
    pub path: Option<String>,
    /// When the scan first marked the track missing, in Unix seconds.
    pub missing_since: i64,
    /// Earliest cleanup time under the current setting, in Unix seconds.
    #[sqlx(skip)]
    pub eligible_at: i64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct MissingPage {
    pub items: Vec<MissingTrack>,
    pub next: Option<String>,
    pub total: i64,
    pub missing_days: i64,
}

const COUNT: &str = "SELECT count(*) FROM tracks INDEXED BY tracks_missing
                     WHERE missing_since IS NOT NULL";

/// The number of retained tracks whose file is missing.
pub async fn missing_count(conn: &mut SqliteConnection) -> sqlx::Result<i64> {
    sqlx::query_scalar(COUNT).fetch_one(conn).await
}

const ORDER: Order = Order {
    name: "missing_since",
    expr: "missing_since",
    key: KeyType::Int,
    desc: false,
};

fn select(q: &mut QueryBuilder<Sqlite>, query: &HealthQuery) -> Result<(), Error> {
    q.push(
        "SELECT id, path, missing_since, missing_since AS sort_key
            FROM tracks INDEXED BY tracks_missing WHERE missing_since IS NOT NULL",
    );
    if let Some(cursor) = &query.cursor {
        ORDER.push_after(q, "id", &ORDER.after(cursor)?);
    }
    ORDER.push_sort(q, "id", query.limit());
    Ok(())
}

/// Keep invalid paths out of reports even if a damaged catalog contains an absolute path.
pub fn is_relative_path(path: &str) -> bool {
    !path.starts_with(['/', '\\'])
        && !matches!(
            path.as_bytes(),
            [b'a'..=b'z' | b'A'..=b'Z', b':', b'/' | b'\\', ..]
        )
        && !path.is_empty()
        && !path.split(['/', '\\']).any(|segment| segment == "..")
}

/// The setting, count and page come from one snapshot even if a scan commits during the read.
pub async fn missing(db: &Db, query: &HealthQuery) -> Result<MissingPage, Error> {
    let mut q = QueryBuilder::new("");
    select(&mut q, query)?;
    let mut tx = db.read().begin().await?;
    let missing_days = missing_days(&mut tx).await?;
    let total = missing_count(&mut tx).await?;
    let rows = q.build().fetch_all(&mut *tx).await?;
    tx.commit().await?;
    let mut page = ORDER.collect::<MissingTrack>(&rows, query.limit(), total)?;
    for item in &mut page.items {
        item.path = item.path.take().filter(|path| is_relative_path(path));
        item.eligible_at = item
            .missing_since
            .saturating_add(missing_days.saturating_mul(86_400));
    }
    Ok(MissingPage {
        items: page.items,
        next: page.next,
        total: page.total,
        missing_days,
    })
}

#[cfg(test)]
mod tests;
