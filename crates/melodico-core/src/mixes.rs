//! The mixes of the Home: "Solo 5 stelle", "Mai ascoltati" and "Radio artista", from the
//! ratings, the plays and the genres of the library: no audio analysis, no AI. The dice of the day
//! of the user draw each mix, so it stays the same all day and changes the next; plays and ratings
//! count up to the start of the day, so listening to a mix or rating a track does not change it.
//! The Artist page and `getSimilarSongs` of Subsonic play the artist radio. See
//! docs/library-api.md, "Mixes".

mod dice;
mod radio;

use serde::{Deserialize, Serialize};

use crate::color;
use crate::db::Db;
use crate::home::Clock;
use crate::library::tracks::{self, Track};
use crate::library::{Error, Named};
use dice::Dice;

/// The tracks of a mix, at most.
pub const SIZE: usize = 50;
/// The albums of "Mai ascoltati".
pub const ALBUMS: usize = 4;
/// The covers of a mix.
const COVERS: usize = 4;

/// The SQL condition that the track `t` is present and not disabled by the user `?1`.
macro_rules! playable {
    () => {
        "t.missing_since IS NULL AND NOT EXISTS (SELECT 1 FROM disabled_tracks AS d
         WHERE d.track_id = t.id AND d.user_id = ?1)"
    };
}

/// A mix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = MixKind)]
pub enum Kind {
    /// "Radio artista": the seed artist and the artists close to it in the library.
    ArtistRadio,
    /// "Solo 5 stelle": the tracks the user rated 5.
    FiveStars,
    /// "Mai ascoltati": albums the user never played.
    Unplayed,
}

impl Kind {
    /// The mixes in the order of the day they rotate from.
    const ALL: [Kind; 3] = [Kind::ArtistRadio, Kind::FiveStars, Kind::Unplayed];

    fn number(self) -> i64 {
        match self {
            Kind::ArtistRadio => 1,
            Kind::FiveStars => 2,
            Kind::Unplayed => 3,
        }
    }
}

/// A mix as the Home shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Mix {
    pub kind: Kind,
    /// The seed artist of the radio; null for the other mixes.
    pub artist: Option<Named>,
    pub track_count: usize,
    /// The albums of its first tracks, up to 4 and each once, for the cover of the mix.
    pub covers: Vec<MixCover>,
}

/// An album on the cover of a mix.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct MixCover {
    pub album_id: i64,
    /// The hash of the cover, for `v` in its URL; null without a cover.
    pub cover_hash: Option<String>,
    /// Album cover color in `#rrggbb`, when available.
    pub dominant_color: Option<String>,
    /// Cover color darkened for backgrounds behind light text.
    pub ambient_color: Option<String>,
}

/// A mix with its tracks, in the order they play.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct MixTracks {
    #[serde(flatten)]
    pub mix: Mix,
    pub tracks: Vec<Track>,
}

/// The day of the mixes of a user.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Day {
    /// Days from 1970-01-01 to the local date.
    number: i64,
    /// The start of the day, Unix seconds: plays count before it.
    start: i64,
    /// The start of the 7 days before.
    week: i64,
}

impl Day {
    pub(crate) fn of(clock: &Clock) -> Result<Day, Error> {
        let today = clock.today();
        Ok(Day {
            number: clock.day_number()?,
            start: clock.start_of(today)?,
            week: clock.start_of(Clock::days_before(today, 7)?)?,
        })
    }

    fn dice(self, user: i64, kind: Kind, seed: i64) -> Dice {
        Dice::new(&[self.number, user, kind.number(), seed])
    }
}

