use std::collections::BTreeSet;
use std::fmt::Write as _;

use jiff::Timestamp;

use super::*;
use crate::db::testing::temp_db;
use crate::library::user_data;

fn ts(text: &str) -> i64 {
    text.parse::<Timestamp>().expect("a timestamp").as_second()
}

fn at(text: &str) -> Clock {
    Clock::new("UTC", ts(text)).unwrap()
}

/// Five artists of known genres, each with an album of 3 tracks: Ada and Bix play Jazz, Rex and
/// Tom Rock, Sky Ambient. Album `n` is of artist `n`; its tracks are `3n - 2` to `3n`.
async fn library() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    let artists = [
        (1, "Ada", 1),
        (2, "Bix", 1),
        (3, "Rex", 2),
        (4, "Sky", 3),
        (5, "Tom", 2),
    ];
    let mut sql = String::from(
        "INSERT INTO users (id, username, display_name) VALUES (1, 'anna', 'Anna');
         INSERT INTO genres (id, name, name_norm) VALUES
             (1, 'Jazz', 'jazz'), (2, 'Rock', 'rock'), (3, 'Ambient', 'ambient');",
    );
    for (id, name, genre) in artists {
        write!(
            sql,
            "INSERT INTO folders (id, path, parent_id, name, mtime) VALUES ({id}, '{name}', NULL, '{name}', 0);
             INSERT INTO artists (id, name, sort_name, name_norm) VALUES ({id}, '{name}', '{name}', '{name}');
             INSERT INTO albums (id, folder_id, title, sort_title, album_artist_id, genre_primary_id, track_count)
                 VALUES ({id}, {id}, 'Album {name}', 'Album {name}', {id}, {genre}, 3);"
        )
        .unwrap();
        for number in 1..=3 {
            let track = 3 * id - 3 + number;
            write!(
                sql,
                "INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint,
                     track_no, title, sort_title, codec, container, is_lossless, is_hires)
                 VALUES ({track}, {id}, {id}, '{name}/{number}.flac', 1, 0, 'fp{track}', {number},
                     'T{track}', 'T{track}', 'flac', 'flac', 1, 0);
                 INSERT INTO track_artists (track_id, artist_id, role, position) VALUES ({track}, {id}, 'primary', 0);
                 INSERT INTO track_genres (track_id, genre_id, position) VALUES ({track}, {genre}, 0);"
            )
            .unwrap();
        }
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(db.write())
        .await
        .unwrap();
    (dir, db)
}

async fn run(db: &Db, sql: &'static str) {
    sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
}

async fn play(db: &Db, track: i64, at: &str) {
    sqlx::query(
        "INSERT INTO plays (user_id, track_id, played_at, listened_ms, source) VALUES (1, ?, ?, 1000, 'web')",
    )
    .bind(track)
    .bind(ts(at))
    .execute(db.write())
    .await
    .unwrap();
}

fn ids(mix: &MixTracks) -> Vec<i64> {
    mix.tracks.iter().map(|t| t.id).collect()
}

/// The artists of the tracks of `mix`: the album of each track is that of its artist.
fn artists(mix: &MixTracks) -> BTreeSet<i64> {
    mix.tracks.iter().map(|t| t.album_id).collect()
}

