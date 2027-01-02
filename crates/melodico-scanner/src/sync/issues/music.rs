use super::{Current, EditionStats, SyncIssue};
use crate::{
    covers, fingerprint, lyrics,
    portable::{self, State},
    transfer,
};
use melodico_core::config::media::MediaRoot::Music;
use serde_json::{Value, json};
use sqlx::{SqliteConnection, types::Json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

impl State {
    pub(crate) fn edition_signature(&self) -> String {
        let input = json!([
            self.observed_hash,
            self.ids,
            self.track_releases,
            self.missing,
            self.tags
        ]);
        covers::hash(input.to_string().as_bytes())
    }
}

pub(super) async fn unchanged(root: &Path, folder: &str, s: &State) -> bool {
    let dir = root.to_owned();
    let path = folder.to_owned();
    let expected = s.observed_hash.clone();
    let tracks = s.tags["tracks"].clone();
    let live = s.ids.len() - s.missing.len();
    tokio::task::spawn_blocking(move || {
        let Some(tracks) = tracks.as_array() else { return false };
        if live == 0 || live > tracks.len() {
            return false;
        }
        for track in &tracks[..live] {
            let Some(name) = track["path"].as_str() else { return false };
            let actual = lyrics::open_audio(&dir, &Path::new(&path).join(name))
                .and_then(fingerprint::opened);
            if !actual.is_ok_and(|value| track["fingerprint"] == value) {
                return false;
            }
        }
        let Ok(folder) = portable::directory(&dir, Path::new(&path)) else { return false };
        matches!(portable::read(&folder), portable::Document::Valid { hash, .. } if Some(hash.as_str()) == expected.as_deref())
    })
    .await
    .unwrap_or(false)
}

fn stats(source: &Value, limit: usize) -> EditionStats {
    let mut discs = BTreeSet::new();
    let mut duration_ms = 0_u64;
    let mut tracks = 0;
    for track in source["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .take(limit)
    {
        tracks += 1;
        discs.insert(track["disc"]["value"].as_u64().unwrap_or(1));
        duration_ms = duration_ms.saturating_add(track["durationMs"].as_u64().unwrap_or_default());
    }
    EditionStats {
        tracks,
        discs: discs.len(),
        duration_ms,
    }
}

fn document(items: &mut Current, id: i64, s: State) {
    let new = |kind: &str| SyncIssue::new(Music, Some(id), "metadata", kind);
    if let Some(kind) = s.issue.as_deref() {
        let mut row = new(kind);
        let key = format!("document:{id}");
        row.pending = usize::from(s.pending);
        if kind == "ambiguous" {
            super::recordings::describe(&mut row, &s);
            let count = row.tracks;
            row.record(
                items,
                key,
                (s.edition_signature(), &s.bindings, &s.track_albums, count),
            );
        } else if kind == "edition" {
            row.before = Some(stats(&s.file, usize::MAX));
            row.after = Some(stats(&s.tags, s.ids.len() - s.missing.len()));
            items.insert(key, (s.edition_signature(), row));
        } else {
            row.detail = s.detail.as_deref().map(|d| {
                d.strip_prefix("unsupported schema version ")
                    .unwrap_or(d)
                    .to_owned()
            });
            row.record(items, key, &s.observed_hash);
        }
    }
    if !s.conflicts.is_empty() {
        let mut row = new("conflict");
        row.detail = s.conflicts.first().cloned();
        row.pending = usize::from(s.pending);
        let kept: Vec<_> = s.conflicts.iter().map(|p| s.visible.pointer(p)).collect();
        row.record(items, format!("conflict:{id}"), (&s.alternatives, kept));
    }
    if s.failure.is_some() || (s.pending && s.issue.is_none() && s.conflicts.is_empty()) {
        let mut row = new("pending");
        row.waiting(s.failure);
        row.record(items, format!("metadata:{id}"), &s.local);
    }
    if s.cover.conflict || s.cover.pending {
        let mut row = SyncIssue::new(Music, Some(id), "covers", "pending");
        row.detail = Some("cover.jpg".into());
        if s.cover.conflict {
            row.kind = "cover_changed".into();
        } else {
            row.waiting(s.cover.failure);
        }
        row.record(items, format!("cover:{id}"), s.cover);
    }
}

fn relative(path: String) -> Option<String> {
    Path::new(&path)
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
        .then_some(path)
}

pub(super) async fn collect(conn: &mut SqliteConnection, items: &mut Current) -> sqlx::Result<()> {
    let docs = sqlx::query_as::<_, (i64, Json<State>)>(
        "SELECT album_id,state FROM album_documents INDEXED BY sync_documents WHERE
         json_extract(state,'$.issue') IS NOT NULL OR json_array_length(state,'$.conflicts') > 0
         OR json_extract(state,'$.pending') OR json_extract(state,'$.cover.pending')
         OR json_extract(state,'$.cover.conflict') OR json_extract(state,'$.failure') IS NOT NULL",
    )
    .fetch_all(&mut *conn)
    .await?;
    for (id, Json(state)) in docs {
        document(items, id, state);
    }
    for problem in lyrics::issues_on(conn).await? {
        let mut row = SyncIssue::new(Music, Some(problem.album), "lyrics", &problem.kind);
        row.folder = problem.folder.to_string_lossy().into_owned();
        row.detail = relative(problem.path);
        if problem.kind == "lyrics_pending" {
            row.kind = "pending".into();
            row.waiting(problem.failure);
        }
        row.record(items, format!("lyrics:{}", problem.track), problem.revision);
    }
    for problem in transfer::failures_on(conn).await? {
        let category = match problem.kind.as_str() {
            "cover" | "portrait" | "artist_photos" => "covers",
            "lyrics" => "lyrics",
            _ => "metadata",
        };
        let mut row = SyncIssue::new(Music, Some(problem.album_id), category, "file_conflict");
        row.folder = problem.folder.to_string_lossy().into_owned();
        row.detail = problem.target.and_then(relative);
        if !problem.conflict {
            row.waiting(Some(problem.reason));
        }
        match problem.kind.as_str() {
            "artist_metadata" => row.kind = "shared_profile".into(),
            "artist_photos" => row.kind = "shared_photo".into(),
            _ => {}
        }
        row.record(
            items,
            format!(
                "transfer:{}:{}:{}",
                problem.album_id, problem.kind, problem.item_id
            ),
            problem.revision,
        );
    }
    pictures(conn, items).await?;
    shared_artists(conn, items).await?;
    if items.is_empty() {
        return Ok(());
    }
    let ids: BTreeSet<_> = items
        .values()
        .filter_map(|(_, item)| item.work_id)
        .collect();
    let rows=sqlx::query_as::<_,(i64,String,String,String)>(
        "SELECT a.id,a.title,coalesce(r.name,''),f.path FROM albums a JOIN folders f ON a.folder_id=f.id
         LEFT JOIN artists r ON r.id=a.album_artist_id WHERE a.track_count>0 AND a.id IN (SELECT value FROM json_each(?))")
         .bind(Json(ids)).fetch_all(conn).await?;
    let albums: BTreeMap<_, _> = rows
        .into_iter()
        .map(|(id, t, c, f)| (id, (t, c, f)))
        .collect();
    items.retain(|_, (_, item)| {
        let Some((title, creator, path)) = item.work_id.and_then(|id| albums.get(&id)) else {
            return false;
        };
        item.title.clone_from(title);
        item.creator.clone_from(creator);
        if item.folder.is_empty() {
            item.folder.clone_from(path);
        }
        if !Path::new(&item.folder)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            item.folder.clear();
        }
        true
    });
    Ok(())
}

async fn pictures(conn: &mut SqliteConnection, items: &mut Current) -> sqlx::Result<()> {
    let rows = sqlx::query_as::<_, (i64, Option<String>, bool, Option<String>)>(
        "SELECT c.album_id,c.photo_hash,1,NULL FROM artist_copies c JOIN albums a
            ON a.id=c.album_id AND c.artist_id=a.album_artist_id WHERE c.photo_conflict
        UNION ALL
        SELECT u.album_id,p.photo_hash,u.conflict,u.failure FROM artist_updates u
           JOIN albums a ON a.id=u.album_id AND a.album_artist_id=u.artist_id
           JOIN artist_profiles p ON p.artist_id=u.artist_id WHERE u.portrait",
    )
    .fetch_all(conn)
    .await?;
    for (album, hash, conflict, failure) in rows {
        let mut row = SyncIssue::new(Music, Some(album), "covers", "artist_photo");
        row.detail = Some("artist.jpg".into());
        if !conflict {
            row.kind = "pending".into();
            row.waiting(failure.and_then(|s| serde_json::from_str(&s).ok()));
        }
        row.record(items, format!("artist_photo:{album}"), (hash, conflict));
    }
    Ok(())
}

async fn shared_artists(conn: &mut SqliteConnection, items: &mut Current) -> sqlx::Result<()> {
    // One report per identity. Include every disputed version in the revision
    // so muting an alert is not carried across later changes.
    for (artist,album,profile) in sqlx::query_as::<_, (i64,i64,String)>(
        "SELECT c.artist_id,min(c.album_id),json_group_array(c.profile ORDER BY c.album_id)
         FROM artist_copies c JOIN albums a ON a.id=c.album_id
         AND a.album_artist_id=c.artist_id WHERE c.profile_conflict AND c.profile IS NOT NULL AND a.track_count>0
         GROUP BY c.artist_id")
        .fetch_all(&mut *conn).await?
    {
        SyncIssue::new(Music, Some(album), "metadata", "artist_profile").record(
            items,format!("legacy_artist:{artist}"),profile,
        );
    }
    for (artist,album,uuid,photo,hash,failure,conflict) in sqlx::query_as::<_, (i64,i64,String,bool,Option<String>,Option<String>,bool)>(
        "WITH problems AS (
            SELECT artist_id,uuid,0 photo,iif(conflict,observed,hash) hash,failure,conflict FROM shared_profiles WHERE conflict OR pending
            UNION ALL SELECT artist_id,uuid,1,iif(conflict,observed,hash),failure,conflict FROM shared_portraits WHERE conflict OR pending
         ) SELECT p.artist_id,min(a.id),p.uuid,photo,hash,failure,conflict FROM problems p
           JOIN albums a ON a.album_artist_id=p.artist_id WHERE a.track_count>0 GROUP BY p.artist_id,photo")
        .fetch_all(conn).await?
    {
        let (category,kind,name)=if photo{("covers","shared_photo","artist.jpg")}else{("metadata","shared_profile","artist.json")};
        let mut row=SyncIssue::new(Music,Some(album),category,kind);
        row.folder=crate::artists::shared::folder(&uuid);
        row.detail=Some(name.into());
        if !conflict{
            row.pending=1;
            row.reason=failure.as_deref().and_then(|s|serde_json::from_str(s).ok());
        }
        row.record(items,format!("{kind}:{artist}"),(hash,failure,conflict));
    }
    Ok(())
}
