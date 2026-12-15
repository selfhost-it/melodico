//! The values of the files back on an album and its tracks: what a new import and "Restore from
//! files" do first.

use serde_json::Value;
use sqlx::SqliteConnection;

use crate::folders;
use crate::links::{self, Ids};
use crate::refresh::Touched;
use crate::write::dir_of;

/// Whether a value of `file_tags` is missing or empty.
pub(super) fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.is_empty(),
        _ => false,
    }
}

/// Empties `override_values` on the album `album` and its tracks, and gives back to each field an
/// import had the value of the files; deletes the records of the import. The links of the tracks
/// to their artists come back from their tags; the artists and genres they leave go to `touched`.
/// The caller refreshes the album.
pub(super) async fn clear(
    db: &mut SqliteConnection,
    album: i64,
    ids: &mut Ids,
    touched: &mut Touched,
) -> sqlx::Result<()> {
    let tracks = sqlx::query!(
        "SELECT id, path, file_tags, override_values FROM tracks
         WHERE album_id = ? AND (override_values != '{}' OR deezer_track_id IS NOT NULL)",
        album
    )
    .fetch_all(&mut *db)
    .await?;
    for track in tracks {
        let tags: Value = serde_json::from_str(&track.file_tags).unwrap_or_default();
        let own: Value = serde_json::from_str(&track.override_values).unwrap_or_default();
        let credits = super::file_credits(&tags, &track.path);
        let sort_title = melodico_core::search::sort_key(&credits.title);
        let disc = tags["disc"]
            .as_i64()
            .or_else(|| folders::disc_of(dir_of(&track.path)).map(i64::from));
        let number = tags["track"].as_i64();
        let (had_title, had_disc, had_number) = (
            !own["title"].is_null(),
            !own["disc_no"].is_null(),
            !own["track_no"].is_null(),
        );
        sqlx::query!(
            "UPDATE tracks SET
                override_values = '{}', deezer_track_id = NULL,
                title = CASE WHEN ?1 THEN ?2 ELSE title END,
                sort_title = CASE WHEN ?1 THEN ?3 ELSE sort_title END,
                disc_no = CASE WHEN ?4 THEN ?5 ELSE disc_no END,
                track_no = CASE WHEN ?6 THEN ?7 ELSE track_no END,
                updated_at = unixepoch()
             WHERE id = ?8",
            had_title,
            credits.title,
            sort_title,
            had_disc,
            disc,
            had_number,
            number,
            track.id
        )
        .execute(&mut *db)
        .await?;
        if !own["artists"].is_null() {
            links::set_artists(db, ids, track.id, false, &credits, &mut touched.artists).await?;
        }
    }
    // The release date and the label come from an import only: the files give none.
    sqlx::query!(
        "UPDATE albums SET
            release_date = CASE WHEN json_extract(override_values, '$.release_date') IS NULL
                                THEN release_date ELSE json_extract(file_values, '$.release_date') END,
            label = CASE WHEN json_extract(override_values, '$.label') IS NULL
                         THEN label ELSE json_extract(file_values, '$.label') END,
            cover_source = CASE WHEN json_extract(override_values, '$.cover_source') IS NULL
                                THEN cover_source
                                ELSE coalesce(json_extract(file_values, '$.cover_source'), 'none') END,
            cover_ref = CASE WHEN json_extract(override_values, '$.cover_source') IS NULL
                             THEN cover_ref ELSE json_extract(file_values, '$.cover_ref') END,
            cover_hash = CASE WHEN json_extract(override_values, '$.cover_source') IS NULL
                              THEN cover_hash ELSE json_extract(file_values, '$.cover_hash') END,
            dominant_color = CASE WHEN json_extract(override_values, '$.cover_source') IS NULL
                                  THEN dominant_color
                                  ELSE json_extract(file_values, '$.dominant_color') END,
            override_values = '{}', deezer_album_id = NULL, updated_at = unixepoch()
         WHERE id = ?",
        album
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!("DELETE FROM track_matches WHERE album_id = ?", album)
        .execute(&mut *db)
        .await?;
    sqlx::query!("DELETE FROM deezer_imports WHERE album_id = ?", album)
        .execute(&mut *db)
        .await?;
    Ok(())
}