#[tokio::test]
async fn five_stars_is_stable_all_day_and_leaves_out_disabled_tracks() {
    let (_dir, db) = library().await;
    run(
        &db,
        "UPDATE albums SET dominant_color = printf('#%06d', id);
         INSERT INTO ratings (user_id, kind, ref_id, rating, updated_at)
             SELECT 1, 'track', id, 5, 0 FROM tracks WHERE id <= 10;
         INSERT INTO ratings (user_id, kind, ref_id, rating, updated_at) VALUES (1, 'track', 11, 4, 0);
         INSERT INTO disabled_tracks (user_id, track_id) VALUES (1, 3);",
    )
    .await;
    let morning = tracks(&db, 1, &at("2026-12-10T00:10:00Z"), Kind::FiveStars, None)
        .await
        .unwrap();
    let found: BTreeSet<i64> = ids(&morning).into_iter().collect();
    assert_eq!(found, BTreeSet::from([1, 2, 4, 5, 6, 7, 8, 9, 10]));
    user_data::rate(&db, 1, user_data::Kind::Track, 1, Some(5))
        .await
        .unwrap();
    sqlx::query("UPDATE ratings SET rating = 5, updated_at = ? WHERE ref_id = 11")
        .bind(ts("2026-12-10T12:00:00Z"))
        .execute(db.write())
        .await
        .unwrap();
    let evening = tracks(&db, 1, &at("2026-12-10T23:50:00Z"), Kind::FiveStars, None)
        .await
        .unwrap();
    assert_eq!(
        ids(&morning),
        ids(&evening),
        "the same all day, a new 5 and the same 5 again included"
    );
    let tomorrow = tracks(&db, 1, &at("2026-12-11T12:00:00Z"), Kind::FiveStars, None)
        .await
        .unwrap();
    assert!(
        ids(&tomorrow).contains(&11),
        "the new 5 counts from tomorrow"
    );
    let mut other_days = Vec::new();
    for day in 11..14 {
        let clock = at(&format!("2026-12-{day}T12:00:00Z"));
        other_days.push(ids(&tracks(&db, 1, &clock, Kind::FiveStars, None)
            .await
            .unwrap()));
    }
    assert!(
        other_days.iter().any(|o| *o != ids(&morning)),
        "another day, another order"
    );
    assert_eq!(morning.mix.covers.len(), 4);
    for cover in &morning.mix.covers {
        assert_eq!(cover.ambient_color, cover.dominant_color);
        assert_eq!(
            cover.dominant_color,
            Some(format!("#{:06}", cover.album_id))
        );
    }
    assert_eq!(morning.mix.track_count, 9);
}

#[tokio::test]
async fn unplayed_gives_whole_albums_never_played_before_today() {
    let (_dir, db) = library().await;
    play(&db, 1, "2026-12-09T20:00:00Z").await;
    run(
        &db,
        "INSERT INTO disabled_tracks (user_id, track_id) VALUES (1, 7), (1, 8), (1, 9), (1, 5);",
    )
    .await;
    let clock = at("2026-12-10T12:00:00Z");
    let before = tracks(&db, 1, &clock, Kind::Unplayed, None).await.unwrap();
    // Album 1 was played, album 3 has every track disabled.
    assert_eq!(artists(&before), BTreeSet::from([2, 4, 5]));
    for album in [2, 4, 5] {
        let order: Vec<i64> = before
            .tracks
            .iter()
            .filter(|t| t.album_id == album)
            .map(|t| t.id)
            .collect();
        let all: Vec<i64> = (3 * album - 2..=3 * album).filter(|id| *id != 5).collect();
        assert_eq!(order, all, "album {album} whole, in its order");
    }
    play(&db, 4, "2026-12-10T11:00:00Z").await;
    let after = tracks(&db, 1, &clock, Kind::Unplayed, None).await.unwrap();
    assert_eq!(
        ids(&before),
        ids(&after),
        "playing the mix today does not change it"
    );
}

#[tokio::test]
async fn the_artist_radio_plays_artists_of_the_genre_and_of_the_sessions() {
    let (_dir, db) = library().await;
    let clock = at("2026-12-10T12:00:00Z");
    let jazz = tracks(&db, 1, &clock, Kind::ArtistRadio, Some(1))
        .await
        .unwrap();
    assert_eq!(
        artists(&jazz),
        BTreeSet::from([1, 2]),
        "Ada and Bix share Jazz"
    );
    assert_eq!(
        jazz.mix.artist.as_ref().map(|a| a.name.as_str()),
        Some("Ada")
    );

    // Tom within 30 minutes of Ada, Rex two hours later, Sky only today.
    play(&db, 1, "2026-12-08T20:00:00Z").await;
    play(&db, 13, "2026-12-08T20:20:00Z").await;
    play(&db, 7, "2026-12-08T22:00:00Z").await;
    play(&db, 2, "2026-12-10T08:00:00Z").await;
    play(&db, 10, "2026-12-10T08:05:00Z").await;
    run(
        &db,
        "INSERT INTO disabled_tracks (user_id, track_id) VALUES (1, 4);",
    )
    .await;
    let radio = tracks(&db, 1, &clock, Kind::ArtistRadio, Some(1))
        .await
        .unwrap();
    assert_eq!(artists(&radio), BTreeSet::from([1, 2, 5]));
    assert!(!ids(&radio).contains(&4), "a disabled track is not played");

    let similar = radio_songs(&db, 1, &clock, 1, 50, Some(1)).await.unwrap();
    let expected: Vec<i64> = ids(&radio).into_iter().filter(|id| *id != 1).collect();
    assert_eq!(
        similar, expected,
        "getSimilarSongs plays the same radio, without the song"
    );
    assert_eq!(
        radio_songs(&db, 1, &clock, 1, 2, None).await.unwrap().len(),
        2
    );
}

