//! The per-user tables, migration `0004_user_data`.

use sqlx::SqlitePool;

use super::library::assert_indexed;
use crate::db::testing::{LIBRARY, USER_DATA, temp_db};

/// The rows where `play_stats` and the counts of `plays` differ, both ways.
async fn mismatches(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar(
        "WITH counted AS (SELECT user_id, track_id, COUNT(*) AS n, MAX(played_at) AS last
                          FROM plays GROUP BY user_id, track_id),
              stats AS (SELECT user_id, track_id, play_count, last_played_at FROM play_stats)
         SELECT (SELECT COUNT(*) FROM (SELECT * FROM counted EXCEPT SELECT * FROM stats))
              + (SELECT COUNT(*) FROM (SELECT * FROM stats EXCEPT SELECT * FROM counted))",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn run(pool: &SqlitePool, sql: &'static str) {
    sqlx::query(sql).execute(pool).await.unwrap();
}

async fn count(pool: &SqlitePool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

async fn with_user_data() -> (tempfile::TempDir, crate::db::Db) {
    let (dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::raw_sql(USER_DATA).execute(db.write()).await.unwrap();
    (dir, db)
}

#[tokio::test]
async fn plays_and_play_stats_agree() {
    let (_dir, db) = with_user_data().await;
    let stats = "SELECT play_count * 1000 + last_played_at FROM play_stats
                 WHERE user_id = 1 AND track_id = 1";
    assert_eq!(mismatches(db.read()).await, 0);
    assert_eq!(
        count(db.read(), stats).await,
        3300,
        "3 plays, the last at 300"
    );
    run(db.write(), "DELETE FROM plays WHERE played_at = 300").await;
    assert_eq!(count(db.read(), stats).await, 2200);
    run(db.write(), "DELETE FROM plays WHERE track_id = 2").await;
    run(db.write(), "DELETE FROM plays WHERE user_id = 2").await;
    assert_eq!(count(db.read(), "SELECT COUNT(*) FROM play_stats").await, 1);
    assert_eq!(mismatches(db.read()).await, 0);
    run(db.write(), "DELETE FROM tracks WHERE id = 1").await;
    assert_eq!(
        count(db.read(), "SELECT COUNT(*) FROM plays").await
            + count(db.read(), "SELECT COUNT(*) FROM play_stats").await,
        0
    );
}

#[tokio::test]
async fn a_deleted_user_takes_their_data() {
    let (_dir, db) = with_user_data().await;
    let rows = "SELECT (SELECT COUNT(*) FROM ratings WHERE user_id = 1)
                     + (SELECT COUNT(*) FROM favorites WHERE user_id = 1)
                     + (SELECT COUNT(*) FROM disabled_tracks WHERE user_id = 1)
                     + (SELECT COUNT(*) FROM plays WHERE user_id = 1)
                     + (SELECT COUNT(*) FROM play_stats WHERE user_id = 1)";
    assert_eq!(count(db.read(), rows).await, 12);
    run(db.write(), "DELETE FROM users WHERE id = 1").await;
    assert_eq!(count(db.read(), rows).await, 0);
    let others = "SELECT COUNT(*) FROM ratings WHERE user_id = 2";
    assert_eq!(count(db.read(), others).await, 1);
    assert_eq!(mismatches(db.read()).await, 0);
}

#[tokio::test]
async fn a_deleted_library_item_takes_its_user_data() {
    let (_dir, db) = with_user_data().await;
    run(db.write(), "DELETE FROM tracks WHERE id = 2").await;
    assert_eq!(
        count(db.read(), "SELECT COUNT(*) FROM disabled_tracks").await,
        0
    );
    assert_eq!(
        count(
            db.read(),
            "SELECT COUNT(*) FROM favorites WHERE kind = 'track'"
        )
        .await,
        0
    );
    run(db.write(), "DELETE FROM tracks").await;
    run(db.write(), "DELETE FROM albums").await;
    run(db.write(), "DELETE FROM artists").await;
    let left = "SELECT (SELECT COUNT(*) FROM ratings) + (SELECT COUNT(*) FROM favorites)";
    assert_eq!(count(db.read(), left).await, 0);
}

#[tokio::test]
async fn the_user_tables_refuse_bad_values() {
    let (_dir, db) = with_user_data().await;
    for sql in [
        "INSERT INTO ratings (user_id, kind, ref_id, rating) VALUES (2, 'album', 1, 6)",
        "INSERT INTO ratings (user_id, kind, ref_id, rating) VALUES (2, 'album', 1, 0)",
        "INSERT INTO ratings (user_id, kind, ref_id, rating) VALUES (1, 'track', 1, 4)",
        "INSERT INTO favorites (user_id, kind, ref_id) VALUES (2, 'playlist', 1)",
        "INSERT INTO disabled_tracks (user_id, track_id) VALUES (2, 99)",
        "INSERT INTO plays (user_id, track_id, played_at, source) VALUES (2, 1, 500, 'radio')",
        "INSERT INTO plays (user_id, track_id, played_at, listened_ms, source)
         VALUES (2, 1, 500, -1, 'web')",
        "INSERT INTO plays (user_id, track_id, played_at, source) VALUES (99, 1, 500, 'web')",
    ] {
        let result = sqlx::query(sql).execute(db.write()).await;
        assert!(result.is_err(), "{sql} was accepted");
    }
}

#[tokio::test]
async fn the_queries_of_the_user_data_use_indexes() {
    let (_dir, db) = with_user_data().await;
    for sql in [
        "SELECT track_id FROM plays WHERE user_id = 1 ORDER BY played_at DESC LIMIT 50",
        "SELECT COUNT(*) FROM plays WHERE user_id = 1 AND played_at >= 200",
        "SELECT track_id, play_count FROM play_stats WHERE user_id = 1",
        "SELECT rating FROM ratings WHERE user_id = 1 AND kind = 'album' AND ref_id = 1",
        "SELECT user_id FROM ratings WHERE kind = 'track' AND ref_id = 1",
        "SELECT user_id FROM favorites WHERE kind = 'track' AND ref_id = 1",
        "SELECT track_id FROM disabled_tracks WHERE user_id = 1",
    ] {
        assert_indexed(db.read(), sql).await;
    }
}
