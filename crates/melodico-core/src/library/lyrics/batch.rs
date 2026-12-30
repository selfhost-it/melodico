//! Durable selection and per-recording outcomes. The runner is never scheduled.
use super::{Error, ResultKind, Source, store_on};
use crate::{db::Db, jobs::Progress};
use serde::Serialize;

pub const KIND: &str = "lyrics_batch";

/// Commit the approved queue before the first network request. Resuming only
/// updates the owner job, retaining the remote service's requested cooldown.
pub async fn begin(db: &Db, job: i64, tracks: Option<&str>) -> Result<(), Error> {
    let mut tx = db.begin_write().await?;
    if let Some(tracks) = tracks {
        sqlx::query("DELETE FROM lyrics_batch_tracks")
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO lyrics_batch_tracks(track_id,signature)
              SELECT json_extract(value,'$[0]'),json_extract(value,'$[1]') FROM json_each(?)",
        )
        .bind(tracks)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT OR REPLACE INTO lyrics_batch(singleton,job_id) VALUES(1,?)")
            .bind(job)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query("UPDATE lyrics_batch SET job_id=?")
            .bind(job)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Read only the service deadline on startup, regardless of the queue length.
pub async fn retry_at(db: &Db) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT retry_at FROM lyrics_batch WHERE singleton=1")
        .fetch_optional(db.read())
        .await
}

pub async fn defer(db: &Db, retry_at: i64) -> Result<(), Error> {
    sqlx::query("UPDATE lyrics_batch SET retry_at=?")
        .bind(retry_at)
        .execute(db.write())
        .await?;
    Ok(())
}

pub async fn next(db: &Db) -> Result<Option<(i64, String)>, Error> {
    Ok(sqlx::query_as(
        "SELECT track_id,signature FROM lyrics_batch_tracks
          WHERE outcome IS NULL ORDER BY track_id LIMIT 1",
    )
    .fetch_optional(db.read())
    .await?)
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Synced,
    Plain,
    Instrumental,
    Missing,
    Unusable,
    Kept,
    Skipped,
}

async fn record(conn: &mut sqlx::SqliteConnection, id: i64, outcome: Outcome) -> Result<(), Error> {
    let value = serde_json::json!(outcome);
    sqlx::query("UPDATE lyrics_batch_tracks SET outcome=? WHERE track_id=?")
        .bind(value.as_str())
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Checkpoint a track without creating or changing any cached lyrics.
pub async fn skip(db: &Db, id: i64, outcome: Outcome) -> Result<Outcome, Error> {
    let mut conn = db.write().acquire().await?;
    record(&mut conn, id, outcome).await?;
    Ok(outcome)
}

/// Persist the result and checkpoint in one transaction. A restart while a
/// file is being published leaves the existing local retry mechanism in charge.
pub async fn save(
    db: &Db,
    item: &Source,
    result: ResultKind<'_>,
    folder: bool,
    synced: bool,
) -> Result<Outcome, Error> {
    let mut tx = db.begin_write().await?;
    let outcome = match result {
        ResultKind::Found(_) if synced => Outcome::Synced,
        ResultKind::Found(_) => Outcome::Plain,
        ResultKind::Instrumental => Outcome::Instrumental,
        ResultKind::Missing => Outcome::Missing,
    };
    let written = store_on(&mut tx, item.id, item, result, folder, None).await?;
    let outcome = if written { outcome } else { Outcome::Skipped };
    record(&mut tx, item.id, outcome).await?;
    tx.commit().await?;
    Ok(outcome)
}

#[derive(Default, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct LyricsProgress {
    pub total: i64,
    pub done: i64,
    pub synced: i64,
    pub plain: i64,
    pub instrumental: i64,
    pub missing: i64,
    pub unusable: i64,
    pub kept: i64,
    pub skipped: i64,
    pub pending: i64,
    pub retry_at: i64,
}

impl LyricsProgress {
    pub fn advance(&mut self, outcome: Outcome) {
        self.done += 1;
        match outcome {
            Outcome::Synced => self.synced += 1,
            Outcome::Plain => self.plain += 1,
            Outcome::Missing => self.missing += 1,
            Outcome::Unusable => self.unusable += 1,
            Outcome::Instrumental => self.instrumental += 1,
            Outcome::Skipped => self.skipped += 1,
            Outcome::Kept => self.kept += 1,
        }
    }

    pub fn report(&self) -> Progress {
        let percent = u8::try_from(self.done * 100 / self.total.max(1)).unwrap_or(100);
        Progress {
            percent,
            message: None,
            counters: serde_json::from_value(serde_json::json!(self))
                .expect("non-negative counters"),
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct LyricsBatch {
    pub id: i64,
    pub state: String,
    #[schema(required = true)]
    pub error: Option<String>,
    #[schema(required = true)]
    pub finished_at: Option<i64>,
    pub counters: LyricsProgress,
}

pub async fn status(db: &Db) -> Result<Option<LyricsBatch>, Error> {
    type Status = (i64, String, Option<String>, Option<i64>, i64);
    let mut tx = db.read().begin().await?;
    let status = sqlx::query_as::<_, Status>(
        "SELECT j.id,j.state,j.error,j.finished_at,b.retry_at
          FROM jobs j JOIN lyrics_batch b ON b.job_id=j.id",
    )
    .fetch_optional(&mut *tx)
    .await?;
    let Some((id, state, error, finished_at, retry_at)) = status else {
        return Ok(None);
    };
    let counters = sqlx::query_as(
        "SELECT count(*) AS total,count(q.outcome) AS done,
                count(*) FILTER(WHERE q.outcome='synced') AS synced,
                count(*) FILTER(WHERE q.outcome='plain') AS plain,
                count(*) FILTER(WHERE q.outcome='instrumental') AS instrumental,
                count(*) FILTER(WHERE q.outcome='missing') AS missing,
                count(*) FILTER(WHERE q.outcome='unusable') AS unusable,
                count(*) FILTER(WHERE q.outcome='kept') AS kept,
                count(*) FILTER(WHERE q.outcome='skipped') AS skipped,
                count(*) FILTER(WHERE l.pending=1) AS pending, ? AS retry_at
            FROM lyrics_batch_tracks q LEFT JOIN track_lyrics l ON l.track_id=q.track_id
            AND q.outcome IN ('synced','plain','instrumental')",
    )
    .bind(retry_at)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(LyricsBatch {
        id,
        state,
        error,
        finished_at,
        counters,
    }))
}

pub async fn pending(db: &Db, id: i64) -> Result<bool, Error> {
    Ok(
        sqlx::query_scalar("SELECT pending FROM track_lyrics WHERE track_id=?")
            .bind(id)
            .fetch_optional(db.read())
            .await?
            .unwrap_or(false),
    )
}