/// The mixes of `user` today, the featured one first: it changes every day. A mix without tracks
/// is left out.
pub async fn list(db: &Db, user: i64, clock: &Clock) -> Result<Vec<Mix>, Error> {
    let day = Day::of(clock)?;
    // Rotate before leaving out the empty mixes, so a mix that empties during the day does not move
    // the others.
    let mut kinds = Kind::ALL;
    kinds.rotate_left(usize::try_from(day.number).unwrap_or(0) % Kind::ALL.len());
    let mut mixes = Vec::new();
    for kind in kinds {
        match mix(db, user, day, kind, None).await {
            Ok(found) if !found.tracks.is_empty() => mixes.push(found.mix),
            Ok(_) | Err(Error::NotFound) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(mixes)
}

/// The mix `kind` of `user` today. `seed` is the artist of the radio; without it, the artist the
/// user played most in the 7 days before today. `NotFound` for an unknown artist, or for the radio
/// without a seed or plays.
pub async fn tracks(
    db: &Db,
    user: i64,
    clock: &Clock,
    kind: Kind,
    seed: Option<i64>,
) -> Result<MixTracks, Error> {
    mix(db, user, Day::of(clock)?, kind, seed).await
}

/// `count` songs of the radio of `artist` for `user` today, but `skip`: `getSimilarSongs`.
pub async fn radio_songs(
    db: &Db,
    user: i64,
    clock: &Clock,
    artist: i64,
    count: usize,
    skip: Option<i64>,
) -> Result<Vec<i64>, Error> {
    radio::draw(db, user, Day::of(clock)?, artist, count, skip).await
}

async fn mix(
    db: &Db,
    user: i64,
    day: Day,
    kind: Kind,
    seed: Option<i64>,
) -> Result<MixTracks, Error> {
    let (ids, artist) = match (kind, seed) {
        (Kind::ArtistRadio, seed) => {
            let seed = match seed {
                Some(id) => id,
                None => radio::top_artist(db, user, day)
                    .await?
                    .ok_or(Error::NotFound)?,
            };
            let artist = radio::named(db, seed).await?.ok_or(Error::NotFound)?;
            let ids = radio::draw(db, user, day, seed, SIZE, None).await?;
            (ids, Some(artist))
        }
        (_, Some(_)) => return Err(Error::Invalid("only the artist radio takes a seed")),
        (Kind::FiveStars, None) => (five_stars(db, user, day).await?, None),
        (Kind::Unplayed, None) => (unplayed(db, user, day).await?, None),
    };
    let mut found = tracks::by_ids(db, user, &ids).await?;
    let tracks: Vec<Track> = ids.iter().filter_map(|id| found.remove(id)).collect();
    let mut covers: Vec<MixCover> = Vec::new();
    for track in &tracks {
        if covers.len() < COVERS && covers.iter().all(|c| c.album_id != track.album_id) {
            covers.push(MixCover {
                album_id: track.album_id,
                cover_hash: track.cover_hash.clone(),
                dominant_color: None,
                ambient_color: None,
            });
        }
    }
    if !covers.is_empty() {
        let ids: Vec<_> = covers.iter().map(|c| c.album_id).collect();
        let ids = serde_json::to_string(&ids).expect("ids serialize");
        let colors = sqlx::query!(
            r#"SELECT id AS "id!: i64", dominant_color AS "color?: String" FROM albums
               WHERE id IN (SELECT value FROM json_each(?))"#,
            ids
        )
        .fetch_all(db.read())
        .await?;
        for row in colors {
            if let Some(cover) = covers.iter_mut().find(|c| c.album_id == row.id) {
                cover.ambient_color = row.color.as_deref().and_then(color::ambient_hex);
                cover.dominant_color = row.color;
            }
        }
    }
    Ok(MixTracks {
        mix: Mix {
            kind,
            artist,
            track_count: tracks.len(),
            covers,
        },
        tracks,
    })
}

/// "Solo 5 stelle": [`SIZE`] of the tracks the user rated 5 before today, so a rating given
/// today does not change the mix until tomorrow.
async fn five_stars(db: &Db, user: i64, day: Day) -> Result<Vec<i64>, Error> {
    let ids: Vec<i64> = sqlx::query_scalar(concat!(
        "SELECT t.id FROM ratings AS r JOIN tracks AS t ON t.id = r.ref_id
         WHERE r.user_id = ?1 AND r.kind = 'track' AND r.rating = 5 AND r.updated_at < ?2 AND ",
        playable!()
    ))
    .bind(user)
    .bind(day.start)
    .fetch_all(db.read())
    .await?;
    let items: Vec<(i64, f64)> = ids.into_iter().map(|id| (id, 1.0)).collect();
    Ok(day.dice(user, Kind::FiveStars, 0).draw(&items, SIZE))
}

/// "Mai ascoltati": [`ALBUMS`] albums with no play of the user before today, each whole, in the
/// order of the album page.
async fn unplayed(db: &Db, user: i64, day: Day) -> Result<Vec<i64>, Error> {
    let albums: Vec<i64> = sqlx::query_scalar(concat!(
        "SELECT al.id FROM albums AS al WHERE al.track_count > 0
         AND NOT EXISTS (SELECT 1 FROM tracks AS t
             JOIN plays AS p ON p.track_id = t.id AND p.user_id = ?1 AND p.played_at < ?2
             WHERE t.album_id = al.id)
         AND EXISTS (SELECT 1 FROM tracks AS t WHERE t.album_id = al.id AND ",
        playable!(),
        ")"
    ))
    .bind(user)
    .bind(day.start)
    .fetch_all(db.read())
    .await?;
    let items: Vec<(i64, f64)> = albums.into_iter().map(|id| (id, 1.0)).collect();
    let picked = day.dice(user, Kind::Unplayed, 0).draw(&items, ALBUMS);
    Ok(sqlx::query_scalar(concat!(
        "SELECT t.id FROM tracks AS t JOIN json_each(?2) AS pick ON pick.value = t.album_id
         WHERE ",
        playable!(),
        " ORDER BY pick.key, coalesce(t.disc_no, 1), t.track_no IS NULL, t.track_no,
           t.sort_title, t.id"
    ))
    .bind(user)
    .bind(serde_json::to_string(&picked).expect("ids serialize"))
    .fetch_all(db.read())
    .await?)
}

#[cfg(test)]
mod tests;
