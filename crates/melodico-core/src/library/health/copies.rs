//! Possible file copies. Only catalog fingerprints participate. The key of a group is the
//! smallest present track id, so the sampled fingerprint itself never leaves the server.
use super::{HealthQuery, is_relative_path};
use crate::db::Db;
use crate::library::Error;
use crate::library::page::{KeyType, Order};
use serde::Serialize;
use sqlx::{FromRow, QueryBuilder, Row, Sqlite, SqliteConnection};

#[derive(Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct CopyGroup {
    pub id: i64,
    pub title: String,
    pub files: i64,
}
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct CopyPage {
    pub items: Vec<CopyGroup>,
    pub next: Option<String>,
    /// Groups, across all pages.
    pub total: i64,
    /// Present files in those groups, across all pages.
    pub files: i64,
}
#[derive(Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct CopyTrack {
    pub id: i64,
    pub title: String,
    pub album: String,
    pub album_id: i64,
    pub path: Option<String>,
    pub codec: String,
    pub container: String,
    pub duration_ms: i64,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct CopyTracks {
    pub items: Vec<CopyTrack>,
    pub next: Option<String>,
    pub total: i64,
}

// Both indexes cover the keys needed here, avoiding a random table read per fingerprint.
// Check the scanner's size:hex representation once per candidate group.
const GROUPS: &str = "SELECT min(id) AS id, count(*) AS files
    FROM tracks INDEXED BY tracks_by_fingerprint
    WHERE id NOT IN (SELECT id FROM tracks INDEXED BY tracks_missing WHERE missing_since IS NOT NULL)";
const USABLE: &str = " GROUP BY fingerprint
    HAVING count(*) > 1 AND CAST(fingerprint AS INTEGER) > 0
       AND substr(fingerprint,1,instr(fingerprint,':')) = CAST(fingerprint AS INTEGER) || ':'
       AND length(fingerprint) - instr(fingerprint,':') = 32
       AND substr(fingerprint,-32) NOT GLOB '*[^0-9a-f]*'";

fn totals_query(q: &mut QueryBuilder<Sqlite>) {
    q.push("SELECT count(*), coalesce(sum(files),0) FROM (")
        .push(GROUPS)
        .push(USABLE)
        .push(")");
}

/// The number of groups and of files across those groups.
pub async fn totals(conn: &mut SqliteConnection) -> sqlx::Result<(i64, i64)> {
    let mut q = QueryBuilder::new("");
    totals_query(&mut q);
    q.build_query_as().fetch_one(conn).await
}

pub async fn groups(db: &Db, query: &HealthQuery) -> Result<CopyPage, Error> {
    const ORDER: Order = Order {
        name: "copy_groups",
        expr: "c.files",
        key: KeyType::Int,
        desc: true,
    };
    let mut q = QueryBuilder::new("WITH groups AS (");
    q.push(GROUPS).push(USABLE).push(
        "), all_groups AS (
        SELECT id,files,count(*) OVER () AS total,sum(files) OVER () AS all_files FROM groups)
        SELECT c.id,c.files,c.files AS sort_key,c.total,c.all_files,t.title
        FROM all_groups c JOIN tracks t ON t.id=c.id WHERE 1",
    );
    if let Some(cursor) = &query.cursor {
        ORDER.push_after(&mut q, "c.id", &ORDER.after(cursor)?);
    }
    ORDER.push_sort(&mut q, "c.id", query.limit());
    let mut tx = db.read().begin().await?;
    let rows = q.build().fetch_all(&mut *tx).await?;
    let (total, files) = match rows.first() {
        Some(row) => (row.try_get("total")?, row.try_get("all_files")?),
        None if query.cursor.is_some() => totals(&mut tx).await?,
        None => (0, 0),
    };
    tx.commit().await?;
    let page = ORDER.collect::<CopyGroup>(&rows, query.limit(), total)?;
    Ok(CopyPage {
        items: page.items,
        next: page.next,
        total,
        files,
    })
}

pub async fn tracks(db: &Db, group: i64, query: &HealthQuery) -> Result<CopyTracks, Error> {
    const ORDER: Order = Order {
        name: "copy_files",
        expr: "t.id",
        key: KeyType::Int,
        desc: false,
    };
    let mut q=QueryBuilder::new("SELECT t.id,t.id AS sort_key,t.title,t.path,t.album_id,a.title AS album,t.codec,t.container,t.duration_ms
        FROM tracks t INDEXED BY tracks_by_fingerprint JOIN albums a ON a.id=t.album_id
        WHERE t.fingerprint=(SELECT fingerprint FROM tracks WHERE id=");
    q.push_bind(group).push(") AND t.missing_since IS NULL");
    if let Some(cursor) = &query.cursor {
        ORDER.push_after(&mut q, "t.id", &ORDER.after(cursor)?);
    }
    ORDER.push_sort(&mut q, "t.id", query.limit().min(50));
    // Revalidate the representative and minimum size in the same snapshot as its files.
    let mut count = QueryBuilder::new(GROUPS);
    count
        .push(" AND fingerprint=(SELECT fingerprint FROM tracks WHERE id=")
        .push_bind(group)
        .push(")")
        .push(USABLE)
        .push(" AND min(id)=")
        .push_bind(group);
    let mut tx = db.read().begin().await?;
    let found = count.build().fetch_optional(&mut *tx).await?;
    let total = found.ok_or(Error::NotFound)?.try_get("files")?;
    let rows = q.build().fetch_all(&mut *tx).await?;
    tx.commit().await?;
    let mut page = ORDER.collect::<CopyTrack>(&rows, query.limit().min(50), total)?;
    for item in &mut page.items {
        item.path = item.path.take().filter(|path| is_relative_path(path));
    }
    Ok(CopyTracks {
        items: page.items,
        next: page.next,
        total,
    })
}

#[cfg(test)]
mod tests;
