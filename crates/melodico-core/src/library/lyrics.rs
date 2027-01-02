//! Lyrics lookups use only the original file tags, never imported metadata or filenames.
pub mod batch;
use super::Error;
use crate::db::Db;
use std::path::Path;

#[derive(sqlx::FromRow)]
pub struct Source {
    pub id: i64,
    pub album_id: i64,
    pub path: String,
    pub fingerprint: String,
    pub file_size: i64,
    pub file_mtime: i64,
    pub duration_ms: i64,
    pub artist: Option<String>,
    pub title: Option<String>,
    pub album: Option<String>,
    pub body: Option<String>,
    pub instrumental: bool,
    pub waiting: bool,
    pub ambiguous: bool,
    pub origin: Option<String>,
    pub updated_at: Option<String>,
    pub preferred_path: Option<String>,
    pub baseline: Option<String>,
    pub recorded_ms: Option<i64>,
}

impl Source {
    pub fn searchable(&self) -> bool {
        self.artist.as_ref().is_some_and(|s| !s.trim().is_empty())
            && self.title.as_ref().is_some_and(|s| !s.trim().is_empty())
    }
}

/// Shared selection for player reads, retries and explicit exports. Bind the
/// first and last track ID, then the page size. A local ID and even a sampled
/// fingerprint may survive a recording replacement. A null document stamp
/// indicates that the audio changed before the document was checked.
pub const RECORDINGS: &str = "WITH selected AS MATERIALIZED (
           SELECT t.id, ((d.album_id IS NOT NULL AND d.stamp IS NULL)
              OR json_type(d.state, '$.held.' || t.id) IS NOT NULL
              OR json_type(d.state, '$.different.' || t.id) IS NOT NULL
              OR (json_type(d.state, '$.file.tracks') IS 'array'
                AND EXISTS (SELECT 1 FROM json_each(d.state,'$.ids') slot
                    WHERE slot.value=t.id
                      AND json_type(d.state,'$.bindings[' || slot.key || ']')='null'
                      AND EXISTS (SELECT 1 FROM json_each(d.state,'$.file.tracks') item
                         WHERE json_extract(item.value,'$.path') =
                            json_extract(d.state,'$.tags.tracks[' || slot.key || '].path'))))
           ) AS disputed
           FROM tracks t LEFT JOIN album_documents d ON d.album_id=t.album_id
           WHERE t.id BETWEEN ? AND ? AND t.missing_since IS NULL ORDER BY t.id LIMIT ?
         )";

static SOURCES: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "{RECORDINGS}
         SELECT t.id,t.album_id,t.path,t.fingerprint,t.file_size,t.file_mtime,t.duration_ms,
                coalesce(json_extract(t.file_tags,'$.artists[0]'),
                         json_extract(t.file_tags,'$.album_artists[0]')) AS artist,
                json_extract(t.file_tags,'$.title') AS title,
                json_extract(t.file_tags,'$.album') AS album,
                l.body, l.origin, l.updated_at, l.baseline, l.duration_ms AS recorded_ms,
                CASE WHEN l.preferred_path IS NOT NULL AND EXISTS (
                    SELECT 1 FROM exclusive_lyrics e WHERE e.track_id=t.id AND e.path=l.preferred_path
                ) THEN l.preferred_path END AS preferred_path,
                (l.track_id IS NOT NULL AND l.body IS NULL AND l.retry_at IS NULL) AS instrumental,
                (s.disputed OR EXISTS (SELECT 1 FROM lyrics_ambiguous a WHERE a.id=t.id)) AS ambiguous,
                coalesce(l.retry_at > unixepoch(),0) AS waiting
         FROM selected s JOIN tracks t ON t.id=s.id LEFT JOIN track_lyrics l
           ON NOT s.disputed AND l.track_id=t.id AND l.fingerprint=t.fingerprint
         ORDER BY t.id"
)
});

/// Read small pages so cached transcripts cannot fill memory and slow disks do
/// not tie up a database connection while the caller inspects local files.
pub async fn sources(db: &Db, from: i64) -> Result<Vec<Source>, Error> {
    Ok(sqlx::query_as(SOURCES.as_str())
        .bind(from)
        .bind(i64::MAX)
        .bind(32)
        .fetch_all(db.read())
        .await?)
}

pub async fn source(db: &Db, id: i64) -> Result<Source, Error> {
    sqlx::query_as(SOURCES.as_str())
        .bind(id)
        .bind(id)
        .bind(1)
        .fetch_optional(db.read())
        .await?
        .ok_or(Error::NotFound)
}

/// Changing the lyrics destination need not update a portable document. Only
/// a strictly newer, comparable transcript date can supersede a local choice.
pub fn newer_reference(local: Option<&str>, document: Option<&str>) -> bool {
    let parse = |s: &str| s.parse::<jiff::Timestamp>().ok();
    local
        .and_then(parse)
        .zip(document.and_then(parse))
        .is_some_and(|(saved, incoming)| incoming > saved && incoming <= jiff::Timestamp::now())
}

pub enum ResultKind<'a> {
    Found(&'a str),
    Instrumental,
    Missing,
}

