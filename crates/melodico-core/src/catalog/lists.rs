//! The lists of the apps: albums by type, random songs, the songs of a genre, favorites,
//! the most played songs of an artist, similar artists and songs. Each gives ids, in order.

use sqlx::{QueryBuilder, Sqlite};

use crate::db::Db;
use crate::home::Clock;
use crate::library::Error;
use crate::mixes;

/// The order of `getAlbumList`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlbumList {
    Random,
    /// The latest added first.
    Newest,
    /// The best rated by the user first.
    Highest,
    /// The most played by the user first.
    Frequent,
    /// The last played by the user first.
    Recent,
    ByName,
    ByArtist,
    /// The favorites of the user, the latest first.
    Starred,
    /// The years from `from` to `to`: descending when `from` is the later.
    ByYear {
        from: i64,
        to: i64,
    },
    ByGenre(String),
}

/// A song, album or artist whose artist radio gives similar songs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seed {
    Artist(i64),
    Album(i64),
    Song(i64),
}

/// The albums with a present track of `list`, `size` of them after `offset`.
pub async fn album_list(
    db: &Db,
    user: i64,
    list: &AlbumList,
    size: i64,
    offset: i64,
) -> Result<Vec<i64>, Error> {
    let mut q = QueryBuilder::<Sqlite>::new("SELECT al.id FROM albums AS al ");
    match list {
        AlbumList::Highest => {
            q.push("JOIN ratings AS r ON r.kind = 'album' AND r.ref_id = al.id AND r.user_id = ");
            q.push_bind(user);
        }
        AlbumList::Starred => {
            q.push("JOIN favorites AS f ON f.kind = 'album' AND f.ref_id = al.id AND f.user_id = ");
            q.push_bind(user);
        }
        AlbumList::Frequent | AlbumList::Recent => {
            q.push(
                "JOIN (SELECT t.album_id, sum(s.play_count) AS plays, max(s.last_played_at) AS last
                 FROM play_stats AS s JOIN tracks AS t ON t.id = s.track_id
                 WHERE t.missing_since IS NULL AND s.user_id = ",
            );
            q.push_bind(user);
            q.push(" GROUP BY t.album_id) AS p ON p.album_id = al.id");
        }
        AlbumList::ByArtist => {
            q.push("LEFT JOIN artists AS ar ON ar.id = al.album_artist_id");
        }
        _ => {}
    }
    q.push(" WHERE al.track_count > 0 ");
    let order = match list {
        AlbumList::Random => "random()",
        AlbumList::Newest => "al.added_at DESC, al.id DESC",
        AlbumList::Highest => "r.rating DESC, r.updated_at DESC, al.id",
        AlbumList::Frequent => "p.plays DESC, p.last DESC, al.id",
        AlbumList::Recent => "p.last DESC, al.id",
        AlbumList::ByName => "al.sort_title, al.id",
        AlbumList::ByArtist => "ar.sort_name IS NULL, ar.sort_name, al.sort_title, al.id",
        AlbumList::Starred => "f.created_at DESC, al.id",
        AlbumList::ByYear { from, to } => {
            q.push("AND al.year BETWEEN ");
            q.push_bind(*from.min(to));
            q.push(" AND ");
            q.push_bind(*from.max(to));
            if from > to {
                "al.year DESC, al.sort_title, al.id"
            } else {
                "al.year, al.sort_title, al.id"
            }
        }
        AlbumList::ByGenre(genre) => {
            q.push(
                "AND al.id IN (SELECT ag.album_id FROM album_genres AS ag
                 JOIN genres AS g ON g.id = ag.genre_id WHERE g.name = ",
            );
            q.push_bind(genre.clone());
            q.push(" COLLATE NOCASE)");
            "al.sort_title, al.id"
        }
    };
    q.push(" ORDER BY ").push(order);
    q.push(" LIMIT ")
        .push_bind(size)
        .push(" OFFSET ")
        .push_bind(offset);
    Ok(q.build_query_scalar().fetch_all(db.read()).await?)
}

/// Pushes the condition that the track `t` is present and not disabled by `user`.
fn push_playable(q: &mut QueryBuilder<Sqlite>, user: i64) {
    q.push(
        " WHERE t.missing_since IS NULL AND NOT EXISTS (SELECT 1 FROM disabled_tracks AS d
          WHERE d.track_id = t.id AND d.user_id = ",
    );
    q.push_bind(user).push(")");
}

/// Pushes the condition that the track `t` has the genre named `genre`.
fn push_genre(q: &mut QueryBuilder<Sqlite>, genre: &str) {
    q.push(
        " AND t.id IN (SELECT tg.track_id FROM track_genres AS tg
          JOIN genres AS g ON g.id = tg.genre_id WHERE g.name = ",
    );
    q.push_bind(genre.to_owned()).push(" COLLATE NOCASE)");
}

