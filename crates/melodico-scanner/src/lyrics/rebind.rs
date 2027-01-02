use crate::{folders::album_dir, write::dir_of};
use sqlx::SqliteConnection;
use std::path::Path;

/// Called in the audio update transaction, while the old tags are still available.
/// An instrumental flag or a negative lookup belongs strictly to that recording.
pub(crate) async fn rebind(
    db: &mut SqliteConnection,
    id: i64,
    print: &str,
    tags: &str,
    path: &str,
) -> sqlx::Result<()> {
    // The source file can stay in place when the audio moves. Retain its
    // path and digest for reads, but never transfer approval to replace it.
    let rebound: Option<(Option<String>, String, String)> = sqlx::query_as(
        "UPDATE track_lyrics SET fingerprint=?1,audio_path=?4,replace_confirmed=0,
            issue=CASE WHEN pending=1 THEN 'lyrics_pending' ELSE issue END,failure=NULL
         WHERE track_id=?2 AND EXISTS(
             SELECT 1 FROM tracks t WHERE t.id=?2 AND t.fingerprint=track_lyrics.fingerprint
             AND (t.fingerprint<>?1 OR track_lyrics.audio_path IS NOT ?4
               OR (track_lyrics.replace_confirmed=1 AND
                   json_extract(t.file_tags,'$.musicbrainz.recording') IS NOT json_extract(?3,'$.musicbrainz.recording')))
             AND (t.fingerprint=?1 OR (track_lyrics.body IS NOT NULL
              AND json_extract(t.file_tags,'$.title')=json_extract(?3,'$.title')
              AND coalesce(json_extract(t.file_tags,'$.artists[0]'),json_extract(t.file_tags,'$.album_artists[0]'))
                 =coalesce(json_extract(?3,'$.artists[0]'),json_extract(?3,'$.album_artists[0]'))
              AND json_extract(t.file_tags,'$.album') IS json_extract(?3,'$.album')
              AND json_extract(t.file_tags,'$.disc') IS json_extract(?3,'$.disc')
              AND json_extract(t.file_tags,'$.track') IS json_extract(?3,'$.track')
              AND json_extract(t.file_tags,'$.musicbrainz.recording') IS json_extract(?3,'$.musicbrainz.recording'))))
         RETURNING preferred_path, (SELECT path FROM tracks WHERE id=?2),
           (SELECT f.path FROM tracks t JOIN albums a ON a.id=t.album_id
            JOIN folders f ON f.id=a.folder_id WHERE t.id=?2)"
    ).bind(print).bind(id).bind(tags).bind(path).fetch_optional(&mut *db).await?;
    // The album move has already committed its folder change in this scan.
    // Rebase the whole relative reference, including its original disc and name.
    if let Some((Some(preferred), previous, folder)) = rebound
        && folder == album_dir(dir_of(path))
        && folder != album_dir(dir_of(&previous))
        && let Ok(relative) = Path::new(&preferred).strip_prefix(album_dir(dir_of(&previous)))
    {
        let next = Path::new(&folder).join(relative);
        sqlx::query("UPDATE track_lyrics SET preferred_path=? WHERE track_id=?")
            .bind(next.to_str())
            .bind(id)
            .execute(db)
            .await?;
    }
    Ok(())
}
