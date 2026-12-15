//! What the user listened to: the rhythm of the last weeks, this week, and the artist and the album
//! of the month. Plays are summed by quarter hour in SQLite, then placed in the time zone of the
//! user: every UTC offset in use is a multiple of 15 minutes, so a quarter hour never spans two
//! local hours or days.

use std::cmp::Reverse;

use serde::Serialize;

use super::clock::Clock;
use crate::db::Db;
use crate::library::Error;

/// The weeks of the heat map.
pub const WEEKS: i64 = 8;
/// The hours of the peak: "tra le 20 e le 23".
const PEAK_HOURS: u8 = 3;
const DAY: i64 = 86_400;

/// "Il tuo ritmo di ascolto".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Rhythm {
    /// The plays of the last 8 weeks by local day and hour: 7 rows, Monday first, of 24 hours.
    pub heatmap: Vec<Vec<i64>>,
    /// The 3 hours of the day with the most plays; null without plays.
    pub peak: Option<Peak>,
}

impl Default for Rhythm {
    fn default() -> Self {
        Rhythm {
            heatmap: vec![vec![0; 24]; 7],
            peak: None,
        }
    }
}

/// The hours when the user listens most: "Ascolti soprattutto la sera, tra le 20 e le 23".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Peak {
    /// The first hour, 0 to 23.
    pub start_hour: u8,
    /// The hour it ends, 0 to 23: 23 for "tra le 20 e le 23", 0 for midnight.
    pub end_hour: u8,
    pub period: Period,
}

/// The part of the day of the middle hour of the peak.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    /// 5 to 12.
    Morning,
    /// 12 to 18.
    Afternoon,
    /// 18 to 23.
    Evening,
    /// 23 to 5.
    Night,
}

impl Period {
    fn of(hour: u8) -> Period {
        match hour {
            5..=11 => Period::Morning,
            12..=17 => Period::Afternoon,
            18..=22 => Period::Evening,
            _ => Period::Night,
        }
    }
}

/// The peak of `heatmap`: the 3 hours in a row, across midnight too, with the most plays; the
/// earliest of equal ones.
pub(super) fn peak(heatmap: &[Vec<i64>]) -> Option<Peak> {
    let hour = |h: u8| -> i64 { heatmap.iter().map(|day| day[usize::from(h % 24)]).sum() };
    let window = |start: u8| -> i64 { (0..PEAK_HOURS).map(|k| hour(start + k)).sum() };
    let start = (0..24).max_by_key(|&start| (window(start), Reverse(start)))?;
    (window(start) > 0).then(|| Peak {
        start_hour: start,
        end_hour: (start + PEAK_HOURS) % 24,
        period: Period::of((start + PEAK_HOURS / 2) % 24),
    })
}

/// "Questa settimana", from Monday in the time zone of the user.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Week {
    /// The time listened this week, in milliseconds.
    pub listened_ms: i64,
    /// The time listened in the week before, up to the same point of the week.
    pub previous_ms: i64,
    /// The change from `previous_ms` in percent, rounded: 18 for "+18%"; null when `previous_ms`
    /// is 0.
    pub change_percent: Option<i64>,
    /// The time listened each day of this week, Monday first: 7 values.
    pub days_ms: Vec<i64>,
}

impl Default for Week {
    fn default() -> Self {
        Week {
            listened_ms: 0,
            previous_ms: 0,
            change_percent: None,
            days_ms: vec![0; 7],
        }
    }
}

/// "Artista del mese": a main artist of the tracks played.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct MonthArtist {
    pub id: i64,
    pub name: String,
    /// The reference of the image of the artist, if any.
    pub image: Option<String>,
    /// The plays of the user this month.
    pub plays: i64,
}

