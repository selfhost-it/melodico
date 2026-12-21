use super::*;
use crate::db::testing::{LIBRARY, temp_db};

const NOW: i64 = 1_000_000;

async fn library() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    for sql in [
        LIBRARY,
        "INSERT INTO users (id, username, display_name) VALUES (1, 'anna', 'Anna')",
        "UPDATE tracks SET duration_ms = 300000",
    ] {
        sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
    }
    (dir, db)
}

fn play(played_at: i64, listened_ms: i64) -> Play<'static> {
    Play {
        user: 1,
        track: 1,
        played_at,
        listened_ms,
        source: Source::Web,
        client: Some("melodico web"),
    }
}

/// The plays of track 1 for user 1, and its `play_stats`: count and last play.
async fn counts(db: &Db) -> (i64, Option<(i64, i64)>) {
    let plays: i64 =
        sqlx::query_scalar("SELECT count(*) FROM plays WHERE user_id = 1 AND track_id = 1")
            .fetch_one(db.read())
            .await
            .unwrap();
    let stats = sqlx::query_as(
        "SELECT play_count, last_played_at FROM play_stats WHERE user_id = 1 AND track_id = 1",
    )
    .fetch_optional(db.read())
    .await
    .unwrap();
    (plays, stats)
}

#[tokio::test]
async fn a_play_counts_once_and_play_stats_follow() {
    let (_dir, db) = library().await;
    assert!(record(&db, &play(NOW - 200, 150_000), NOW).await.unwrap());
    assert!(record(&db, &play(NOW - 100, 240_000), NOW).await.unwrap());
    // The same play sent again, as a client does when the answer was lost.
    assert!(!record(&db, &play(NOW - 100, 240_000), NOW).await.unwrap());
    assert_eq!(counts(&db).await, (2, Some((2, NOW - 100))));
}

#[tokio::test]
async fn the_same_play_again_keeps_the_longer_listening() {
    let (_dir, db) = library().await;
    let listened = || async {
        sqlx::query_scalar::<_, i64>("SELECT listened_ms FROM plays WHERE played_at = ?")
            .bind(NOW - 300)
            .fetch_one(db.read())
            .await
            .unwrap()
    };
    assert!(record(&db, &play(NOW - 300, 150_000), NOW).await.unwrap());
    assert!(!record(&db, &play(NOW - 300, 290_000), NOW).await.unwrap());
    assert_eq!(listened().await, 290_000);
    // A late copy of the first send changes nothing.
    assert!(!record(&db, &play(NOW - 300, 150_000), NOW).await.unwrap());
    assert_eq!(listened().await, 290_000);
    assert_eq!(counts(&db).await, (1, Some((1, NOW - 300))));
}

#[tokio::test]
async fn an_invalid_play_is_refused_and_counts_nothing() {
    let (_dir, db) = library().await;
    sqlx::raw_sql("UPDATE tracks SET missing_since = 1 WHERE id = 2")
        .execute(db.write())
        .await
        .unwrap();
    let cases = [
        (play(NOW + CLOCK_SKEW + 1, 1000), "future"),
        (play(NOW, -1), "negative"),
        (play(NOW, 300_000 + LISTENED_MARGIN_MS + 1), "longer"),
    ];
    for (play, why) in cases {
        let refused = record(&db, &play, NOW).await;
        assert!(matches!(refused, Err(Error::Invalid(_))), "{why}");
    }
    for track in [2, 99] {
        let missing = Play {
            track,
            ..play(NOW, 1000)
        };
        assert!(matches!(
            record(&db, &missing, NOW).await,
            Err(Error::NotFound)
        ));
    }
    assert_eq!(counts(&db).await, (0, None));
}

#[tokio::test]
async fn the_limits_themselves_are_accepted() {
    let (_dir, db) = library().await;
    let edge = play(NOW + CLOCK_SKEW, 300_000 + LISTENED_MARGIN_MS);
    assert!(record(&db, &edge, NOW).await.unwrap());
    let subsonic = Play {
        source: Source::Subsonic,
        client: Some("Symfonium"),
        ..play(NOW - 10, 0)
    };
    assert!(record(&db, &subsonic, NOW).await.unwrap());
    assert_eq!(counts(&db).await, (2, Some((2, NOW + CLOCK_SKEW))));
}

#[tokio::test]
async fn a_track_of_unknown_duration_takes_any_listened_time() {
    let (_dir, db) = library().await;
    sqlx::raw_sql("UPDATE tracks SET duration_ms = 0 WHERE id = 1")
        .execute(db.write())
        .await
        .unwrap();
    assert!(record(&db, &play(NOW, 240_000), NOW).await.unwrap());
    assert_eq!(counts(&db).await, (1, Some((1, NOW))));
}

#[tokio::test]
async fn clearing_history_forgets_only_this_listeners_playlist_starts() {
    let (_dir, db) = library().await;
    sqlx::raw_sql(
        "INSERT INTO users (id, username, display_name) VALUES (2, 'leo', 'Leo');
         INSERT INTO playlists (id, owner_id, name, shared)
         VALUES (1, 1, 'Morning', 0), (2, 2, 'Evening', 1);
         INSERT INTO playlist_plays (user_id, playlist_id, played_at)
         VALUES (1, 1, 100), (1, 2, 200), (2, 2, 300);",
    )
    .execute(db.write())
    .await
    .unwrap();
    record(&db, &play(NOW, 150_000), NOW).await.unwrap();

    clear(&db, 1).await.unwrap();

    assert_eq!(counts(&db).await, (0, None));
    let remaining: Vec<(i64, i64, i64)> =
        sqlx::query_as("SELECT user_id, playlist_id, played_at FROM playlist_plays")
            .fetch_all(db.read())
            .await
            .unwrap();
    assert_eq!(remaining, [(2, 2, 300)]);
}