/// `size` random songs that `user` has not disabled, of `genre` and of the years `from` to `to`
/// when given.
pub async fn random_songs(
    db: &Db,
    user: i64,
    size: i64,
    genre: Option<&str>,
    years: (Option<i64>, Option<i64>),
) -> Result<Vec<i64>, Error> {
    let mut q = QueryBuilder::<Sqlite>::new(
        "SELECT t.id FROM tracks AS t JOIN albums AS al ON al.id = t.album_id",
    );
    push_playable(&mut q, user);
    if let Some(genre) = genre {
        push_genre(&mut q, genre);
    }
    if let Some(from) = years.0 {
        q.push(" AND coalesce(t.year, al.year) >= ").push_bind(from);
    }
    if let Some(to) = years.1 {
        q.push(" AND coalesce(t.year, al.year) <= ").push_bind(to);
    }
    q.push(" ORDER BY random() LIMIT ").push_bind(size);
    Ok(q.build_query_scalar().fetch_all(db.read()).await?)
}

/// The present songs of `genre`, `count` of them after `offset`, by id.
pub async fn genre_songs(db: &Db, genre: &str, count: i64, offset: i64) -> Result<Vec<i64>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT t.id FROM genres AS g JOIN track_genres AS tg ON tg.genre_id = g.id
         JOIN tracks AS t ON t.id = tg.track_id
         WHERE g.name = ? COLLATE NOCASE AND t.missing_since IS NULL
         ORDER BY t.id LIMIT ? OFFSET ?",
    )
    .bind(genre)
    .bind(count)
    .bind(offset)
    .fetch_all(db.read())
    .await?)
}

/// The favorites of `user` of `kind` (`track`, `album` or `artist`), the latest first.
pub async fn starred(db: &Db, user: i64, kind: &str) -> Result<Vec<i64>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT ref_id FROM favorites WHERE user_id = ? AND kind = ?
         ORDER BY created_at DESC, ref_id",
    )
    .bind(user)
    .bind(kind)
    .fetch_all(db.read())
    .await?)
}

/// The songs of the artist named `artist` that `user` played most, `count` of them.
pub async fn top_songs(db: &Db, user: i64, artist: &str, count: i64) -> Result<Vec<i64>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT t.id FROM artists AS ar
         JOIN track_artists AS ta ON ta.artist_id = ar.id AND ta.role = 'primary'
         JOIN tracks AS t ON t.id = ta.track_id AND t.missing_since IS NULL
         JOIN play_stats AS s ON s.track_id = t.id AND s.user_id = ?
         WHERE ar.name = ? COLLATE NOCASE
         ORDER BY s.play_count DESC, s.last_played_at DESC, t.id LIMIT ?",
    )
    .bind(user)
    .bind(artist)
    .bind(count)
    .fetch_all(db.read())
    .await?)
}

/// The main artists that share most genres with `artist`, `count` of them.
pub async fn similar_artists(db: &Db, artist: i64, count: i64) -> Result<Vec<i64>, Error> {
    Ok(sqlx::query_scalar(
        "WITH mine AS (
             SELECT DISTINCT tg.genre_id FROM track_artists AS ta
             JOIN track_genres AS tg ON tg.track_id = ta.track_id
             WHERE ta.artist_id = ?1 AND ta.role = 'primary')
         SELECT ar.id FROM artists AS ar
         JOIN track_artists AS ta ON ta.artist_id = ar.id AND ta.role = 'primary'
         JOIN tracks AS t ON t.id = ta.track_id AND t.missing_since IS NULL
         JOIN track_genres AS tg ON tg.track_id = t.id AND tg.genre_id IN (SELECT genre_id FROM mine)
         WHERE ar.id <> ?1 AND ar.album_count > 0
         GROUP BY ar.id ORDER BY count(DISTINCT tg.genre_id) DESC, count(*) DESC, ar.id LIMIT ?2",
    )
    .bind(artist)
    .bind(count)
    .fetch_all(db.read())
    .await?)
}

/// `count` songs of the artist radio of `seed`: the radio of the main artist of the
/// song, of the album (the one of most of its tracks) or the artist, as the mixes draw it on the
/// day of `clock`. A song is not similar to itself.
pub async fn similar_songs(
    db: &Db,
    user: i64,
    seed: Seed,
    clock: &Clock,
    count: i64,
) -> Result<Vec<i64>, Error> {
    let artist: Option<i64> = match seed {
        Seed::Artist(id) => Some(id),
        Seed::Album(id) => {
            sqlx::query_scalar(
                "SELECT ta.artist_id FROM tracks AS t
                 JOIN track_artists AS ta ON ta.track_id = t.id AND ta.role = 'primary'
                 WHERE t.album_id = ? AND t.missing_since IS NULL
                 GROUP BY ta.artist_id ORDER BY count(*) DESC, min(ta.position), ta.artist_id
                 LIMIT 1",
            )
            .bind(id)
            .fetch_optional(db.read())
            .await?
        }
        Seed::Song(id) => {
            sqlx::query_scalar(
                "SELECT artist_id FROM track_artists WHERE track_id = ? AND role = 'primary'
                 ORDER BY position, artist_id LIMIT 1",
            )
            .bind(id)
            .fetch_optional(db.read())
            .await?
        }
    };
    let Some(artist) = artist else {
        return Ok(Vec::new());
    };
    let skip = match seed {
        Seed::Song(id) => Some(id),
        Seed::Album(_) | Seed::Artist(_) => None,
    };
    let count = usize::try_from(count).unwrap_or(0);
    mixes::radio_songs(db, user, clock, artist, count, skip).await
}
