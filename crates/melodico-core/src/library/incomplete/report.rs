//! Group only the file album and four persisted numbers, one album at a time. Never open a media file.
use futures_util::TryStreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::{FromRow, SqliteConnection};

use super::{AlbumGap, Numbers, gaps};
use crate::db::Db;
use crate::library::Error;
use crate::library::health::{HealthQuery, is_relative_path};

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct IncompleteAlbum {
    pub id: i64,
    pub title: String,
    /// Relative to the music folder, empty for its root, null for an invalid path.
    pub path: Option<String>,
    pub gaps: Vec<AlbumGap>,
    /// Identifies these exact intervals when the administrator acknowledges them.
    pub signature: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct IncompletePage {
    pub items: Vec<IncompleteAlbum>,
    pub total: i64,
    pub next: Option<String>,
}

#[derive(FromRow)]
struct Album {
    id: i64,
    title: String,
    path: String,
    numbers: String,
    accepted: Option<String>,
}

impl Album {
    fn diagnose(self) -> Option<IncompleteAlbum> {
        let tags: Vec<(String, Numbers)> = serde_json::from_str(&self.numbers).ok()?;
        let title = tags.first()?.0.trim();
        if title.is_empty() || tags.iter().any(|(album, _)| album.trim() != title) {
            return None;
        }
        let tags: Vec<_> = tags.into_iter().map(|(_, numbers)| numbers).collect();
        let gaps = gaps(&tags)?;
        if gaps.is_empty() {
            return None;
        }
        let signature = hex::encode(Sha256::digest(serde_json::to_vec(&gaps).ok()?));
        if self.accepted.as_ref() == Some(&signature) {
            return None;
        }
        Some(IncompleteAlbum {
            id: self.id,
            title: self.title,
            path: (self.path.is_empty() || is_relative_path(&self.path)).then_some(self.path),
            signature,
            gaps,
        })
    }
}

// Use a different predicate for acknowledging one album so the writer never
// scans the catalog. Display overrides (including track_no) are irrelevant.
const SELECT: &str = "SELECT t.album_id AS id, a.title, f.path, g.signature AS accepted,
      json_group_array(json_array(json_extract(t.file_tags, '$.album'),json_extract(t.file_tags, '$.track', '$.track_total', '$.disc', '$.disc_total'))) AS numbers
    FROM tracks t JOIN albums a ON a.id=t.album_id
    JOIN folders f ON f.id=a.folder_id
    LEFT JOIN accepted_album_gaps g ON g.album_id=t.album_id
    WHERE t.missing_since IS NULL";

async fn collect(
    conn: &mut SqliteConnection,
    after: i64,
    limit: usize,
) -> sqlx::Result<IncompletePage> {
    let mut q = sqlx::QueryBuilder::<sqlx::Sqlite>::new(SELECT);
    q.push(" GROUP BY t.album_id ORDER BY t.album_id");
    let mut rows = q.build_query_as::<Album>().fetch(conn);
    let mut total = 0;
    let mut items = Vec::new();
    let mut next = None;
    while let Some(row) = rows.try_next().await? {
        let Some(album) = row.diagnose() else {
            continue;
        };
        total += 1;
        if album.id <= after || limit == 0 {
            continue;
        }
        if items.len() < limit {
            items.push(album);
        } else if next.is_none() {
            next = items.last().map(|a| format!("album-{}", a.id));
        }
    }
    Ok(IncompletePage { items, total, next })
}

/// Number of albums with unacknowledged gaps.
pub async fn count(conn: &mut SqliteConnection) -> sqlx::Result<i64> {
    Ok(collect(conn, 0, 0).await?.total)
}

/// Paginate by stable catalog id, counting all qualifying albums in the same snapshot.
pub async fn page(db: &Db, query: &HealthQuery) -> Result<IncompletePage, Error> {
    let after = match query.cursor.as_deref() {
        None => 0,
        Some(cursor) => cursor
            .strip_prefix("album-")
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|&id| id > 0)
            .ok_or(Error::Invalid("invalid album cursor"))?,
    };
    let mut conn = db.read().acquire().await?;
    Ok(collect(&mut conn, after, usize::from(query.limit())).await?)
}

/// Return false when the displayed diagnosis is no longer current.
pub async fn accept(db: &Db, id: i64, signature: &str) -> sqlx::Result<bool> {
    let mut tx = db.begin_write().await?;
    let mut q = sqlx::QueryBuilder::<sqlx::Sqlite>::new(SELECT);
    q.push(" AND t.album_id = ")
        .push_bind(id)
        .push(" GROUP BY t.album_id");
    let current = q
        .build_query_as::<Album>()
        .fetch_optional(&mut *tx)
        .await?
        .and_then(Album::diagnose);
    if current.is_none_or(|a| a.signature != signature) {
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO accepted_album_gaps(album_id,signature) VALUES (?,?)
        ON CONFLICT(album_id) DO UPDATE SET signature=excluded.signature",
    )
    .bind(id)
    .bind(signature)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}
