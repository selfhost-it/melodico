//! The page of an artist: its albums, collaborations, most played tracks and artists of the same
//! genre.

use serde::Serialize;
use sqlx::{QueryBuilder, Sqlite};

use super::{ArtistCard, select};
use crate::db::Db;
use crate::library::Error;
use crate::library::albums::{self, AlbumCard, AlbumQuery, AlbumSort};
use crate::library::page::{self, MAX_LIMIT};
use crate::library::tracks::{self, Track};

/// The most played tracks of the page.
const TOP: i64 = 5;
/// The artists of the same genre on the page.
const SIMILAR: i64 = 12;
/// shortcut: the collaborations are not paged and stop at this many, enough for the page of an
/// artist; page them if a library ever has more.
const COLLABORATIONS: i64 = 500;

/// The page of an artist, as a user sees it.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ArtistPage {
    pub artist: ArtistCard,
    /// Biography recovered from the main artist profile, when present.
    pub biography: Option<String>,
    /// Ordered genres supplied by the artist profile.
    pub genres: Vec<String>,
    /// The tracks on which the artist is a guest.
    pub featured_count: i64,
    /// The length of the tracks of `track_count`.
    pub duration_ms: i64,
    /// Whether the artist has tracks as a main artist, which its radio starts from.
    pub radio: bool,
    /// The rating of the artist by the user, 1 to 5.
    pub rating: Option<i64>,
    pub favorite: bool,
    /// "Brani più ascoltati": the 5 tracks of the artist the user played most.
    pub top_tracks: Vec<Track>,
    /// "Album nella tua libreria": the albums of the artist as main artist, the newest first.
    pub albums: Vec<AlbumCard>,
    /// "Collaborazioni": the tracks on which the artist is a guest, a main artist on an album of
    /// another artist, or a main artist with a guest.
    pub collaborations: Vec<Track>,
    /// "Nella tua libreria, stesso genere": up to 12 other main artists of the genre of the artist
    /// (`genre` of their cards), the most played first.
    pub similar: Vec<ArtistCard>,
    /// The other main artists of the genre of the artist, all of them.
    pub similar_count: i64,
}

/// The page of the artist `id` for `user`.
pub async fn artist(db: &Db, user: i64, id: i64) -> Result<ArtistPage, Error> {
    let mut q = QueryBuilder::new("");
    select(&mut q, user, "ar.id");
    q.push(" AND ar.id = ").push_bind(id);
    let card = q
        .build_query_as::<ArtistCard>()
        .fetch_optional(db.read())
        .await?;
    let artist = card.ok_or(Error::NotFound)?;
    let row = sqlx::query!(
        r#"SELECT ar.featured_count, r.rating AS "rating?",
                  EXISTS (SELECT 1 FROM favorites WHERE user_id = ?1 AND kind = 'artist'
                          AND ref_id = ar.id) AS "favorite!: bool",
                  (SELECT g.id FROM albums AS al JOIN genres AS g ON g.id = al.genre_primary_id
                   WHERE al.album_artist_id = ar.id AND al.track_count > 0
                   GROUP BY g.id ORDER BY count(*) DESC, g.name LIMIT 1) AS "genre_id?: i64",
                  (SELECT coalesce(sum(t.duration_ms), 0) FROM tracks AS t
                   WHERE t.missing_since IS NULL
                   AND (EXISTS (SELECT 1 FROM track_artists AS ta WHERE ta.track_id = t.id
                                AND ta.artist_id = ar.id AND ta.role = 'primary')
                        OR t.album_id IN (SELECT id FROM albums WHERE album_artist_id = ar.id)))
                   AS "duration_ms!: i64",
                  EXISTS (SELECT 1 FROM track_artists AS ta JOIN tracks AS t ON t.id = ta.track_id
                          WHERE ta.artist_id = ar.id AND ta.role = 'primary'
                          AND t.missing_since IS NULL) AS "radio!: bool"
           FROM artists AS ar
           LEFT JOIN ratings AS r ON r.user_id = ?1 AND r.kind = 'artist' AND r.ref_id = ar.id
           WHERE ar.id = ?2"#,
        user,
        id
    )
    .fetch_one(db.read())
    .await?;

    let mut q = QueryBuilder::new("");
    tracks::select(&mut q, user, "t.id");
    q.push(" AND s.play_count > 0 AND EXISTS (SELECT 1 FROM track_artists AS ta WHERE ta.track_id = t.id AND ta.artist_id = ")
        .push_bind(id)
        .push(") ORDER BY s.play_count DESC, s.last_played_at DESC, t.id LIMIT ")
        .push_bind(TOP);
    let top_tracks = tracks::fetch(db, q).await?;

    let query = AlbumQuery {
        sort: AlbumSort::Year,
        artist: Some(id),
        limit: Some(MAX_LIMIT),
        ..AlbumQuery::default()
    };
    let albums = albums::list(db, user, &query).await?.items;

    let mut q = QueryBuilder::new("");
    tracks::select(&mut q, user, "t.id");
    q.push(" AND EXISTS (SELECT 1 FROM track_artists AS ta WHERE ta.track_id = t.id AND ta.artist_id = ")
        .push_bind(id)
        .push(" AND (ta.role = 'featured' OR al.album_artist_id IS NOT ")
        .push_bind(id)
        .push(" OR EXISTS (SELECT 1 FROM track_artists AS f WHERE f.track_id = t.id AND f.role = 'featured')")
        .push(")) ORDER BY coalesce(t.year, al.year, 0) DESC, al.sort_title, al.id,")
        .push(" coalesce(t.disc_no, 1), t.track_no, t.id LIMIT ")
        .push_bind(COLLABORATIONS);
    let collaborations = tracks::fetch(db, q).await?;

    let (similar, similar_count) = match row.genre_id {
        Some(genre) => {
            let mut q = QueryBuilder::new("");
            same_genre(&mut q, user, id, genre);
            q.push(" ORDER BY coalesce(up.plays, 0) DESC, ar.sort_name, ar.id LIMIT ")
                .push_bind(SIMILAR);
            let similar = q
                .build_query_as::<ArtistCard>()
                .fetch_all(db.read())
                .await?;
            let count = page::total(db, |q| same_genre(q, user, id, genre)).await?;
            (similar, count)
        }
        None => (Vec::new(), 0),
    };

    let (biography, genres) = super::profile(db, id).await?;
    Ok(ArtistPage {
        biography,
        genres,
        artist,
        featured_count: row.featured_count,
        duration_ms: row.duration_ms,
        radio: row.radio,
        rating: row.rating,
        favorite: row.favorite,
        top_tracks,
        albums,
        collaborations,
        similar,
        similar_count,
    })
}

/// The main artists other than `id` whose card has the genre `genre`: the subquery is the one of
/// [`ArtistCard::genre`], by id.
fn same_genre(q: &mut QueryBuilder<Sqlite>, user: i64, id: i64, genre: i64) {
    select(q, user, "ar.id");
    q.push(" AND ar.album_count > 0 AND ar.id <> ")
        .push_bind(id)
        .push(
            " AND (SELECT g.id FROM albums AS al JOIN genres AS g ON g.id = al.genre_primary_id
                   WHERE al.album_artist_id = ar.id AND al.track_count > 0
                   GROUP BY g.id ORDER BY count(*) DESC, g.name LIMIT 1) = ",
        )
        .push_bind(genre);
}
