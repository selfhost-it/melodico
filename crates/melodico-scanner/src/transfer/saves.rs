//! Live save counters are separate from the historical result of an export.
use melodico_core::{config::media::Reason, db::Db};
use serde::Serialize;

#[derive(Default, Serialize, utoipa::ToSchema)]
#[schema(as=CollectionSaves)]
pub struct Saves {
    pub done: i64,
    pub pending: i64,
    pub conflicts: i64,
}

#[derive(Serialize)]
pub struct Failure {
    pub album_id: i64,
    pub kind: String,
    pub item_id: i64,
    pub reason: Reason,
    pub conflict: bool,
    pub revision: String,
    pub folder: std::path::PathBuf,
    pub target: Option<String>,
}

pub async fn failures(db: &Db) -> sqlx::Result<Vec<Failure>> {
    failures_on(db.read().acquire().await?.as_mut()).await
}

pub(crate) async fn failures_on(conn: &mut sqlx::SqliteConnection) -> sqlx::Result<Vec<Failure>> {
    let rows = sqlx::query_as::<_, (i64, String, i64, String, bool, String, String, Option<String>)>(
        "SELECT x.album_id,x.kind,x.item_id,x.reason,x.conflict,x.revision,
            CASE WHEN x.kind IN ('artist_metadata','artist_photos') THEN '.melodico/artists/'||p.uuid ELSE f.path END,
            CASE x.kind WHEN 'lyrics' THEN t.path WHEN 'portrait' THEN 'artist.jpg'
             WHEN 'artist_metadata' THEN 'artist.json' WHEN 'artist_photos' THEN 'artist.jpg'
             WHEN 'cover' THEN 'cover.jpg' END
         FROM collection_failures x JOIN albums a ON a.id=x.album_id
         JOIN folders f ON a.folder_id=f.id
         LEFT JOIN artist_profiles p ON p.artist_id=a.album_artist_id
         LEFT JOIN tracks t ON x.kind='lyrics' AND t.id=x.item_id AND t.album_id=a.id WHERE a.track_count>0 AND (x.kind NOT IN ('artist_metadata','artist_photos') OR x.item_id=p.artist_id)",
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(album_id, kind, item_id, reason, conflict, revision, path, target)| Failure {
                folder: target
                    .as_deref()
                    .filter(|_| kind == "lyrics")
                    .and_then(|s| std::path::Path::new(s).parent())
                    .map_or_else(|| path.into(), std::path::Path::to_path_buf),
                target,
                album_id,
                kind,
                item_id,
                reason: serde_json::from_str(&reason).unwrap_or(Reason::Io),
                conflict,
                revision,
            },
        )
        .collect())
}

pub async fn saves(db: &Db) -> sqlx::Result<Saves> {
    let (done,pending,conflicts)=sqlx::query_as::<_,(i64,i64,i64)>(
        "SELECT coalesce(sum(done),0),coalesce(sum(pending),0),coalesce(sum(conflict),0) FROM music_save_status"
    ).fetch_one(db.read()).await?;
    Ok(Saves {
        done,
        pending,
        conflicts,
    })
}

pub async fn queued(db: &Db) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar("SELECT DISTINCT slot FROM music_save_status WHERE pending")
        .fetch_all(db.read())
        .await
}

pub async fn results(db: &Db, prior: Vec<String>, pending: i64) -> sqlx::Result<Saves> {
    let (done, conflicts) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT count(DISTINCT slot) FILTER(WHERE done),count(DISTINCT slot) FILTER(WHERE conflict)
        FROM music_save_status WHERE slot IN (SELECT value FROM json_each(?))",
    )
    .bind(sqlx::types::Json(prior))
    .fetch_one(db.read())
    .await?;
    Ok(Saves {
        done,
        pending,
        conflicts,
    })
}
