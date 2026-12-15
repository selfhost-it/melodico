//! "Radio artista": the artists close to a seed artist in the library of the user, and a draw of
//! their tracks. Close means main artists that share genres with the seed, and those the user played
//! within 30 minutes of it.

use std::collections::HashMap;

use super::{Day, Kind};
use crate::db::Db;
use crate::library::{Error, Named};

/// Two plays this close, in seconds, are of the same session.
const NEAR: i64 = 30 * 60;

/// The artist the user played most in the 7 days before today; the one played last wins a tie.
pub(super) async fn top_artist(db: &Db, user: i64, day: Day) -> Result<Option<i64>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT ta.artist_id FROM plays AS p
         JOIN track_artists AS ta ON ta.track_id = p.track_id AND ta.role = 'primary'
         WHERE p.user_id = ? AND p.played_at >= ? AND p.played_at < ?
         GROUP BY ta.artist_id ORDER BY count(*) DESC, max(p.played_at) DESC, ta.artist_id
         LIMIT 1",
    )
    .bind(user)
    .bind(day.week)
    .bind(day.start)
    .fetch_optional(db.read())
    .await?)
}

/// The artist `id`, if there is one.
pub(super) async fn named(db: &Db, id: i64) -> Result<Option<Named>, Error> {
    let row: Option<(i64, String)> = sqlx::query_as("SELECT id, name FROM artists WHERE id = ?")
        .bind(id)
        .fetch_optional(db.read())
        .await?;
    Ok(row.map(|(id, name)| Named { id, name }))
}

/// The artists of the radio of `seed` with their weights: each genre shared counts 1, the plays of
/// the user near a play of `seed` before today count ln(1 + plays). `seed` weighs as the
/// closest artist, at least 1.
async fn weights(db: &Db, user: i64, day: Day, seed: i64) -> Result<HashMap<i64, f64>, Error> {
    let genres: Vec<(i64, i32)> = sqlx::query_as(
        "WITH mine AS (
             SELECT DISTINCT tg.genre_id FROM track_artists AS ta
             JOIN tracks AS t ON t.id = ta.track_id AND t.missing_since IS NULL
             JOIN track_genres AS tg ON tg.track_id = ta.track_id
             WHERE ta.artist_id = ?1 AND ta.role = 'primary')
         SELECT ta.artist_id, count(DISTINCT tg.genre_id) FROM track_genres AS tg
         JOIN tracks AS t ON t.id = tg.track_id AND t.missing_since IS NULL
         JOIN track_artists AS ta ON ta.track_id = tg.track_id AND ta.role = 'primary'
         WHERE tg.genre_id IN (SELECT genre_id FROM mine) AND ta.artist_id <> ?1
         GROUP BY ta.artist_id",
    )
    .bind(seed)
    .fetch_all(db.read())
    .await?;
    let near: Vec<(i64, i32)> = sqlx::query_as(
        "SELECT ta2.artist_id, count(DISTINCT p2.id) FROM track_artists AS ta1
         JOIN plays AS p1 ON p1.track_id = ta1.track_id AND p1.user_id = ?1 AND p1.played_at < ?3
         JOIN plays AS p2 ON p2.user_id = ?1
             AND p2.played_at BETWEEN p1.played_at - ?4 AND p1.played_at + ?4
             AND p2.played_at < ?3
         JOIN track_artists AS ta2 ON ta2.track_id = p2.track_id AND ta2.role = 'primary'
         WHERE ta1.artist_id = ?2 AND ta1.role = 'primary' AND ta2.artist_id <> ?2
         GROUP BY ta2.artist_id",
    )
    .bind(user)
    .bind(seed)
    .bind(day.start)
    .bind(NEAR)
    .fetch_all(db.read())
    .await?;
    let mut weights: HashMap<i64, f64> = HashMap::new();
    for (artist, shared) in genres {
        *weights.entry(artist).or_default() += f64::from(shared);
    }
    for (artist, plays) in near {
        *weights.entry(artist).or_default() += f64::from(plays).ln_1p();
    }
    let closest = weights.values().copied().fold(1.0, f64::max);
    weights.insert(seed, closest);
    Ok(weights)
}

/// `count` tracks of the radio of `seed` that the user may play, but `skip`, drawn with the dice
/// of the day. The present tracks of an artist share its weight, so an artist with many tracks does
/// not fill the radio; disabled ones count too, so disabling a track today takes out only that one.
pub(super) async fn draw(
    db: &Db,
    user: i64,
    day: Day,
    seed: i64,
    count: usize,
    skip: Option<i64>,
) -> Result<Vec<i64>, Error> {
    let weights = weights(db, user, day, seed).await?;
    let artists: Vec<i64> = weights.keys().copied().collect();
    let rows: Vec<(i64, i64, bool)> = sqlx::query_as(
        "SELECT t.id, ta.artist_id, EXISTS (SELECT 1 FROM disabled_tracks AS d
             WHERE d.track_id = t.id AND d.user_id = ?1)
         FROM track_artists AS ta JOIN tracks AS t ON t.id = ta.track_id
         WHERE ta.role = 'primary' AND ta.artist_id IN (SELECT value FROM json_each(?2))
         AND t.missing_since IS NULL",
    )
    .bind(user)
    .bind(serde_json::to_string(&artists).expect("ids serialize"))
    .fetch_all(db.read())
    .await?;
    let mut tracks_of: HashMap<i64, u32> = HashMap::new();
    for (_, artist, _) in &rows {
        *tracks_of.entry(*artist).or_default() += 1;
    }
    let mut items: HashMap<i64, f64> = HashMap::new();
    for (track, artist, disabled) in rows {
        if disabled {
            continue;
        }
        let share = weights[&artist] / f64::from(tracks_of[&artist]);
        let weight = items.entry(track).or_default();
        *weight = weight.max(share);
    }
    if let Some(skip) = skip {
        items.remove(&skip);
    }
    let items: Vec<(i64, f64)> = items.into_iter().collect();
    Ok(day.dice(user, Kind::ArtistRadio, seed).draw(&items, count))
}
