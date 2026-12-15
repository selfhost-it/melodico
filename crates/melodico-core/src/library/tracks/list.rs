//! The list of the Tracks page: every column sorts, with the filters of the page.

use serde::{Deserialize, Serialize};
use sqlx::QueryBuilder;
use sqlx::Sqlite;

use super::{Track, credit, select, select_ids};
use crate::db::Db;
use crate::library::Error;
use crate::library::page::{self, Direction, KeyType, Order, Page};

/// The sorts of the list: one per column of the Tracks page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrackSort {
    Title,
    /// The main artist of the album, then the year, the album, the disc and the number.
    #[default]
    Artist,
    /// The album, then the disc and the number.
    Album,
    /// The genre of the album.
    Genre,
    Year,
    Added,
    Duration,
    /// The rating of the user.
    Rating,
    /// The plays of the user.
    Plays,
    /// The last play of the user.
    Last,
    /// High resolution, then lossless, then lossy, each by bitrate.
    Quality,
}

/// A class of audio quality.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum QualityClass {
    Hires,
    Lossless,
    Lossy,
}

/// The request of a page of the list.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TrackQuery {
    #[serde(default)]
    pub sort: TrackSort,
    pub order: Option<Direction>,
    /// Tracks of this genre, main or not.
    pub genre: Option<i64>,
    pub year_from: Option<i64>,
    pub year_to: Option<i64>,
    /// Tracks the user rated this much or more (1 to 5): 1 for every rated track.
    pub min_rating: Option<u8>,
    /// Only the favorite tracks of the user.
    #[serde(default)]
    pub favorites: bool,
    /// Only the tracks the user never played.
    #[serde(default)]
    pub unplayed: bool,
    /// Only the tracks the user disabled.
    #[serde(default)]
    pub disabled: bool,
    pub quality: Option<QualityClass>,
    /// Tracks below this folder of the music folder (relative, `/` between names), for "Riproduci"
    /// on the Folders page; empty or absent for every track.
    #[serde(default)]
    pub folder: String,
    pub cursor: Option<String>,
    pub limit: Option<u16>,
}

impl TrackSort {
    fn order(self, direction: Option<Direction>) -> Order {
        use KeyType::{Int, Text};
        let (name, expr, key, desc) = match self {
            TrackSort::Title => ("title", "t.sort_title", Text, false),
            TrackSort::Artist => ("artist", ARTIST, Text, false),
            TrackSort::Album => ("album", ALBUM, Text, false),
            TrackSort::Genre => ("genre", GENRE, Text, false),
            TrackSort::Year => ("year", "coalesce(t.year, al.year, 0)", Int, true),
            TrackSort::Added => ("added", "t.added_at", Int, true),
            TrackSort::Duration => ("duration", "t.duration_ms", Int, true),
            TrackSort::Rating => ("rating", "coalesce(r.rating, 0)", Int, true),
            TrackSort::Plays => ("plays", "coalesce(s.play_count, 0)", Int, true),
            TrackSort::Last => ("last", "coalesce(s.last_played_at, 0)", Int, true),
            TrackSort::Quality => ("quality", QUALITY, Int, true),
        };
        Order::new(name, expr, key, desc, direction)
    }
}

// Keys of several parts join them with char(31), below every character of a name, so a name sorts
// before the longer names it starts. The last part places the track in its album: album id, disc,
// number.
pub(crate) const ARTIST: &str =
    "coalesce(aa.sort_name, '') || char(31) || printf('%05d', coalesce(al.year, 0))
    || char(31) || al.sort_title || char(31)
    || printf('%020d %05d %05d', al.id, coalesce(t.disc_no, 1), coalesce(t.track_no, 0))";
const ALBUM: &str = "al.sort_title || char(31)
    || printf('%020d %05d %05d', al.id, coalesce(t.disc_no, 1), coalesce(t.track_no, 0))";
const GENRE: &str = "coalesce(lower(ag.name), '')";
// Bitrates are kilobits per second, far below 10^8.
const QUALITY: &str = "(t.is_hires * 2 + t.is_lossless) * 100000000 + coalesce(t.bitrate, 0)";

/// The ids and sort keys of the tracks of `query`.
fn filter(q: &mut QueryBuilder<Sqlite>, user: i64, query: &TrackQuery, order: Order) {
    select_ids(q, user, order.expr);
    if let Some(genre) = query.genre {
        q.push(" AND EXISTS (SELECT 1 FROM track_genres AS g WHERE g.track_id = t.id AND g.genre_id = ")
            .push_bind(genre)
            .push(")");
    }
    if let Some(year) = query.year_from {
        q.push(" AND coalesce(t.year, al.year) >= ").push_bind(year);
    }
    if let Some(year) = query.year_to {
        q.push(" AND coalesce(t.year, al.year) <= ").push_bind(year);
    }
    if let Some(rating) = query.min_rating {
        q.push(" AND r.rating >= ").push_bind(i64::from(rating));
    }
    if query.favorites {
        q.push(" AND f.ref_id IS NOT NULL");
    }
    if query.unplayed {
        q.push(" AND coalesce(s.play_count, 0) = 0");
    }
    if query.disabled {
        q.push(" AND d.track_id IS NOT NULL");
    }
    q.push(match query.quality {
        Some(QualityClass::Hires) => " AND t.is_hires = 1",
        Some(QualityClass::Lossless) => " AND t.is_lossless = 1",
        Some(QualityClass::Lossy) => " AND t.is_lossless = 0",
        None => "",
    });
    if !query.folder.is_empty() {
        // Below the folder: the paths from "folder/" to "folder0", "0" following "/".
        q.push(" AND t.path >= ")
            .push_bind(format!("{}/", query.folder))
            .push(" AND t.path < ")
            .push_bind(format!("{}0", query.folder));
    }
}

/// A page of the tracks of `query`, for `user`.
pub async fn list(db: &Db, user: i64, query: &TrackQuery) -> Result<Page<Track>, Error> {
    let order = query.sort.order(query.order);
    let after = query
        .cursor
        .as_deref()
        .map(|c| order.after(c))
        .transpose()?;
    let limit = page::limit(query.limit);
    // The tracks of the page first, by id and key alone: then the columns of those tracks only. SQLite
    // computes every column of every row before it sorts them, and with 100,000 tracks that costs more
    // than the sort.
    let mut q = QueryBuilder::new("");
    select(&mut q, user, order.expr);
    q.push(" AND t.id IN (SELECT id FROM (");
    filter(&mut q, user, query, order);
    if let Some(after) = &after {
        order.push_after(&mut q, "t.id", after);
    }
    order.push_sort(&mut q, "t.id", limit);
    q.push("))");
    let (total, page) = tokio::try_join!(
        page::total(db, |q| filter(q, user, query, order)),
        order.page::<Track>(db, q, "t.id", limit, 0),
    )?;
    let mut page = Page { total, ..page };
    credit(db, &mut page.items).await?;
    Ok(page)
}
