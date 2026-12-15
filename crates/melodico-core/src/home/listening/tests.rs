use jiff::Timestamp;
use tempfile::TempDir;

use super::*;
use crate::db::testing::{LIBRARY, temp_db};

fn ts(text: &str) -> i64 {
    text.parse::<Timestamp>().expect("a timestamp").as_second()
}

/// Thursday 2026-12-10 12:00 UTC.
const NOW: &str = "2026-12-10T12:00:00Z";

fn clock(tz: &str) -> Clock {
    Clock::new(tz, ts(NOW)).unwrap()
}

/// `LIBRARY` with user 1 and `plays` of it: track, time and milliseconds listened.
async fn with_plays(plays: &[(i64, &str, i64)]) -> (TempDir, Db) {
    let (dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::raw_sql("INSERT INTO users (id, username, display_name) VALUES (1, 'anna', 'Anna')")
        .execute(db.write())
        .await
        .unwrap();
    for &(track, at, ms) in plays {
        sqlx::query(
            "INSERT INTO plays (user_id, track_id, played_at, listened_ms, source)
             VALUES (1, ?, ?, ?, 'web')",
        )
        .bind(track)
        .bind(ts(at))
        .bind(ms)
        .execute(db.write())
        .await
        .unwrap();
    }
    (dir, db)
}

#[test]
fn the_peak_is_the_three_hours_with_the_most_plays() {
    let mut heat = vec![vec![0; 24]; 7];
    assert_eq!(peak(&heat), None);
    heat[1][9] = 5;
    let morning = Peak {
        start_hour: 7,
        end_hour: 10,
        period: Period::Morning,
    };
    assert_eq!(peak(&heat), Some(morning), "the earliest of equal windows");
    heat[0][20] = 2;
    heat[3][21] = 3;
    heat[6][22] = 1;
    let evening = Peak {
        start_hour: 20,
        end_hour: 23,
        period: Period::Evening,
    };
    assert_eq!(peak(&heat), Some(evening), "every day counts");
    heat[2][23] = 4;
    heat[2][0] = 4;
    heat[2][1] = 4;
    let night = Peak {
        start_hour: 23,
        end_hour: 2,
        period: Period::Night,
    };
    assert_eq!(peak(&heat), Some(night), "across midnight");
}

#[tokio::test]
async fn the_rhythm_follows_the_time_zone_of_the_user() {
    let (_dir, db) = with_plays(&[
        // Tuesday 20:30 and 21:10 in Rome, 19:30 and 20:10 in UTC.
        (1, "2026-12-08T19:30:00Z", 60_000),
        (2, "2026-12-08T19:30:00Z", 60_000),
        (1, "2026-12-01T20:10:00Z", 60_000),
        // More than 8 weeks ago.
        (1, "2026-10-01T20:00:00Z", 60_000),
    ])
    .await;
    let rome = rhythm(&db, 1, &clock("Europe/Rome")).await.unwrap();
    assert_eq!((rome.heatmap[1][20], rome.heatmap[1][21]), (2, 1));
    assert_eq!(rome.heatmap.iter().flatten().sum::<i64>(), 3);
    let peak = rome.peak.unwrap();
    assert_eq!((peak.start_hour, peak.end_hour), (19, 22));
    let utc = rhythm(&db, 1, &clock("UTC")).await.unwrap();
    assert_eq!((utc.heatmap[1][19], utc.heatmap[1][20]), (2, 1));
    assert_eq!(
        rhythm(&db, 2, &clock("UTC")).await.unwrap(),
        Rhythm::default()
    );
}

#[tokio::test]
async fn the_week_starts_on_monday_in_the_time_zone_of_the_user() {
    let (_dir, db) = with_plays(&[
        // Monday 00:30 in Rome, still Sunday in UTC.
        (1, "2026-12-06T23:30:00Z", 60_000),
        (1, "2026-12-09T10:00:00Z", 120_000),
        // The week before: Wednesday, before the same point of the week, and Friday, after it.
        (1, "2026-12-02T10:00:00Z", 90_000),
        (1, "2026-12-04T10:00:00Z", 500_000),
    ])
    .await;
    let rome = week(&db, 1, &clock("Europe/Rome")).await.unwrap();
    assert_eq!(
        rome,
        Week {
            listened_ms: 180_000,
            previous_ms: 90_000,
            change_percent: Some(100),
            days_ms: vec![60_000, 0, 120_000, 0, 0, 0, 0],
        }
    );
    let utc = week(&db, 1, &clock("UTC")).await.unwrap();
    assert_eq!(
        (utc.listened_ms, utc.previous_ms, utc.change_percent),
        (120_000, 90_000, Some(33))
    );
    let none = week(&db, 2, &clock("UTC")).await.unwrap();
    assert_eq!(none, Week::default(), "no change without a week before");
}

#[tokio::test]
async fn the_month_counts_the_plays_of_the_present_tracks_from_the_first_of_the_month() {
    let (_dir, db) = with_plays(&[
        // 1 December 00:30 in Rome, still November in UTC.
        (1, "2026-11-30T23:30:00Z", 60_000),
        (2, "2026-12-05T10:00:00Z", 60_000),
        (2, "2026-11-20T10:00:00Z", 60_000),
    ])
    .await;
    let (artist, album) = month(&db, 1, &clock("Europe/Rome")).await.unwrap();
    let artist = artist.unwrap();
    assert_eq!(
        (artist.id, artist.name.as_str(), artist.plays),
        (1, "Artist", 2)
    );
    assert_eq!(album, Some((1, 2)));
    let (artist, album) = month(&db, 1, &clock("UTC")).await.unwrap();
    assert_eq!((artist.map(|a| a.plays), album), (Some(1), Some((1, 1))));
    sqlx::raw_sql("UPDATE tracks SET missing_since = 1")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(month(&db, 1, &clock("UTC")).await.unwrap(), (None, None));
}
