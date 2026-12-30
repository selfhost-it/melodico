//! The albums: the grid of the Albums page, with its filters and sorts, and the page of an
//! album.

mod detail;
mod files;

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, Sqlite};

use super::Error;
use super::page::{self, Direction, KeyType, Order, Page};
use crate::color;
use crate::db::Db;

pub use detail::{AlbumGenre, AlbumPage, Disc, album};
pub use files::{AlbumFile, files, from_files};

/// The sorts of the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AlbumSort {
    /// "Aggiunti di recente": the latest first.
    #[default]
    Added,
    Title,
    Artist,
    /// The newest first.
    Year,
    /// The plays of the user, the most first.
    Plays,
    /// The average rating of the tracks by the user, the best first.
    Rating,
}

/// The request of a page of the grid.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AlbumQuery {
    #[serde(default)]
    pub sort: AlbumSort,
    /// The direction of the sort; each sort has its own default.
    pub order: Option<Direction>,
    /// Albums with a track of this genre, main or not.
    pub genre: Option<i64>,
    /// Albums of this main artist.
    pub artist: Option<i64>,
    pub year_from: Option<i64>,
    pub year_to: Option<i64>,
    /// Only the favorite albums of the user.
    #[serde(default)]
    pub favorites: bool,
    /// Group favorites before all other albums, keeping the sort within each group.
    #[serde(default)]
    pub favorites_first: bool,
    /// Only albums whose tracks the user rated this much on average, or more (1 to 5).
    pub min_rating: Option<u8>,
    pub cursor: Option<String>,
    pub limit: Option<u16>,
}

/// An album of the grid.
#[derive(Clone, Debug, PartialEq, Serialize, FromRow, utoipa::ToSchema)]
pub struct AlbumCard {
    pub id: i64,
    pub title: String,
    /// The main artist; null for none.
    pub artist_id: Option<i64>,
    pub artist: Option<String>,
    pub year: Option<i64>,
    /// The hash of the cover, which changes with it; null without a cover.
    pub cover_hash: Option<String>,
    /// For example "FLAC 24/96", or "mixed" when the tracks differ: the web app translates it.
    pub format: Option<String>,
    /// `#rrggbb`.
    pub dominant_color: Option<String>,
    /// `dominant_color` darkened for the "ambient" background behind the light text `#F2F2F5`
    /// (contrast at least 4.5:1), `#rrggbb`.
    #[sqlx(skip)]
    pub ambient_color: Option<String>,
    pub track_count: i64,
    pub duration_ms: i64,
    /// The plays of the user.
    pub plays: i64,
    /// "Media dei brani": the average rating of the tracks by the user; null if none is rated.
    pub track_rating: Option<f64>,
    /// A favorite of the user.
    pub favorite: bool,
    /// With favorites first, the key for moving an album between groups after a heart
    /// changes. Hex UTF-8 for text sorts, decimal for numbers. The id breaks ties.
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_key: Option<String>,
}

/// The plays and the average track rating of the user, per album. Without statistics SQLite reads
/// each track by its primary key: `INDEXED BY` keeps it on the small index of migration 0013.
const SELECT: &str = "WITH up AS (
        SELECT t.album_id, sum(s.play_count) AS plays
        FROM play_stats AS s JOIN tracks AS t INDEXED BY tracks_present_album ON t.id = s.track_id
        WHERE s.user_id = ";