/// The rhythm of the last [`WEEKS`] weeks.
pub(super) async fn rhythm(db: &Db, user: i64, clock: &Clock) -> Result<Rhythm, Error> {
    let from = clock.now() - WEEKS * 7 * DAY;
    let rows = sqlx::query!(
        r#"SELECT played_at / 900 AS "quarter!: i64", count(*) AS "plays!: i64"
           FROM plays WHERE user_id = ? AND played_at >= ?
           GROUP BY played_at / 900"#,
        user,
        from
    )
    .fetch_all(db.read())
    .await?;
    let mut rhythm = Rhythm::default();
    for row in rows {
        if let Some((day, hour)) = clock.slot(row.quarter * 900) {
            rhythm.heatmap[day][hour] += row.plays;
        }
    }
    rhythm.peak = peak(&rhythm.heatmap);
    Ok(rhythm)
}

/// The time listened this week and in the week before.
pub(super) async fn week(db: &Db, user: i64, clock: &Clock) -> Result<Week, Error> {
    let monday = clock.monday()?;
    let start = clock.start_of(monday)?;
    let previous = clock.start_of(Clock::days_before(monday, 7)?)?;
    let until = previous + (clock.now() - start);
    let rows = sqlx::query!(
        r#"SELECT played_at / 900 AS "quarter!: i64", played_at < ?3 AS "before!: bool",
                  sum(listened_ms) AS "listened_ms!: i64"
           FROM plays WHERE user_id = ?1 AND played_at >= ?2
           GROUP BY played_at / 900, played_at < ?3"#,
        user,
        previous,
        until
    )
    .fetch_all(db.read())
    .await?;
    let mut week = Week::default();
    for row in rows {
        if row.quarter * 900 >= start {
            if let Some((day, _)) = clock.slot(row.quarter * 900) {
                week.days_ms[day] += row.listened_ms;
            }
            week.listened_ms += row.listened_ms;
        } else if row.before {
            week.previous_ms += row.listened_ms;
        }
    }
    let (now, before) = (week.listened_ms, week.previous_ms);
    // Rounded half up: floor(change / before + 1/2).
    week.change_percent =
        (before > 0).then(|| (2 * (now - before) * 100 + before).div_euclid(2 * before));
    Ok(week)
}

/// The artist and the album (id and plays) most played this calendar month, of the present tracks;
/// the last played of equal ones.
pub(super) async fn month(
    db: &Db,
    user: i64,
    clock: &Clock,
) -> Result<(Option<MonthArtist>, Option<(i64, i64)>), Error> {
    let from = clock.start_of(clock.today().first_of_month())?;
    let artist = sqlx::query_as!(
        MonthArtist,
        r#"SELECT ar.id AS "id!: i64", ar.name AS "name!: String",
                  ar.image_ref AS "image?: String", count(*) AS "plays!: i64"
           FROM plays AS p
           JOIN tracks AS t INDEXED BY tracks_present_album ON t.id = p.track_id
           JOIN track_artists AS ta ON ta.track_id = p.track_id AND ta.role = 'primary'
           JOIN artists AS ar ON ar.id = ta.artist_id
           WHERE p.user_id = ? AND p.played_at >= ? AND t.missing_since IS NULL
           GROUP BY ar.id ORDER BY 4 DESC, max(p.played_at) DESC LIMIT 1"#,
        user,
        from
    )
    .fetch_optional(db.read());
    let album = sqlx::query!(
        r#"SELECT t.album_id AS "id!: i64", count(*) AS "plays!: i64"
           FROM plays AS p
           JOIN tracks AS t INDEXED BY tracks_present_album ON t.id = p.track_id
           WHERE p.user_id = ? AND p.played_at >= ? AND t.missing_since IS NULL
           GROUP BY t.album_id ORDER BY 2 DESC, max(p.played_at) DESC LIMIT 1"#,
        user,
        from
    )
    .fetch_optional(db.read());
    let (artist, album) = tokio::try_join!(artist, album)?;
    Ok((artist, album.map(|a| (a.id, a.plays))))
}

#[cfg(test)]
mod tests;
