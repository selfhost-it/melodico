//! The artists: the list of the Artists page, the main artists of at least one album, and
//! the page of an artist, guests included.

mod detail;

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, Sqlite};

use super::Error;
use super::page::{self, Direction, KeyType, Order, Page};
use crate::db::Db;

pub use detail::{ArtistPage, artist};

/// The sorts of the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArtistSort {
    /// "A–Z".
    #[default]
    Name,
    /// "Più ascoltati": the plays of the user, the most first.
    Plays,
    /// "Aggiunti di recente": the latest first.
    Added,
}

/// The request of a page of the list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ArtistQuery {
    #[serde(default)]
    pub sort: ArtistSort,
    pub order: Option<Direction>,
    /// Artists with an album of this genre.
    pub genre: Option<i64>,
    pub cursor: Option<String>,
    pub limit: Option<u16>,
}

/// An artist of the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, FromRow, utoipa::ToSchema)]
pub struct ArtistCard {
    pub id: i64,
    pub name: String,
    /// The version of the picture of the artist, for `v` in its URL; null without a picture.
    pub image: Option<String>,
    /// The most frequent genre of the albums of the artist.
    pub genre: Option<String>,
    /// The albums of which the artist is the main artist.
    pub album_count: i64,
    /// The tracks of which the artist is a main artist, and those of its albums.
    pub track_count: i64,
    /// The plays by the user of the tracks of which the artist is a main artist.
    pub plays: i64,
    /// Unix seconds; null if never played.
    pub last_played_at: Option<i64>,
    /// When the scan found the artist, in Unix seconds.
    pub added_at: i64,
}

const PLAYS: &str = "WITH up AS (
        SELECT ta.artist_id, sum(s.play_count) AS plays, max(s.last_played_at) AS last_played_at
        FROM play_stats AS s
        JOIN track_artists AS ta ON ta.track_id = s.track_id AND ta.role = 'primary'
        JOIN tracks AS t ON t.id = s.track_id
        WHERE t.missing_since IS NULL AND s.user_id = ";
const COLUMNS: &str = " GROUP BY ta.artist_id)
    SELECT ar.id, ar.name, ar.image_ref AS image,
           (SELECT g.name FROM albums AS al JOIN genres AS g ON g.id = al.genre_primary_id
            WHERE al.album_artist_id = ar.id AND al.track_count > 0
            GROUP BY g.id ORDER BY count(*) DESC, g.name LIMIT 1) AS genre,
           ar.album_count, ar.track_count, coalesce(up.plays, 0) AS plays, up.last_played_at,
           ar.created_at AS added_at, ";
const FROM: &str = " AS sort_key
    FROM artists AS ar LEFT JOIN up ON up.artist_id = ar.id
    WHERE (ar.album_count > 0 OR ar.track_count > 0 OR ar.featured_count > 0)";

/// Adds the artists with a present track or album, as `user` sees them, with `key` as their
/// `sort_key`. Add conditions with `AND`.
fn select(q: &mut QueryBuilder<Sqlite>, user: i64, key: &'static str) {
    q.push(PLAYS)
        .push_bind(user)
        .push(COLUMNS)
        .push(key)
        .push(FROM);
}

impl ArtistSort {
    fn order(self, direction: Option<Direction>) -> Order {
        let (name, expr, key, desc) = match self {
            ArtistSort::Name => ("name", "ar.sort_name", KeyType::Text, false),
            ArtistSort::Plays => ("plays", "coalesce(up.plays, 0)", KeyType::Int, true),
            ArtistSort::Added => ("added", "ar.created_at", KeyType::Int, true),
        };
        Order::new(name, expr, key, desc, direction)
    }
}

/// The artists of `query`: main artists of an album.
fn filter(q: &mut QueryBuilder<Sqlite>, user: i64, query: &ArtistQuery, order: Order) {
    select(q, user, order.expr);
    q.push(" AND ar.album_count > 0");
    if let Some(genre) = query.genre {
        q.push(
            " AND EXISTS (SELECT 1 FROM albums AS al JOIN album_genres AS g ON g.album_id = al.id
              WHERE al.album_artist_id = ar.id AND al.track_count > 0 AND g.genre_id = ",
        )
        .push_bind(genre)
        .push(")");
    }
}

/// A page of the artists of `query`, for `user`.
pub async fn list(db: &Db, user: i64, query: &ArtistQuery) -> Result<Page<ArtistCard>, Error> {
    let order = query.sort.order(query.order);
    let after = query
        .cursor
        .as_deref()
        .map(|c| order.after(c))
        .transpose()?;
    let total = page::total(db, |q| filter(q, user, query, order)).await?;
    let mut q = QueryBuilder::new("");
    filter(&mut q, user, query, order);
    if let Some(after) = &after {
        order.push_after(&mut q, "ar.id", after);
    }
    order
        .page(db, q, "ar.id", page::limit(query.limit), total)
        .await
}

/// The image of the artist `id` (`artists.image_ref`, see docs/database.md); `None` without one,
/// or without such an artist.
pub async fn image_ref(db: &Db, id: i64) -> Result<Option<String>, Error> {
    let found = sqlx::query_scalar!("SELECT image_ref FROM artists WHERE id = ?", id)
        .fetch_optional(db.read())
        .await?;
    Ok(found.flatten())
}

/// The picture of the Deezer artist `deezer_id`, which the Deezer archive holds, becomes the image of
/// the artist `id`, which takes that Deezer id too ("Cerca immagine"). `Error::NotFound`
/// without such an artist.
pub async fn set_deezer_picture(
    db: &mut sqlx::SqliteConnection,
    id: i64,
    deezer_id: i64,
) -> Result<(), Error> {
    let image = deezer_id.to_string();
    let done = sqlx::query!(
        "UPDATE artists SET image_ref = ?, deezer_artist_id = ? WHERE id = ?",
        image,
        deezer_id,
        id
    )
    .execute(db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(Error::NotFound);
    }
    Ok(())
}

/// Descriptive fields of the selected artist profile, independent of album genres.
pub async fn profile(db: &Db, id: i64) -> Result<(Option<String>, Vec<String>), Error> {
    let row = sqlx::query_as::<_, (Option<String>, Option<sqlx::types::Json<Vec<String>>>)>(
        "SELECT json_extract(profile,'$.biography.value'),json_extract(profile,'$.genres.value')
         FROM artist_profiles WHERE artist_id=?",
    )
    .bind(id)
    .fetch_optional(db.read())
    .await?
    .unwrap_or_default();
    Ok((row.0, row.1.map_or_else(Vec::new, |names| names.0)))
}

#[cfg(test)]
mod tests;