const RATINGS: &str = " AND t.missing_since IS NULL GROUP BY t.album_id),
    ur AS (
        SELECT t.album_id, avg(r.rating) AS rating
        FROM ratings AS r JOIN tracks AS t INDEXED BY tracks_present_album ON t.id = r.ref_id
        WHERE r.kind = 'track' AND r.user_id = ";
const COLUMNS: &str = " AND t.missing_since IS NULL GROUP BY t.album_id)
    SELECT al.id, al.title, al.album_artist_id AS artist_id, ar.name AS artist, al.year,
           al.cover_hash, al.format_summary AS format, al.dominant_color, al.track_count,
           al.duration_ms, coalesce(up.plays, 0) AS plays, ur.rating AS track_rating,
           EXISTS (SELECT 1 FROM favorites AS f
                   WHERE f.kind = 'album' AND f.ref_id = al.id AND f.user_id = ";
const KEY: &str = ") AS favorite, ";
const FROM: &str = " AS sort_key
    FROM albums AS al
    LEFT JOIN artists AS ar ON ar.id = al.album_artist_id
    LEFT JOIN up ON up.album_id = al.id
    LEFT JOIN ur ON ur.album_id = al.id
    WHERE al.track_count > 0";

impl AlbumSort {
    fn order(self, direction: Option<Direction>) -> Order {
        use KeyType::{Int, Real, Text};
        let (name, expr, key, desc) = match self {
            AlbumSort::Added => ("added", "al.added_at", Int, true),
            AlbumSort::Title => ("title", "al.sort_title", Text, false),
            AlbumSort::Artist => ("artist", "coalesce(ar.sort_name, '')", Text, false),
            AlbumSort::Year => ("year", "coalesce(al.year, 0)", Int, true),
            AlbumSort::Plays => ("plays", "coalesce(up.plays, 0)", Int, true),
            AlbumSort::Rating => ("rating", "coalesce(ur.rating, 0.0)", Real, true),
        };
        Order::new(name, expr, key, desc, direction)
    }
}

/// The albums of `query` and their filters, as `user` sees them.
fn select(q: &mut QueryBuilder<Sqlite>, user: i64, query: &AlbumQuery, order: Order) {
    q.push(SELECT).push_bind(user).push(RATINGS).push_bind(user);
    q.push(COLUMNS).push_bind(user).push(KEY);
    if query.favorites_first {
        if order.key == KeyType::Text {
            q.push("hex(").push(order.expr).push(")");
        } else {
            q.push("CAST(").push(order.expr).push(" AS TEXT)");
        }
        q.push(" AS group_key, ");
    }
    q.push(order.expr).push(FROM);
    if let Some(genre) = query.genre {
        q.push(" AND EXISTS (SELECT 1 FROM album_genres AS g WHERE g.album_id = al.id AND g.genre_id = ")
            .push_bind(genre)
            .push(")");
    }
    if let Some(artist) = query.artist {
        q.push(" AND al.album_artist_id = ").push_bind(artist);
    }
    if let Some(year) = query.year_from {
        q.push(" AND al.year >= ").push_bind(year);
    }
    if let Some(year) = query.year_to {
        q.push(" AND al.year <= ").push_bind(year);
    }
    if query.favorites {
        q.push(" AND EXISTS (SELECT 1 FROM favorites AS f WHERE f.kind = 'album' AND f.ref_id = al.id AND f.user_id = ")
            .push_bind(user)
            .push(")");
    }
    if let Some(rating) = query.min_rating {
        q.push(" AND ur.rating >= ").push_bind(i64::from(rating));
    }
}

/// A page of the albums of `query`, for `user`.
pub async fn list(db: &Db, user: i64, query: &AlbumQuery) -> Result<Page<AlbumCard>, Error> {
    let order = query.sort.order(query.order);
    let mut q = QueryBuilder::new("");
    select(&mut q, user, query, order);
    // Keep the group in the cursor itself. Looking up the last row's current favorite
    // would skip or duplicate whole groups if the user changed it in the meantime.
    if let Some(cursor) = &query.cursor {
        if query.favorites_first {
            if let Some(mark) = cursor.strip_prefix("f.") {
                q.push(" AND (NOT favorite OR (favorite");
                order.push_after(&mut q, "al.id", &order.after(mark)?);
                q.push("))");
            } else if let Some(mark) = cursor.strip_prefix("r.") {
                q.push(" AND NOT favorite");
                order.push_after(&mut q, "al.id", &order.after(mark)?);
            } else {
                return Err(Error::Invalid("expected a grouped album cursor"));
            }
        } else {
            order.push_after(&mut q, "al.id", &order.after(cursor)?);
        }
    }
    let limit = page::limit(query.limit);
    if query.favorites_first {
        q.push(" ORDER BY favorite DESC, ");
        order.push_terms(&mut q, "al.id", limit);
    } else {
        order.push_sort(&mut q, "al.id", limit);
    }
    let (total, rows) =
        tokio::try_join!(page::total(db, |q| select(q, user, query, order)), async {
            q.build().fetch_all(db.read()).await.map_err(Error::from)
        },)?;
    let mut page = order.collect::<AlbumCard>(&rows, limit, total)?;
    if query.favorites_first
        && let (Some(next), Some(last)) = (&mut page.next, page.items.last())
    {
        next.insert_str(0, if last.favorite { "f." } else { "r." });
    }
    for album in &mut page.items {
        album.ambient_color = album.dominant_color.as_deref().and_then(color::ambient_hex);
    }
    Ok(page)
}

#[cfg(test)]
mod tests;