/// A lookup may outlive the version of the recording that it describes.
/// Only a confirmed manual edit can supply a replacement baseline.
pub async fn store(
    db: &Db,
    id: i64,
    item: &Source,
    result: ResultKind<'_>,
    album: bool,
    baseline: Option<&str>,
) -> Result<bool, Error> {
    let mut conn = db.write().acquire().await?;
    store_on(&mut conn, id, item, result, album, baseline).await
}

async fn store_on(
    conn: &mut sqlx::SqliteConnection,
    id: i64,
    item: &Source,
    result: ResultKind<'_>,
    album: bool,
    baseline: Option<&str>,
) -> Result<bool, Error> {
    let (body, missing) = match result {
        ResultKind::Found(body) => (Some(body), false),
        ResultKind::Instrumental => (None, false),
        ResultKind::Missing => (None, true),
    };
    // A direct read may have found a file since the last scan. Keep the
    // reviewed source path even if the administrator chose database storage.
    let reviewed = baseline.and_then(|revision| match revision.split_once(':')?.0 {
        ext @ ("lrc" | "txt") => Path::new(&item.path)
            .with_extension(ext)
            .to_str()
            .map(str::to_owned),
        "linked" => item.preferred_path.clone(),
        _ => None,
    });
    let written = sqlx::query(
        "INSERT INTO track_lyrics(track_id,fingerprint,body,retry_at,updated_at,duration_ms,
                                  audio_path,pending,baseline,replace_confirmed,preferred_path)
         SELECT id,fingerprint,?,CASE WHEN ? THEN unixepoch('now','+30 days') END,
                ?,duration_ms,path,?,?,?,? FROM tracks
         WHERE id = ? AND fingerprint = ? AND path = ? AND album_id = ? AND missing_since IS NULL
         ON CONFLICT(track_id) DO UPDATE SET fingerprint=excluded.fingerprint,
            body=excluded.body,retry_at=excluded.retry_at,duration_ms=excluded.duration_ms,
            updated_at=CASE WHEN track_lyrics.body IS excluded.body
                AND track_lyrics.fingerprint=excluded.fingerprint AND track_lyrics.origin='lrclib'
                AND track_lyrics.retry_at IS NULL THEN coalesce(track_lyrics.updated_at,excluded.updated_at)
                ELSE excluded.updated_at END,
            audio_path=excluded.audio_path,pending=excluded.pending,baseline=excluded.baseline,
            replace_confirmed=excluded.replace_confirmed,
            preferred_path=excluded.preferred_path,
            origin='lrclib',issue=NULL,failure=NULL"
    )
    .bind(body).bind(missing)
    .bind((!missing).then(|| jiff::Timestamp::now().to_string()))
    .bind(album && !missing).bind(baseline).bind(album && baseline.is_some()).bind(reviewed)
    .bind(id).bind(&item.fingerprint).bind(&item.path).bind(item.album_id)
    .execute(conn)
    .await?;
    Ok(written.rows_affected() == 1)
}

#[derive(Default, serde::Serialize, sqlx::FromRow, utoipa::ToSchema)]
#[schema(as=LyricsCounts)]
pub struct Counts {
    pub total: i64,
    pub synced: i64,
    pub plain: i64,
    pub instrumental: i64,
    pub missing: i64,
    pub todo: i64,
    pub recent: i64,
    pub untagged: i64,
    /// Unreadable audio or a filename shared by different recordings.
    pub unavailable: i64,
}

/// Count from the scan index only. A preview checks unscanned files and
/// ambiguous names before the administrator confirms the actual selection.
pub async fn counts(db: &Db) -> Result<Counts, Error> {
    Ok(sqlx::query_as(
        "WITH summary AS MATERIALIZED (
            SELECT CASE
                WHEN json_extract(t.file_tags,'$.embedded_lyrics') IS NOT NULL
                    THEN json_extract(t.file_tags,'$.embedded_lyrics')
                WHEN l.body IS NOT NULL THEN
                    CASE WHEN json_extract(l.body,'$[0].start') IS NULL THEN 'plain' ELSE 'synced' END
                WHEN l.track_id IS NOT NULL AND l.retry_at IS NULL THEN 'instrumental'
                WHEN l.retry_at>unixepoch() THEN 'recent'
                WHEN coalesce(trim(json_extract(t.file_tags,'$.title')),'')=''
                  OR coalesce(trim(json_extract(t.file_tags,'$.artists[0]')),
                              trim(json_extract(t.file_tags,'$.album_artists[0]')),'')='' THEN 'untagged'
                ELSE 'todo' END AS kind
            FROM tracks t LEFT JOIN track_lyrics l ON l.track_id=t.id AND l.fingerprint=t.fingerprint
            WHERE t.missing_since IS NULL)
        SELECT count(*) AS total,
            count(*) FILTER(WHERE kind='synced') AS synced,
            count(*) FILTER(WHERE kind='plain') AS plain,
            count(*) FILTER(WHERE kind='instrumental') AS instrumental,
            count(*) FILTER(WHERE kind IN ('todo','recent','untagged')) AS missing,
            count(*) FILTER(WHERE kind='todo') AS todo,
            count(*) FILTER(WHERE kind='recent') AS recent,
            count(*) FILTER(WHERE kind='untagged') AS untagged,
            0 AS unavailable FROM summary"
    ).fetch_one(db.read()).await?)
}
