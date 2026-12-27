//! Cached waveforms for the current version of each track.
use super::Error;
use crate::db::Db;

pub struct Source {
    pub path: String,
    pub fingerprint: String,
    pub duration_ms: i64,
    pub bars: Option<Vec<u8>>,
}

/// Never return bars from a previous scan of different audio at the same path.
pub async fn source(db: &Db, id: i64) -> Result<Source, Error> {
    sqlx::query_as!(
        Source,
        r#"SELECT t.path,t.fingerprint,t.duration_ms,w.bars AS "bars?"
             FROM tracks t LEFT JOIN track_waveforms w
               ON w.track_id=t.id AND w.fingerprint=t.fingerprint
            WHERE t.id = ? AND t.missing_since IS NULL"#,
        id
    )
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)
}

/// A scan may have changed or removed the track while ffmpeg worked.
pub async fn store(db: &Db, id: i64, fingerprint: &str, bars: &[u8]) -> Result<bool, Error> {
    let written = sqlx::query!(
        "INSERT INTO track_waveforms (track_id,fingerprint,bars)
         SELECT id,fingerprint,? FROM tracks
         WHERE id = ? AND fingerprint = ? AND missing_since IS NULL
         ON CONFLICT(track_id) DO UPDATE SET fingerprint=excluded.fingerprint,bars=excluded.bars",
        bars,
        id,
        fingerprint
    )
    .execute(db.write())
    .await?;
    Ok(written.rows_affected() == 1)
}
