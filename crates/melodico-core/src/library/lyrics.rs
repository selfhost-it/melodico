//! Lyrics lookups use only the original file tags, never imported metadata or filenames.
use super::Error;
use crate::db::Db;

pub struct Source {
    pub path: String,
    pub fingerprint: String,
    pub duration_ms: i64,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub album: Option<String>,
    pub body: Option<String>,
    pub instrumental: bool,
    pub waiting: bool,
}

pub async fn source(db: &Db, id: i64) -> Result<Source, Error> {
    sqlx::query_as!(
        Source,
        r#"SELECT t.path,t.fingerprint,t.duration_ms,
                  coalesce(json_extract(t.file_tags,'$.artists[0]'),
                           json_extract(t.file_tags,'$.album_artists[0]')) AS "artist?: String",
                  json_extract(t.file_tags,'$.title') AS "title?: String",
                  json_extract(t.file_tags,'$.album') AS "album?: String",
                  l.body AS "body?",
                  (l.track_id IS NOT NULL AND l.body IS NULL AND l.retry_at IS NULL)
                      AS "instrumental!: bool",
                  coalesce(l.retry_at > unixepoch(),0) AS "waiting!: bool"
           FROM tracks t LEFT JOIN track_lyrics l
             ON l.track_id=t.id AND l.fingerprint=t.fingerprint
           WHERE t.id = ? AND t.missing_since IS NULL"#,
        id
    )
    .fetch_optional(db.read())
    .await?
    .ok_or(Error::NotFound)
}

pub enum ResultKind<'a> {
    Found(&'a str),
    Instrumental,
    Missing,
}

/// A lookup may outlive the version of the recording that it describes.
pub async fn store(db: &Db, id: i64, item: &Source, result: ResultKind<'_>) -> Result<bool, Error> {
    let (body, missing) = match result {
        ResultKind::Found(body) => (Some(body), false),
        ResultKind::Instrumental => (None, false),
        ResultKind::Missing => (None, true),
    };
    let written = sqlx::query!(
        "INSERT INTO track_lyrics(track_id,fingerprint,body,retry_at)
         SELECT id,fingerprint,?,CASE WHEN ? THEN unixepoch('now','+30 days') END FROM tracks
         WHERE id = ? AND fingerprint = ? AND path = ? AND missing_since IS NULL
         ON CONFLICT(track_id) DO UPDATE SET fingerprint=excluded.fingerprint,
            body=excluded.body,retry_at=excluded.retry_at",
        body,
        missing,
        id,
        item.fingerprint,
        item.path
    )
    .execute(db.write())
    .await?;
    Ok(written.rows_affected() == 1)
}
