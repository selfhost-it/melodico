//! Recover local lyrics without opening audio tags or contacting a provider.
//! The regular scanner already knows which folders contain sidecars.
use super::{Sidecar, files};
use crate::{
    Scope, portable,
    progress::Observer,
    scan::{ScanError, blocking},
    sync,
};
use melodico_core::{db::Db, library::lyrics::newer_reference};
use serde_json::{Value, json};
use sqlx::SqliteConnection;
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};

pub(crate) async fn scan(
    db: &Db,
    root: &Path,
    scope: &Scope,
    folders: &BTreeSet<String>,
    observer: &dyn Observer,
) -> Result<(), ScanError> {
    let ids = scope.album_ids(db, |_| true).await?;
    let albums: Vec<(i64, String)> = sqlx::query_as(
        "SELECT a.id,f.path FROM albums a JOIN folders f ON a.folder_id=f.id
         WHERE a.id IN (
             SELECT t.album_id FROM json_each(?) p CROSS JOIN folders d ON p.value=d.path
               CROSS JOIN tracks t ON t.folder_id=d.id WHERE t.missing_since IS NULL
             UNION ALL SELECT album_id FROM album_documents
               WHERE ?2 IS NULL AND instr(state,'\"lyrics\":')>0
             UNION ALL SELECT album_id FROM album_documents
               WHERE album_id IN (SELECT value FROM json_each(?2)) AND instr(state,'\"lyrics\":')>0
         )",
    )
    .bind(json!(folders).to_string())
    .bind(ids)
    .fetch_all(db.read())
    .await?;
    for (album, folder) in albums {
        if observer.cancelled() {
            break;
        }
        // A disc may have no text file when the document marks a track
        // instrumental. recover limits the actual reads to tracks in scope.
        recover(db, album, &folder, root, None, scope).await?;
    }
    if !observer.cancelled() {
        sync::issues::after_scan(db).await?;
    }
    Ok(())
}

