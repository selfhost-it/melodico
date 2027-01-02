//! Only a saved result is eligible for publication. Retries reuse its original
//! timestamp, recording, destination and the exact file reviewed by the admin.
use super::{Line, files};
use crate::{covers, portable, sync};
use melodico_core::{
    config::media::Reason,
    db::Db,
    library::lyrics::RECORDINGS,
    settings::storage::{Category, Destination},
};
use serde_json::json;
use sqlx::SqliteConnection;
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(sqlx::FromRow)]
struct Copy {
    track: i64,
    album: i64,
    path: String,
    fingerprint: String,
    duration_ms: i64,
    body: Option<String>,
    baseline: Option<String>,
    updated_at: String,
    origin: String,
    pending: bool,
}

impl Copy {
    async fn get(db: &Db, id: i64) -> sqlx::Result<Option<Self>> {
        static COPY: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
            format!(
                "{RECORDINGS}
             SELECT t.id AS track, t.album_id AS album,t.path,t.fingerprint,
                    coalesce(l.duration_ms,t.duration_ms) AS duration_ms, l.body,
                    CASE WHEN l.replace_confirmed THEN l.baseline END AS baseline,
                    coalesce(l.updated_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) AS updated_at,
                    l.origin, l.pending
             FROM selected s JOIN tracks t ON t.id=s.id
             JOIN track_lyrics l ON l.track_id=t.id AND l.fingerprint=t.fingerprint
             WHERE NOT s.disputed AND l.retry_at IS NULL
                AND (l.pending=0 OR t.path=l.audio_path)
                AND NOT EXISTS (SELECT 1 FROM lyrics_ambiguous a WHERE a.id=t.id)"
            )
        });
        sqlx::query_as(COPY.as_str())
            .bind(id)
            .bind(id)
            .bind(1)
            .fetch_optional(db.read())
            .await
    }

    fn lines(&self) -> sqlx::Result<Option<Vec<Line>>> {
        self.body
            .as_ref()
            .map(|body| serde_json::from_str(body).map_err(|e| sqlx::Error::Decode(Box::new(e))))
            .transpose()
    }

    async fn reference(
        &self,
        tx: &mut SqliteConnection,
        hash: Option<String>,
    ) -> sqlx::Result<bool> {
        if Category::MusicMetadata.read(tx).await? != Destination::Album
            || Category::MusicLyrics.read(tx).await? != Destination::Album
        {
            return Ok(false);
        }
        let mut state = portable::current(tx, self.album).await?;
        if state.keep_database || state.issue.is_some() || !state.conflicts.is_empty() {
            return Ok(false);
        }
        let Some(i) = state.ids.iter().position(|&id| id == self.track) else {
            return Ok(false);
        };
        let track = &mut state.visible["tracks"][i];
        if track["fingerprint"] != self.fingerprint {
            return Ok(false);
        }
        let mut reference = json!({"updatedAt":self.updated_at,
            "source": if self.origin == "lrclib" {"lrclib"} else {"manual"}});
        if let Some(hash) = hash {
            let timed = self.lines()?.and_then(|v| v.first()?.start).is_some();
            let audio = Path::new(track["path"].as_str().unwrap_or_default());
            reference[if timed { "synced" } else { "plain" }] =
                json!(audio.with_extension(if timed { "lrc" } else { "txt" }));
            reference["sha256"] = json!(hash);
            if timed {
                reference["durationMs"] = json!(self.duration_ms);
            }
        } else {
            reference["instrumental"] = json!(true);
        }
        if track["lyrics"] == reference {
            return Ok(false);
        }
        if !state.pending {
            state.references.standalone = true;
        }
        state
            .references
            .lyrics
            .entry(self.track)
            .or_insert_with(|| track["lyrics"].clone());
        track["lyrics"] = reference;
        state.patch = crate::portable::Patch::Full;
        state.pending = true;
        portable::save(tx, self.album, &state).await?;
        Ok(true)
    }
}

