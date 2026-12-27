//! The genre values a scan derives: the name shown.

use std::collections::BTreeSet;

use sqlx::SqliteConnection;

/// Names the genre `id` after the spelling most of its present tracks give; the first in
/// alphabetical order on a tie. A genre without present tracks keeps its name.
pub async fn refresh(db: &mut SqliteConnection, id: i64) -> sqlx::Result<()> {
    let name = sqlx::query_scalar!(
        r#"SELECT tg.name AS "name!"
           FROM track_genres tg JOIN tracks t ON t.id = tg.track_id
           WHERE tg.genre_id = ? AND t.missing_since IS NULL AND tg.name != ''
           GROUP BY tg.name
           ORDER BY COUNT(*) DESC, tg.name
           LIMIT 1"#,
        id
    )
    .fetch_optional(&mut *db)
    .await?;
    if let Some(name) = name {
        sqlx::query!(
            "UPDATE genres SET name = ? WHERE id = ? AND name IS NOT ?",
            name,
            id,
            name
        )
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

/// Deletes the genres of `ids` (every genre for `None`) that no track, album or rule of a smart
/// playlist refers to. Returns the ids deleted.
pub async fn delete_orphans(
    db: &mut SqliteConnection,
    ids: Option<&BTreeSet<i64>>,
) -> sqlx::Result<BTreeSet<i64>> {
    let ids = super::json_ids(ids);
    let deleted = sqlx::query_scalar!(
        r#"DELETE FROM genres
         WHERE (?1 IS NULL OR id IN (SELECT value FROM json_each(?1)))
           AND NOT EXISTS (SELECT 1 FROM track_genres WHERE genre_id = genres.id)
           AND NOT EXISTS (SELECT 1 FROM album_genres WHERE genre_id = genres.id)
           AND NOT EXISTS (SELECT 1 FROM albums WHERE genre_primary_id = genres.id)
           AND NOT EXISTS (SELECT 1 FROM albums
                           WHERE json_extract(file_values, '$.genre_primary_id') = genres.id)
           AND NOT EXISTS (SELECT 1 FROM playlists,
                             json_each(CASE WHEN json_valid(playlists.rules) THEN playlists.rules END, '$.rules') AS rule,
                             json_each(CASE WHEN rule.type = 'object' THEN rule.value END, '$.value') AS choice
                           WHERE rule.type = 'object' AND json_extract(rule.value, '$.field') = 'genre'
                             AND choice.value = genres.id)
         RETURNING id AS "id!""#,
        ids
    )
    .fetch_all(&mut *db)
    .await?;
    Ok(deleted.into_iter().collect())
}
