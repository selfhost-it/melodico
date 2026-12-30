//! What a Deezer import writes and what "Restore from files" takes back. The
//! imported values go to `override_values`, where they win over the values of the files; the files
//! and the values read from them (`file_values`, `file_tags`) are never changed. See docs/deezer.md,
//! "Import".

mod clear;

use std::path::Path;

use serde_json::{Map, Value, json};
use sqlx::SqliteConnection;

use crate::covers::Cover;
use crate::credits::{Credits, norm};
use crate::links::{self, Ids};
use crate::refresh::{self, Touched};
use crate::tags::title_from_name;

/// The values of a Deezer album to write on an album of the library. `None`: the album keeps the
/// value of its files.
#[derive(Clone, Debug, Default)]
pub struct Import {
    pub album_id: i64,
    pub deezer_album_id: i64,
    pub title: Option<String>,
    /// The artist of the album: it becomes the album artist.
    pub artist: Option<Artist>,
    /// ISO 8601, as precise as known; its year becomes the year of the album.
    pub release_date: Option<String>,
    pub label: Option<String>,
    /// The genre names, the main one first.
    pub genres: Option<Vec<String>>,
    /// The Deezer cover (`source` `deezer`, `reference` the Deezer album id).
    pub cover: Option<Cover>,
    /// "Completa solo i campi vuoti": a track takes only the values its tags leave empty.
    pub fill: bool,
    /// The tracks matched, each with its Deezer track.
    pub tracks: Vec<Track>,
    /// Who imported, when (Unix seconds), and the choice of the user as JSON.
    pub user_id: Option<i64>,
    pub imported_at: i64,
    pub mapping: String,
}

/// The Deezer artist of an album.
#[derive(Clone, Debug, Default)]
pub struct Artist {
    pub name: String,
    pub deezer_id: i64,
    /// Whether the archive holds its picture (`deezer/artists/{deezer_id}.jpg`).
    pub picture: bool,
}

/// A track of the library with the values of its Deezer track.
#[derive(Clone, Debug, Default)]
pub struct Track {
    pub track_id: i64,
    pub deezer_track_id: i64,
    pub title: String,
    pub disc: i64,
    pub number: i64,
    /// The main artist first, then the guests; without guests, the track keeps those of its tags.
    pub artists: Vec<String>,
    /// How the track was matched: a method of the engine, or `manual`.
    pub method: String,
    /// From 0 to 1.
    pub confidence: f64,
}