/// Caller holds the album guard. A publication failure keeps the database copy
/// and never authorizes replacement of a file found during a later retry.
pub async fn flush(db: &Db, root: &Path, id: i64) -> sqlx::Result<bool> {
    let Some(copy) = Copy::get(db, id).await?.filter(|c| c.pending) else {
        return Ok(false);
    };
    let permit = Category::MusicLyrics.album_permit(db).await?;
    let selected = permit.is_some();
    let lines = copy.lines()?;
    let ext = if lines.as_ref().and_then(|v| v.first()?.start).is_some() {
        "lrc"
    } else {
        "txt"
    };
    let result = if let (Some(permit), Some(lines)) = (permit, lines) {
        let (root, audio, baseline) = (
            root.to_owned(),
            PathBuf::from(&copy.path),
            copy.baseline
                .clone()
                .filter(|s| s.starts_with("txt:") || s.starts_with("lrc:")),
        );
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            files::open_audio(&root, &audio)?;
            let (ext, bytes) = files::encode(&lines)?;
            let target = audio.with_extension(ext);
            let hash = covers::hash(&bytes);
            if let Some(sidecar) = files::selected(&root, &audio, Some(&target))
                && sidecar.revision == format!("{ext}:{hash}")
            {
                return Ok(Some(hash));
            }
            files::publish_sidecar(&root, &audio, &lines, baseline.as_deref()).map(Some)
        })
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))?
    } else {
        Ok(None)
    };
    let preferred = if selected && matches!(result, Ok(Some(_))) && copy.baseline.is_some() {
        Some(Path::new(&copy.path).with_extension(ext))
    } else {
        None
    };
    let mut tx = db.begin_write().await?;
    // A concurrent switch to internal storage has already retired this retry.
    if result.is_err() && Category::MusicLyrics.read(&mut tx).await? == Destination::Data {
        tx.commit().await?;
        return Ok(false);
    }
    let (issue, failure, reference) = match result {
        Ok(hash) => (None, None, selected && copy.reference(&mut tx, hash).await?),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (Some("lyrics_changed"), None, false),
        Err(e) => (
            Some("lyrics_pending"),
            Some(json!(sync::reason(&e)).to_string()),
            false,
        ),
    };
    sqlx::query(
        "UPDATE track_lyrics SET pending=?, issue=?,failure=?,
                 preferred_path=coalesce(?,preferred_path),baseline=CASE WHEN ? THEN NULL ELSE baseline END,
                 replace_confirmed=CASE WHEN ? THEN replace_confirmed ELSE 0 END
                 WHERE track_id=? AND fingerprint=? AND updated_at=?",
    )
    .bind(issue.is_some())
    .bind(issue)
    .bind(failure)
    .bind(preferred.as_ref().and_then(|path| path.to_str()))
    .bind(preferred.is_some())
    .bind(issue.is_some())
    .bind(id)
    .bind(&copy.fingerprint)
    .bind(&copy.updated_at)
    .execute(&mut *tx)
    .await?;
    if issue.is_none() && selected && copy.body.is_some() {
        sqlx::query(
            "INSERT OR IGNORE INTO collection_copies(album_id,kind,item_id) VALUES(?,'lyrics',?)",
        )
        .bind(copy.album)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM collection_failures WHERE album_id=? AND kind='lyrics' AND item_id=?",
        )
        .bind(copy.album)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    if reference {
        sync::flush(db, root, copy.album).await?;
    }
    // An instrumental can travel only in a document. A skipped or unchanged
    // reference must not count as another exported file.
    Ok(issue.is_none() && selected && (copy.body.is_some() || reference))
}

pub async fn retry(db: &Db, root: &Path) -> sqlx::Result<()> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT t.album_id,t.id FROM tracks t JOIN track_lyrics l ON l.track_id=t.id
         WHERE l.pending=1 AND l.fingerprint=t.fingerprint AND l.issue IS NOT 'lyrics_changed'",
    )
    .fetch_all(db.read())
    .await?;
    for (album, id) in rows {
        let _guard = sync::lock(album).await;
        flush(db, root, id).await?;
    }
    Ok(())
}

/// Explicit export of an existing local result. Never adopt a replacement
/// baseline from an earlier edit, or overwrite a personal transcript.
pub async fn export(db: &Db, root: &Path, id: i64) -> sqlx::Result<bool> {
    let Some(album) = sqlx::query_scalar("SELECT album_id FROM tracks WHERE id=?")
        .bind(id)
        .fetch_optional(db.read())
        .await?
    else {
        return Ok(false);
    };
    let _guard = sync::lock(album).await;
    let Some(copy) = Copy::get(db, id).await?.filter(|c| c.album == album) else {
        return Ok(false);
    };
    if copy.pending
        || Category::MusicLyrics
            .read(db.read().acquire().await?.as_mut())
            .await?
            != Destination::Album
    {
        return Ok(false);
    }
    let path = PathBuf::from(&copy.path);
    let dir = root.to_owned();
    if tokio::task::spawn_blocking(move || files::sidecar(&dir, &path).is_some())
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))?
    {
        return Ok(false);
    }
    sqlx::query(
        "UPDATE track_lyrics SET pending=1,baseline=NULL,replace_confirmed=0,updated_at=?,audio_path=?
                 WHERE track_id=? AND fingerprint=? AND pending=0 AND retry_at IS NULL",
    )
    .bind(&copy.updated_at)
    .bind(&copy.path)
    .bind(id)
    .bind(&copy.fingerprint)
    .execute(db.write())
    .await?;
    flush(db, root, id).await
}