#[tokio::test]
async fn disabling_a_track_today_takes_only_that_track_out_of_the_radio() {
    let (_dir, db) = library().await;
    let days: Vec<Clock> = (0..30)
        .map(|n| Clock::new("UTC", ts("2026-12-10T12:00:00Z") + n * 86_400).unwrap())
        .collect();
    let mut before = Vec::new();
    for clock in &days {
        before.push(radio_songs(&db, 1, clock, 1, 50, None).await.unwrap());
    }
    run(
        &db,
        "INSERT INTO disabled_tracks (user_id, track_id) VALUES (1, 2);",
    )
    .await;
    for (clock, before) in days.iter().zip(before) {
        let after = radio_songs(&db, 1, clock, 1, 50, None).await.unwrap();
        let expected: Vec<i64> = before.into_iter().filter(|id| *id != 2).collect();
        assert_eq!(after, expected, "the same radio without track 2");
    }
}

#[tokio::test]
async fn the_home_lists_the_mixes_and_the_featured_one_rotates_daily() {
    let (_dir, db) = library().await;
    let clock = at("2026-12-10T12:00:00Z");
    assert_eq!(
        list(&db, 1, &clock)
            .await
            .unwrap()
            .iter()
            .map(|m| m.kind)
            .collect::<Vec<_>>(),
        rotated(&clock, &[Kind::Unplayed]),
        "a new user: no ratings, no plays"
    );
    run(
        &db,
        "INSERT INTO ratings (user_id, kind, ref_id, rating, updated_at) VALUES (1, 'track', 7, 5, 0);",
    )
    .await;
    play(&db, 4, "2026-12-09T20:00:00Z").await;
    play(&db, 7, "2026-12-09T20:10:00Z").await;
    play(&db, 8, "2026-12-09T20:20:00Z").await;
    let mixes = list(&db, 1, &clock).await.unwrap();
    let kinds: Vec<Kind> = mixes.iter().map(|m| m.kind).collect();
    assert_eq!(kinds, rotated(&clock, &Kind::ALL));
    let radio = mixes.iter().find(|m| m.kind == Kind::ArtistRadio).unwrap();
    assert_eq!(
        radio.artist.as_ref().map(|a| a.id),
        Some(3),
        "Rex, played most this week"
    );
    let tomorrow = at("2026-12-11T12:00:00Z");
    let next = list(&db, 1, &tomorrow).await.unwrap();
    assert_ne!(next[0].kind, mixes[0].kind, "another mix featured tomorrow");
    run(
        &db,
        "INSERT INTO disabled_tracks (user_id, track_id) VALUES (1, 7);",
    )
    .await;
    // Three days, so that the day number is odd and even with each remainder modulo 3 seen.
    for day in [clock, tomorrow, at("2026-12-12T12:00:00Z")] {
        let emptied: Vec<Kind> = list(&db, 1, &day)
            .await
            .unwrap()
            .iter()
            .map(|m| m.kind)
            .collect();
        assert_eq!(
            emptied,
            rotated(&day, &[Kind::ArtistRadio, Kind::Unplayed]),
            "the only 5-star track disabled: the other mixes keep their places"
        );
    }
}

/// `Kind::ALL` rotated by the day of `clock`, without the mixes not in `kinds`.
fn rotated(clock: &Clock, kinds: &[Kind]) -> Vec<Kind> {
    let mut all = Kind::ALL;
    all.rotate_left(usize::try_from(clock.day_number().unwrap()).unwrap() % Kind::ALL.len());
    all.into_iter().filter(|k| kinds.contains(k)).collect()
}

#[tokio::test]
async fn a_mix_refuses_a_wrong_seed() {
    let (_dir, db) = library().await;
    let clock = at("2026-12-10T12:00:00Z");
    let seeded = tracks(&db, 1, &clock, Kind::FiveStars, Some(1)).await;
    assert!(matches!(seeded, Err(Error::Invalid(_))));
    let unknown = tracks(&db, 1, &clock, Kind::ArtistRadio, Some(99)).await;
    assert!(matches!(unknown, Err(Error::NotFound)));
    let no_plays = tracks(&db, 1, &clock, Kind::ArtistRadio, None).await;
    assert!(
        matches!(no_plays, Err(Error::NotFound)),
        "no seed without plays"
    );
}
