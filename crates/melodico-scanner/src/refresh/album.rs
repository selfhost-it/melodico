//! The values an album takes from its present tracks: title, year and format, artist,
//! genres, counts. A value in `override_values` (an import or an edit) wins over the
//! one the files give, which `file_values` keeps.

use std::collections::BTreeSet;

use sqlx::SqliteConnection;

use super::Touched;
use crate::folders;
use crate::imports;
use crate::links::{self, Ids};
use crate::summary::{
    AlbumArtist, Credit, Format, VARIOUS_ARTISTS, album_artist, format_summary, most_frequent,
};

/// Brings up to date the album `id`, and adds to `touched` its old and new artist and its old
/// genres. An album without present tracks keeps its values, its counts aside.
pub async fn refresh(
    db: &mut SqliteConnection,
    id: i64,
    ids: &mut Ids,
    touched: &mut Touched,
) -> sqlx::Result<()> {
    let tracks = sqlx::query!(
        r#"SELECT json_extract(file_tags, '$.album') AS "album?: String",
                  json_extract(file_tags, '$.year') AS "year?: i64",
                  json_extract(file_tags, '$.album_artists[0]') AS "album_artist?: String",
                  json_extract(file_tags, '$.compilation') AS "compilation?: bool",
                  (SELECT artist_id FROM track_artists ta
                   WHERE ta.track_id = tracks.id AND ta.role = 'primary') AS "main?: i64",
                  (SELECT genre_id FROM track_genres tg
                   WHERE tg.track_id = tracks.id AND tg.position = 0) AS "genre?: i64",
                  codec, container, bit_depth, sample_rate, bitrate
           FROM tracks
           WHERE album_id = ? AND missing_since IS NULL
           ORDER BY disc_no, track_no, path"#,
        id
    )
    .fetch_all(&mut *db)
    .await?;
    let album = sqlx::query!(
        r#"SELECT f.name, a.album_artist_id,
                  json_extract(a.override_values, '$.genres') AS "genres?: String"
           FROM albums a JOIN folders f ON f.id = a.folder_id WHERE a.id = ?"#,
        id
    )
    .fetch_optional(&mut *db)
    .await?;
    // A purge deletes the albums left without tracks.
    let Some(album) = album else {
        return Ok(());
    };
    touched.artists.extend(album.album_artist_id);
    counts(db, id).await?;
    if tracks.is_empty() {
        return Ok(());
    }
    let credits: Vec<Credit> = tracks
        .iter()
        .map(|t| Credit {
            album_artist: t.album_artist.clone(),
            main: t.main,
            compilation: t.compilation.unwrap_or(false),
        })
        .collect();
    let compilation = credits.iter().any(|c| c.compilation);
    let file_artist = file_artist(db, ids, id, &credits).await?;
    touched.artists.insert(file_artist);
    let artist = artist(db, ids, &credits).await?;
    touched.artists.insert(artist);
    let genre = most_frequent(tracks.iter().filter_map(|t| t.genre));
    set_genres(db, id, genre, album.genres.as_deref(), &mut touched.genres).await?;
    let title = most_frequent(tracks.iter().filter_map(|t| t.album.as_deref()))
        .unwrap_or_else(|| folders::title(&album.name))
        .to_owned();
    let year = most_frequent(tracks.iter().filter_map(|t| t.year));
    let formats: Vec<Format<'_>> = tracks
        .iter()
        .map(|t| Format {
            codec: &t.codec,
            container: &t.container,
            bit_depth: t.bit_depth,
            sample_rate: t.sample_rate,
            bitrate: t.bitrate,
        })
        .collect();
    let format = format_summary(&formats);
    let file_values = serde_json::json!({
        "title": title,
        "year": year,
        "album_artist_id": file_artist,
        "genre_primary_id": genre,
    })
    .to_string();
    let sort_title = melodico_core::search::sort_key(&title);
    // A patch, not a replace: the cover keys of `file_values` belong to `covers::update`, which an
    // import or a restore does not run.
    sqlx::query!(
        "UPDATE albums SET
            file_values = json_patch(file_values, ?),
            title = coalesce(json_extract(override_values, '$.title'), ?),
            sort_title = coalesce(json_extract(override_values, '$.sort_title'), ?),
            year = coalesce(json_extract(override_values, '$.year'), ?),
            format_summary = ?,
            album_artist_id = coalesce(json_extract(override_values, '$.album_artist_id'), ?),
            is_compilation = coalesce(json_extract(override_values, '$.compilation'), ?),
            genre_primary_id = coalesce(json_extract(override_values, '$.genre_primary_id'), ?),
            updated_at = unixepoch()
         WHERE id = ?",
        file_values,
        title,
        sort_title,
        year,
        format,
        artist,
        compilation,
        genre,
        id
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// Counts the present tracks of the album `id`, its discs, duration and size.
async fn counts(db: &mut SqliteConnection, id: i64) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE albums SET (track_count, disc_count, duration_ms, total_size) = (
            SELECT COUNT(*), COUNT(DISTINCT coalesce(disc_no, 1)),
                   coalesce(SUM(duration_ms), 0), coalesce(SUM(file_size), 0)
            FROM tracks WHERE album_id = ?1 AND missing_since IS NULL)
         WHERE id = ?1",
        id
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// The id of the artist of an album of `tracks`, created if missing.
async fn artist(db: &mut SqliteConnection, ids: &mut Ids, tracks: &[Credit]) -> sqlx::Result<i64> {
    match album_artist(tracks) {
        AlbumArtist::Tagged(name) => links::artist(db, ids, &name).await,
        AlbumArtist::Main(id) => Ok(id),
        AlbumArtist::Various => links::artist(db, ids, VARIOUS_ARTISTS).await,
    }
}

/// The id of the artist the files give the album `id`, of `credits` (one per present track, in the
/// order of `refresh`): a track whose artists come from an import counts with the main artist of its
/// tags, so the import of another artist leaves `file_values` as the files are.
async fn file_artist(
    db: &mut SqliteConnection,
    ids: &mut Ids,
    id: i64,
    credits: &[Credit],
) -> sqlx::Result<i64> {
    let tracks = sqlx::query!(
        r#"SELECT path, CASE WHEN json_extract(override_values, '$.artists') IS NULL THEN NULL
                             ELSE file_tags END AS "imported?: String"
           FROM tracks
           WHERE album_id = ? AND missing_since IS NULL
           ORDER BY disc_no, track_no, path"#,
        id
    )
    .fetch_all(&mut *db)
    .await?;
    let mut credits = credits.to_vec();
    for (track, credit) in tracks.iter().zip(&mut credits) {
        let Some(tags) = &track.imported else {
            continue;
        };
        let tags = serde_json::from_str(tags).unwrap_or_default();
        credit.main = match imports::file_credits(&tags, &track.path).main {
            Some(name) => Some(links::artist(db, ids, &name).await?),
            None => None,
        };
    }
    artist(db, ids, &credits).await
}

/// Gives the album `id` every genre of its present tracks, `primary` marked, or the genres of a
/// Deezer import (`own`, a JSON array of ids, the first the primary), and adds the genres it had to
/// `touched`.
async fn set_genres(
    db: &mut SqliteConnection,
    id: i64,
    primary: Option<i64>,
    own: Option<&str>,
    touched: &mut BTreeSet<i64>,
) -> sqlx::Result<()> {
    let old = sqlx::query_scalar!(
        "DELETE FROM album_genres WHERE album_id = ? RETURNING genre_id",
        id
    )
    .fetch_all(&mut *db)
    .await?;
    touched.extend(old);
    if let Some(own) = own {
        sqlx::query!(
            "INSERT INTO album_genres (album_id, genre_id, is_primary)
             SELECT ?, value, key = 0 FROM json_each(?)",
            id,
            own
        )
        .execute(&mut *db)
        .await?;
        return Ok(());
    }
    sqlx::query!(
        "INSERT INTO album_genres (album_id, genre_id, is_primary)
         SELECT DISTINCT ?, tg.genre_id, tg.genre_id IS ?
         FROM track_genres tg JOIN tracks t ON t.id = tg.track_id
         WHERE t.album_id = ? AND t.missing_since IS NULL",
        id,
        primary,
        id
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}
