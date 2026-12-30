//! The artist values a scan derives: the name shown and the counts.

use std::collections::BTreeSet;

use sqlx::SqliteConnection;

/// The normalized name of the special artist "Various Artists", whose name never changes.
const VARIOUS_NORM: &str = "various artists";

/// Names the artist `id` after the spelling most of its present tracks give, the first in
/// alphabetical order on a tie, and counts its albums, tracks and guest appearances. Its tracks are
/// those of which it is a main artist and those of its albums, as on a compilation. An artist
/// without present tracks keeps its name, and so does "Various Artists".
pub async fn refresh(db: &mut SqliteConnection, id: i64) -> sqlx::Result<()> {
    let name = sqlx::query_scalar!(
        r#"SELECT ta.name AS "name!"
           FROM track_artists ta JOIN tracks t ON t.id = ta.track_id
           WHERE ta.artist_id = ? AND t.missing_since IS NULL AND ta.name != ''
           GROUP BY ta.name
           ORDER BY COUNT(*) DESC, ta.name
           LIMIT 1"#,
        id
    )
    .fetch_optional(&mut *db)
    .await?;
    if let Some(name) = name {
        let sort_name = melodico_core::search::sort_key(&name);
        sqlx::query!(
            "UPDATE artists SET name = ?, sort_name = ?
             WHERE id = ? AND name IS NOT ? AND name_norm != ?",
            name,
            sort_name,
            id,
            name,
            VARIOUS_NORM
        )
        .execute(&mut *db)
        .await?;
    }
    // Both branches start from this artist's credits. UNION counts a track
    // credited both directly and through its album only once.
    sqlx::query!(
        "UPDATE artists SET
            album_count = (SELECT COUNT(*) FROM albums
                           WHERE album_artist_id = ?1 AND track_count > 0),
            track_count = (SELECT COUNT(*) FROM (
                SELECT ta.track_id FROM track_artists ta JOIN tracks t ON t.id = ta.track_id
                WHERE ta.artist_id = ?1 AND ta.role = 'primary' AND t.missing_since IS NULL
                UNION
                SELECT t.id FROM albums a JOIN tracks t ON t.album_id = a.id
                WHERE a.album_artist_id = ?1 AND t.missing_since IS NULL
            )),
            featured_count = (SELECT COUNT(*) FROM track_artists ta JOIN tracks t ON t.id = ta.track_id
                              WHERE ta.artist_id = ?1 AND ta.role = 'featured'
                                AND t.missing_since IS NULL)
         WHERE id = ?1",
        id
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// Deletes the artists of `ids` (every artist for `None`) that no track, album or rule of a smart
/// playlist refers to and that no user rated or saved as a favourite. Returns the ids deleted.
pub async fn delete_orphans(
    db: &mut SqliteConnection,
    ids: Option<&BTreeSet<i64>>,
) -> sqlx::Result<BTreeSet<i64>> {
    let ids = super::json_ids(ids);
    let deleted = sqlx::query_scalar!(
        r#"DELETE FROM artists
         WHERE (?1 IS NULL OR id IN (SELECT value FROM json_each(?1)))
           AND NOT EXISTS (SELECT 1 FROM track_artists WHERE artist_id = artists.id)
           AND NOT EXISTS (SELECT 1 FROM albums WHERE album_artist_id = artists.id)
           AND NOT EXISTS (SELECT 1 FROM ratings WHERE kind = 'artist' AND ref_id = artists.id)
           AND NOT EXISTS (SELECT 1 FROM favorites WHERE kind = 'artist' AND ref_id = artists.id)
           AND NOT EXISTS (SELECT 1 FROM albums
                           WHERE json_extract(file_values, '$.album_artist_id') = artists.id)
           AND NOT EXISTS (SELECT 1 FROM playlists,
                             json_each(CASE WHEN json_valid(playlists.rules) THEN playlists.rules END, '$.rules') AS rule,
                             json_each(CASE WHEN rule.type = 'object' THEN rule.value END, '$.value') AS choice
                           WHERE rule.type = 'object' AND json_extract(rule.value, '$.field') = 'artist'
                             AND choice.value = artists.id)
         RETURNING id AS "id!""#,
        ids
    )
    .fetch_all(&mut *db)
    .await?;
    Ok(deleted.into_iter().collect())
}