/// Used after a successful full music scan on servers with a legacy mirror.
/// A missing mirror never removes an earlier recovery.
pub async fn recover_legacy(
    db: &Db,
    music: &Path,
    mirror: &Path,
    cancelled: impl Fn() -> bool + Sync,
) -> Result<(), ScanError> {
    let check = mirror.to_owned();
    if blocking(move || files::mirror_root(&check).is_err()).await? {
        tracing::warn!("legacy lyrics folder unavailable, keeping previously recovered copies");
        return Ok(());
    }
    let albums: Vec<(i64, String)> = sqlx::query_as(
        "SELECT a.id,f.path FROM albums a
        JOIN folders f ON f.id=a.folder_id WHERE a.track_count>0",
    )
    .fetch_all(db.read())
    .await?;
    for (album, folder) in albums {
        if cancelled() {
            break;
        }
        recover(db, album, &folder, music, Some(mirror), &Scope::Full).await?;
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Track {
    id: i64,
    path: String,
    fingerprint: String,
    duration_ms: i64,
    previous_ms: Option<i64>,
    updated_at: Option<String>,
    body: Option<String>,
    baseline: Option<String>,
    preferred_path: Option<String>,
    origin: Option<String>,
    pending: bool,
    ambiguous: bool,
}

struct Entry {
    id: i64,
    body: Option<String>,
    origin: &'static str,
    stamp: Option<String>,
    preferred_path: Option<String>,
    duration: i64,
}

impl Track {
    fn local(
        &self,
        root: &Path,
        folder: &Path,
        lyrics: &Value,
        choices: &HashSet<(i64, PathBuf)>,
    ) -> (Option<Sidecar>, Option<PathBuf>) {
        let path = Path::new(&self.path);
        let saved = self.preferred_path.as_deref().map(PathBuf::from);
        let mut candidates = ["synced", "plain"]
            .into_iter()
            .filter_map(|key| lyrics[key].as_str().map(|name| folder.join(name)))
            .collect::<Vec<_>>();
        if let Some(saved) = saved
            && !newer_reference(self.updated_at.as_deref(), lyrics["updatedAt"].as_str())
            && candidates.first() != Some(&saved)
        {
            candidates.insert(0, saved);
        }
        for candidate in candidates {
            let key = (self.id, candidate);
            if choices.contains(&key)
                && let Some(file) = files::explicit(root, path, &key.1)
            {
                return (Some(file), Some(key.1));
            }
        }
        if self.ambiguous {
            return (None, None);
        }
        (files::sidecar(root, path), None)
    }

    fn recover(
        &self,
        file: Option<Sidecar>,
        preference: Option<&Path>,
        document: &Value,
        legacy: Option<&Path>,
    ) -> Option<Entry> {
        if self.pending {
            return None;
        }
        let lyrics = &document["lyrics"];
        let mut entry = Entry {
            id: self.id,
            body: None,
            origin: "album",
            stamp: None,
            preferred_path: None,
            duration: self.duration_ms,
        };
        let local = if let Some(mirror) = legacy {
            if self.ambiguous || file.is_some() || self.origin.as_deref() == Some("album") {
                return None;
            }
            let old = files::mirror_sidecar(mirror, Path::new(&self.path))?;
            if self.baseline.as_ref() == Some(&old.revision) {
                return None;
            }
            entry.origin = "external";
            Some(old.lines)
        } else if let Some(sidecar) = file {
            if sidecar.matches_baseline(self.baseline.as_deref()) {
                return None;
            }
            entry.preferred_path = preference.and_then(Path::to_str).map(str::to_owned);
            let hash = sidecar.revision.rsplit_once(':')?.1;
            if lyrics["sha256"] == hash {
                entry.stamp = lyrics["updatedAt"].as_str().map(str::to_owned);
                if lyrics["source"] == "lrclib" {
                    entry.origin = "lrclib";
                }
            }
            Some(sidecar.lines)
        } else if self.body.is_none()
            && lyrics["instrumental"] == true
            && document["fingerprint"] == self.fingerprint
        {
            entry.origin = if lyrics["source"] == "lrclib" {
                "lrclib"
            } else {
                "album"
            };
            entry.stamp = lyrics["updatedAt"].as_str().map(str::to_owned);
            None
        } else {
            return None;
        };
        if let Some(lines) = local {
            entry.body = serde_json::to_string(&lines).ok();
            if entry.body == self.body {
                if self.preferred_path == entry.preferred_path {
                    return None;
                }
                if self.origin.as_deref() == Some("lrclib") {
                    entry.origin = "lrclib";
                }
            }
            if lines.first()?.start.is_some() {
                entry.duration = lyrics["durationMs"]
                    .as_i64()
                    .or(self.previous_ms)
                    .or_else(|| document["durationMs"].as_i64())
                    .unwrap_or(self.duration_ms);
            }
        }
        Some(entry)
    }
}

async fn recover(
    db: &Db,
    album: i64,
    folder: &str,
    root: &Path,
    legacy: Option<&Path>,
    scope: &Scope,
) -> Result<(), ScanError> {
    let _guard = sync::lock(album).await;
    let tracks: Vec<Track> = sqlx::query_as(
        "SELECT t.id,t.path,t.fingerprint,t.duration_ms,l.body,l.duration_ms AS previous_ms,
            l.origin,l.updated_at,l.baseline,l.preferred_path,coalesce(l.pending,0) AS pending,
            EXISTS (SELECT 1 FROM lyrics_ambiguous a WHERE a.id=t.id) AS ambiguous
         FROM tracks t LEFT JOIN track_lyrics l ON l.track_id=t.id AND l.fingerprint=t.fingerprint
         WHERE t.album_id=? AND t.missing_since IS NULL",
    )
    .bind(album)
    .fetch_all(db.read())
    .await?;
    let selections: Vec<(i64, String)> =
        sqlx::query_as("SELECT track_id,path FROM exclusive_lyrics WHERE album_id=?")
            .bind(album)
            .fetch_all(db.read())
            .await?;
    let state = portable::load(db.read().acquire().await?.as_mut(), album)
        .await?
        .unwrap_or_default();
    let (root, folder, legacy, scope) = (
        root.to_owned(),
        PathBuf::from(folder),
        legacy.map(Path::to_owned),
        scope.clone(),
    );
    let entries = blocking(move || {
        let choices = selections
            .into_iter()
            .map(|(id, path)| (id, PathBuf::from(path)))
            .collect();
        let documents: HashMap<_, _> = state
            .ids
            .iter()
            .enumerate()
            .filter_map(|(i, &id)| {
                let shown = &state.visible["tracks"][i];
                if state.pending && !shown["lyrics"].is_null() {
                    return Some((id, shown));
                }
                let n = (*state.bindings.get(i)?)?;
                Some((id, &state.file["tracks"][n]))
            })
            .collect();
        // An unmatched document must never supply a transcript or an instrumental
        // flag. Its old duration can still warn about a same-name LRC.
        let prior: HashMap<_, _> = state.file["tracks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| Some((folder.join(t["path"].as_str()?), t["durationMs"].as_i64()?)))
            .collect();
        let disputed = state.disputed_lyrics();
        tracks
            .iter()
            .filter(|t| scope.contains(&t.path) && !disputed.contains(&t.id))
            .filter_map(|t| {
                let path = Path::new(&t.path);
                let doc = documents.get(&t.id).copied().unwrap_or(&Value::Null);
                let (local, preference) = t.local(&root, &folder, &doc["lyrics"], &choices);
                let mut entry = t.recover(local, preference.as_deref(), doc, legacy.as_deref())?;
                if doc.is_null()
                    && t.previous_ms.is_none()
                    && let Some(ms) = prior.get(path)
                {
                    entry.duration = *ms;
                }
                Some(entry)
            })
            .collect::<Vec<_>>()
    })
    .await?;
    if !entries.is_empty() {
        let mut tx = db.begin_write().await?;
        for entry in entries {
            entry.save(&mut tx).await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

impl Entry {
    async fn save(&self, db: &mut SqliteConnection) -> sqlx::Result<()> {
        sqlx::query(
                "INSERT INTO track_lyrics(track_id,fingerprint,body,origin,updated_at,duration_ms,audio_path,preferred_path)
                 SELECT id,fingerprint,?,?,coalesce(?,strftime('%Y-%m-%dT%H:%M:%fZ','now')),?,path,?
                 FROM tracks WHERE id=? AND missing_since IS NULL
                 ON CONFLICT(track_id) DO UPDATE SET fingerprint=excluded.fingerprint,body=excluded.body,
                    origin=excluded.origin,updated_at=excluded.updated_at,duration_ms=excluded.duration_ms,
                    audio_path=excluded.audio_path,preferred_path=excluded.preferred_path,retry_at=NULL,baseline=NULL,replace_confirmed=0,issue=NULL,failure=NULL
                 WHERE pending=0 AND NOT EXISTS (
                     SELECT 1 FROM collection_failures x JOIN tracks t ON t.id=x.item_id AND t.album_id=x.album_id
                     WHERE x.kind='lyrics' AND t.id=excluded.track_id AND track_lyrics.fingerprint=t.fingerprint)
                    AND (track_lyrics.body IS NOT excluded.body OR track_lyrics.retry_at IS NOT NULL
                    OR track_lyrics.preferred_path IS NOT excluded.preferred_path
                    OR track_lyrics.fingerprint<>excluded.fingerprint OR track_lyrics.issue IS NOT NULL)"
            ).bind(&self.body).bind(self.origin).bind(&self.stamp).bind(self.duration).bind(&self.preferred_path).bind(self.id).execute(db).await?;
        Ok(())
    }
}

/// A legacy mirror is optional and read-only. Only a full, successful music
/// scan can initiate recovery, with the same cancellation token as that scan.
pub fn include_legacy(
    jobs: &mut [(&str, melodico_core::jobs::JobFn)],
    db: &Db,
    root: &Path,
    mirror: &Path,
) {
    let Some((_, work)) = jobs.iter_mut().find(|(kind, _)| *kind == crate::KIND) else {
        return;
    };
    let (scan, db, root, mirror) = (work.clone(), db.clone(), root.to_owned(), mirror.to_owned());
    *work = std::sync::Arc::new(move |job| {
        let full = job.params()["audiobooks"] != true && job.params().get("folders").is_none();
        let token = job.token();
        let task = scan(job);
        let (db, root, mirror) = (db.clone(), root.clone(), mirror.clone());
        Box::pin(async move {
            task.await?;
            if full && !token.is_cancelled() {
                recover_legacy(&db, &root, &mirror, || token.is_cancelled())
                    .await
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        })
    });
}