/// Imports `import` in the transaction `db`: the values of an earlier import go first, then the new
/// ones go to `override_values` and to the columns, with the records of the import
/// (`deezer_imports`, `track_matches`). Then the album, its artists and genres are brought up to
/// date, and the search index.
pub async fn apply(db: &mut SqliteConnection, import: &Import) -> sqlx::Result<()> {
    let (mut artists, mut genres) = (Ids::default(), Ids::default());
    let mut touched = Touched::default();
    let album = import.album_id;
    crate::artists::identity::before_import(db, album, &mut artists, import.artist.as_ref())
        .await?;
    clear::clear(db, album, &mut artists, &mut touched).await?;
    let mut own = Map::new();
    if let Some(title) = &import.title {
        own.insert("title".into(), json!(title));
        own.insert(
            "sort_title".into(),
            json!(melodico_core::search::sort_key(title)),
        );
    }
    if let Some(date) = &import.release_date {
        own.insert("release_date".into(), json!(date));
        if let Some(year) = date.get(..4).and_then(|y| y.parse::<i64>().ok()) {
            own.insert("year".into(), json!(year));
        }
    }
    if let Some(label) = &import.label {
        own.insert("label".into(), json!(label));
    }
    if let Some(artist) = &import.artist {
        let id = links::artist(db, &mut artists, &artist.name).await?;
        let picture = artist.picture.then(|| artist.deezer_id.to_string());
        sqlx::query!(
            "UPDATE artists SET deezer_artist_id = ?, image_ref = coalesce(image_ref, ?)
             WHERE id = ?",
            artist.deezer_id,
            picture,
            id
        )
        .execute(&mut *db)
        .await?;
        own.insert("album_artist_id".into(), json!(id));
        touched.artists.insert(id);
    }
    if let Some(names) = &import.genres {
        let mut ids = Vec::new();
        for name in names {
            let id = links::genre(db, &mut genres, name).await?;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if let Some(first) = ids.first() {
            own.insert("genre_primary_id".into(), json!(first));
            own.insert("genres".into(), json!(ids));
        }
        touched.genres.extend(ids);
    }
    if let Some(cover) = &import.cover {
        own.insert("cover_source".into(), json!(cover.source));
        own.insert("cover_ref".into(), json!(cover.reference));
        own.insert("cover_hash".into(), json!(cover.hash));
        own.insert("dominant_color".into(), json!(cover.color));
    }
    let own = Value::Object(own).to_string();
    sqlx::query!(
        "UPDATE albums SET
            override_values = ?1, deezer_album_id = ?2,
            release_date = coalesce(json_extract(?1, '$.release_date'), release_date),
            label = coalesce(json_extract(?1, '$.label'), label),
            cover_source = coalesce(json_extract(?1, '$.cover_source'), cover_source),
            cover_ref = CASE WHEN json_extract(?1, '$.cover_source') IS NULL
                             THEN cover_ref ELSE json_extract(?1, '$.cover_ref') END,
            cover_hash = CASE WHEN json_extract(?1, '$.cover_source') IS NULL
                              THEN cover_hash ELSE json_extract(?1, '$.cover_hash') END,
            dominant_color = CASE WHEN json_extract(?1, '$.cover_source') IS NULL
                                  THEN dominant_color ELSE json_extract(?1, '$.dominant_color') END,
            updated_at = unixepoch()
         WHERE id = ?3",
        own,
        import.deezer_album_id,
        album
    )
    .execute(&mut *db)
    .await?;
    for track in &import.tracks {
        apply_track(db, &mut artists, import, track, &mut touched).await?;
    }
    record(db, import).await?;
    touched.albums.insert(album);
    refresh::refresh(db, &mut touched, &mut artists, &mut genres).await?;
    melodico_core::search::sync(db).await
}

/// Takes the values of a Deezer import off the album `album` and its tracks, in the transaction
/// `db`: they show the values of their files again, the cover of the files among them, and the
/// records of the import go. The Deezer archive stays, so a new import asks Deezer nothing.
pub async fn restore(db: &mut SqliteConnection, album: i64) -> sqlx::Result<()> {
    let (mut artists, mut genres) = (Ids::default(), Ids::default());
    let mut touched = Touched::default();
    clear::clear(db, album, &mut artists, &mut touched).await?;
    touched.albums.insert(album);
    refresh::refresh(db, &mut touched, &mut artists, &mut genres).await?;
    melodico_core::search::sync(db).await
}

/// Writes the values of `track` on its track of the library, if it belongs to the album; in `fill`
/// mode only those its tags leave empty.
async fn apply_track(
    db: &mut SqliteConnection,
    ids: &mut Ids,
    import: &Import,
    track: &Track,
    touched: &mut Touched,
) -> sqlx::Result<()> {
    let file = sqlx::query!(
        "SELECT path, file_tags FROM tracks WHERE id = ? AND album_id = ?",
        track.track_id,
        import.album_id
    )
    .fetch_optional(&mut *db)
    .await?;
    let Some(file) = file else {
        return Ok(());
    };
    let tags: Value = serde_json::from_str(&file.file_tags).unwrap_or_default();
    let empty = |key: &str| !import.fill || clear::is_empty(&tags[key]);
    let mut own = Map::new();
    if empty("title") && !track.title.is_empty() {
        own.insert("title".into(), json!(track.title));
        own.insert(
            "sort_title".into(),
            json!(melodico_core::search::sort_key(&track.title)),
        );
    }
    if empty("disc") {
        own.insert("disc_no".into(), json!(track.disc));
    }
    if empty("track") {
        own.insert("track_no".into(), json!(track.number));
    }
    let mut artists = Vec::new();
    if empty("artists") {
        artists.clone_from(&track.artists);
    }
    // Deezer seldom names the guests: without any, those of the tags stay.
    if let [main] = artists.as_slice() {
        let main = norm(main);
        let guests = file_credits(&tags, &file.path).guests;
        artists.extend(guests.into_iter().filter(|guest| norm(guest) != main));
    }
    if !artists.is_empty() {
        own.insert("artists".into(), json!(artists));
    }
    let own = Value::Object(own).to_string();
    sqlx::query!(
        "UPDATE tracks SET
            override_values = ?1, deezer_track_id = ?2,
            title = coalesce(json_extract(?1, '$.title'), title),
            sort_title = coalesce(json_extract(?1, '$.sort_title'), sort_title),
            disc_no = coalesce(json_extract(?1, '$.disc_no'), disc_no),
            track_no = coalesce(json_extract(?1, '$.track_no'), track_no),
            updated_at = unixepoch()
         WHERE id = ?3",
        own,
        track.deezer_track_id,
        track.track_id
    )
    .execute(&mut *db)
    .await?;
    touched.albums.insert(import.album_id);
    if !artists.is_empty() {
        let credits = credits_of(&artists);
        links::set_artists(
            db,
            ids,
            track.track_id,
            false,
            &credits,
            &mut touched.artists,
        )
        .await?;
    }
    Ok(())
}

/// The credits of `artists`: the first the main artist, the others the guests.
pub(crate) fn credits_of(artists: &[String]) -> Credits {
    Credits {
        main: artists.first().cloned(),
        guests: artists.iter().skip(1).cloned().collect(),
        title: String::new(),
    }
}

/// The credits the tags of the file at `path` give its track (`file_tags`), as a scan links them.
pub(crate) fn file_credits(tags: &Value, path: &str) -> Credits {
    let artists: Vec<String> = serde_json::from_value(tags["artists"].clone()).unwrap_or_default();
    let title = tags["title"]
        .as_str()
        .map_or_else(|| title_from_name(Path::new(path)), str::to_owned);
    crate::credits::credits(&artists, &title)
}

/// The artists a Deezer import gave the track `id` (`override_values.artists`), if any: a scan of
/// its file keeps them.
pub(crate) async fn own_artists(
    db: &mut SqliteConnection,
    id: i64,
) -> sqlx::Result<Option<Vec<String>>> {
    let own = sqlx::query_scalar!(
        r#"SELECT json_extract(override_values, '$.artists') AS "artists?: String"
           FROM tracks WHERE id = ?"#,
        id
    )
    .fetch_optional(&mut *db)
    .await?
    .flatten();
    Ok(own.and_then(|own| serde_json::from_str(&own).ok()))
}

/// Saves the records of `import`: the import of the album and the match of each track.
async fn record(db: &mut SqliteConnection, import: &Import) -> sqlx::Result<()> {
    let mode = if import.fill { "fill" } else { "replace" };
    let use_cover = import.cover.is_some();
    sqlx::query!(
        "INSERT INTO deezer_imports
            (album_id, deezer_album_id, mode, use_cover, user_id, imported_at, mapping)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        import.album_id,
        import.deezer_album_id,
        mode,
        use_cover,
        import.user_id,
        import.imported_at,
        import.mapping
    )
    .execute(&mut *db)
    .await?;
    for track in &import.tracks {
        sqlx::query!(
            "INSERT INTO track_matches (track_id, album_id, deezer_track_id, method, confidence)
             SELECT id, album_id, ?, ?, ? FROM tracks WHERE id = ? AND album_id = ?",
            track.deezer_track_id,
            track.method,
            track.confidence,
            track.track_id,
            import.album_id
        )
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}