pub struct Issue {
    pub album: i64,
    pub track: i64,
    pub folder: PathBuf,
    pub path: String,
    pub kind: String,
    pub failure: Option<Reason>,
    pub revision: String,
}

pub async fn issues(db: &Db) -> sqlx::Result<Vec<Issue>> {
    issues_on(db.read().acquire().await?.as_mut()).await
}

pub(crate) async fn issues_on(conn: &mut sqlx::SqliteConnection) -> sqlx::Result<Vec<Issue>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        album: i64,
        track: i64,
        path: String,
        issue: String,
        failure: Option<String>,
        revision: String,
    }
    // Bulk equivalent of lyrics_ambiguous. Start from the indexed stems and
    // reserved names instead of probing every reference for every recording.
    let rows: Vec<Row> = sqlx::query_as(
        "WITH ambiguous AS MATERIALIZED (
         SELECT t.id FROM (
           SELECT rtrim(path,'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789') AS stem
           FROM tracks WHERE missing_since IS NULL GROUP BY 1 HAVING count(*)>1
         ) d CROSS JOIN tracks t
         WHERE t.missing_since IS NULL AND rtrim(t.path,'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789')=d.stem
         UNION
         SELECT t.id FROM track_lyrics l CROSS JOIN tracks owner CROSS JOIN tracks t
         WHERE l.preferred_path IS NOT NULL AND substr(l.preferred_path,-3) IN ('lrc','txt')
         AND owner.id=l.track_id AND owner.fingerprint=l.fingerprint AND t.missing_since IS NULL
         AND t.id<>l.track_id AND rtrim(t.path,'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789')=substr(l.preferred_path,1,length(l.preferred_path)-3)
         UNION
         SELECT t.id FROM lyrics_references r CROSS JOIN albums a CROSS JOIN folders f CROSS JOIN tracks t INDEXED BY tracks_by_lyrics_name
         WHERE a.id=r.album_id AND f.id=a.folder_id AND t.missing_since IS NULL AND t.album_id=a.id AND t.id<>r.track_id
         AND substr(r.path,-3) IN ('lrc','txt')
         AND rtrim(t.path,'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789')=
          (CASE WHEN f.path='' THEN '' ELSE f.path||'/' END)||substr(r.path,1,length(r.path)-3)
        )
        SELECT t.album_id AS album,t.id AS track,t.path,coalesce(l.issue,CASE l.pending WHEN 1 THEN 'lyrics_pending' ELSE 'lyrics_timing' END) AS issue,l.failure,
                coalesce(l.updated_at,'') || ':' || t.fingerprint AS revision
         FROM track_lyrics l CROSS JOIN tracks t ON t.id=l.track_id
         WHERE t.missing_since IS NULL AND l.fingerprint=t.fingerprint
           AND NOT EXISTS (SELECT 1 FROM ambiguous a WHERE a.id=t.id)
            AND (l.pending=1 OR l.issue IS NOT NULL OR (
            abs(t.duration_ms-l.duration_ms)>1000
            AND json_extract(l.body,'$[0].start') IS NOT NULL))
         UNION ALL
         SELECT t.album_id,t.id,t.path,'lyrics_ambiguous',NULL,t.fingerprint
         FROM ambiguous a JOIN tracks t ON t.id=a.id"
    ).fetch_all(conn).await?;
    Ok(rows
        .into_iter()
        .map(|r| Issue {
            album: r.album,
            track: r.track,
            folder: Path::new(&r.path)
                .parent()
                .unwrap_or(Path::new(""))
                .to_owned(),
            path: r.path,
            kind: r.issue,
            failure: r
                .failure
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok()),
            revision: r.revision,
        })
        .collect())
}
