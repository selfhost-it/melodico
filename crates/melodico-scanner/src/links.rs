//! The links of a track to its artists and genres: artists and genres are
//! found by normalized name, or created, and each link keeps the spelling of the track, so the
//! name shown is the most frequent.

use std::collections::{BTreeSet, HashMap};

use melodico_core::db::Db;
use sqlx::SqliteConnection;

use crate::credits::{Credits, norm};

/// The ids of artists, or of genres, by normalized name, for one scan.
#[derive(Debug, Default)]
pub struct Ids(HashMap<String, i64>);

impl Ids {
    pub(crate) fn bind_artist(&mut self, name: &str, id: i64) {
        self.0.insert(norm(name), id);
    }

    /// Forgets the ids of deleted rows.
    pub fn forget(&mut self, ids: &BTreeSet<i64>) {
        self.0.retain(|_, id| !ids.contains(id));
    }
}

/// Resolve an incoming album's artist and genres to the display names that
/// `artist` and `genre` would reuse, without creating any rows during a preview.
pub async fn display_names(
    db: &Db,
    artist: &mut String,
    genres: Vec<&mut String>,
) -> sqlx::Result<()> {
    let key = norm(artist);
    if let Some(name) = sqlx::query_scalar!("SELECT name FROM artists WHERE name_norm = ?", key)
        .fetch_optional(db.read())
        .await?
    {
        *artist = name;
    }
    if genres.is_empty() {
        return Ok(());
    }
    let keys: Vec<_> = genres.iter().map(|name| norm(name)).collect();
    let wanted = serde_json::json!(keys).to_string();
    let found = sqlx::query!(
        "SELECT name_norm, name FROM genres WHERE name_norm IN (SELECT value FROM json_each(?))",
        wanted
    )
    .fetch_all(db.read())
    .await?;
    let mut names: HashMap<_, _> = found
        .into_iter()
        .map(|row| (row.name_norm, row.name))
        .collect();
    for (name, key) in genres.into_iter().zip(keys) {
        name.clone_from(names.entry(key).or_insert_with(|| name.clone()));
    }
    Ok(())
}

/// The id of the artist `name`, created if no artist has its normalized name.
pub async fn artist(db: &mut SqliteConnection, ids: &mut Ids, name: &str) -> sqlx::Result<i64> {
    let key = norm(name);
    if let Some(id) = ids.0.get(&key) {
        return Ok(*id);
    }
    let found = sqlx::query_scalar!("SELECT id FROM artists WHERE name_norm = ?", key)
        .fetch_optional(&mut *db)
        .await?;
    let id = if let Some(id) = found {
        id
    } else {
        let sort_name = melodico_core::search::sort_key(name);
        sqlx::query_scalar!(
            r#"INSERT INTO artists (name, sort_name, name_norm) VALUES (?, ?, ?)
               RETURNING id AS "id!""#,
            name,
            sort_name,
            key
        )
        .fetch_one(&mut *db)
        .await?
    };
    ids.0.insert(key, id);
    Ok(id)
}

/// Replaces the artists of the track `track` with `credits`: the main artist `primary` at
/// position 0, the guests `featured` after it. `new` tracks have no links to replace. Adds the
/// artists of the old and new links to `touched`.
pub async fn set_artists(
    db: &mut SqliteConnection,
    ids: &mut Ids,
    track: i64,
    new: bool,
    credits: &Credits,
    touched: &mut BTreeSet<i64>,
) -> sqlx::Result<()> {
    set_credits(
        db,
        ids,
        track,
        new,
        credits.main.as_slice(),
        &credits.guests,
        touched,
    )
    .await
}

/// A portable document may carry several primary artists, followed by separate guest credits.
pub(crate) async fn set_credits(
    db: &mut SqliteConnection,
    ids: &mut Ids,
    track: i64,
    new: bool,
    primary: &[String],
    featured: &[String],
    touched: &mut BTreeSet<i64>,
) -> sqlx::Result<()> {
    if !new {
        let old = sqlx::query_scalar!(
            "DELETE FROM track_artists WHERE track_id = ? RETURNING artist_id",
            track
        )
        .fetch_all(&mut *db)
        .await?;
        touched.extend(old);
    }
    let main = primary.iter().map(|name| (name, "primary"));
    let guests = featured.iter().map(|name| (name, "featured"));
    for (position, (name, role)) in (0_i64..).zip(main.chain(guests)) {
        let id = artist(db, ids, name).await?;
        sqlx::query!(
            "INSERT INTO track_artists (track_id, artist_id, role, position, name)
             VALUES (?, ?, ?, ?, ?)",
            track,
            id,
            role,
            position,
            name
        )
        .execute(&mut *db)
        .await?;
        touched.insert(id);
    }
    Ok(())
}

/// The id of the genre `name`, created if no genre has its normalized name.
pub async fn genre(db: &mut SqliteConnection, ids: &mut Ids, name: &str) -> sqlx::Result<i64> {
    let key = norm(name);
    if let Some(id) = ids.0.get(&key) {
        return Ok(*id);
    }
    let found = sqlx::query_scalar!("SELECT id FROM genres WHERE name_norm = ?", key)
        .fetch_optional(&mut *db)
        .await?;
    let id = if let Some(id) = found {
        id
    } else {
        sqlx::query_scalar!(
            "INSERT INTO genres (name, name_norm) VALUES (?, ?) RETURNING id",
            name,
            key
        )
        .fetch_one(&mut *db)
        .await?
    };
    ids.0.insert(key, id);
    Ok(id)
}

/// Replaces the genres of the track `track` with `genres`, the main one first. `new` tracks have
/// no links to replace. Adds the genres of the old and new links to `touched`.
pub async fn set_genres(
    db: &mut SqliteConnection,
    ids: &mut Ids,
    track: i64,
    new: bool,
    genres: &[String],
    touched: &mut BTreeSet<i64>,
) -> sqlx::Result<()> {
    if !new {
        let old = sqlx::query_scalar!(
            "DELETE FROM track_genres WHERE track_id = ? RETURNING genre_id",
            track
        )
        .fetch_all(&mut *db)
        .await?;
        touched.extend(old);
    }
    for (position, name) in (0_i64..).zip(genres) {
        let id = genre(db, ids, name).await?;
        sqlx::query!(
            "INSERT INTO track_genres (track_id, genre_id, position, name) VALUES (?, ?, ?, ?)",
            track,
            id,
            position,
            name
        )
        .execute(&mut *db)
        .await?;
        touched.insert(id);
    }
    Ok(())
}
