//! An isolated registry makes exact checkout counts reproducible.
use std::time::{Duration, Instant};

use melodico_core::{
    db::Db,
    metrics::{Sql, metrics},
};

fn sample(db: &Db, key: &str) -> f64 {
    metrics()
        .render(db)
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .unwrap_or("0")
        .trim()
        .parse()
        .unwrap()
}

#[tokio::test]
async fn one_checkout_for_a_slow_query_and_distinct_terminal_results() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    let count = r#"melodico_db_acquire_seconds_count{pool="read"} "#;
    let before = sample(&db, count);
    {
        let _operation = Sql::Search.operation();
        let mut reader = db.read().acquire().await.unwrap();
        let total: i64 = Sql::Search.query(sqlx::query_scalar(
            "WITH RECURSIVE seq(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<100000)
             SELECT sum(i) FROM seq").fetch_one(&mut *reader)).await.unwrap();
        assert_eq!(total, 5_000_050_000);
    }
    assert!((sample(&db, count) - before - 1.0).abs() < f64::EPSILON);
    let elapsed = sample(&db, r#"melodico_db_query_seconds_sum{operation="search"} "#);
    assert!(elapsed > 0.001);
    assert!(
        sample(
            &db,
            r#"melodico_db_operation_seconds_sum{operation="search"} "#
        ) >= elapsed
    );
    let mut reader = db.read().acquire().await.unwrap();
    assert!(
        Sql::Search
            .query(sqlx::query("SELECT * FROM private_example").execute(&mut *reader))
            .await
            .is_err()
    );
    let cancelled = Sql::Search.query(std::future::pending::<sqlx::Result<()>>());
    assert!(
        tokio::time::timeout(Duration::from_millis(1), cancelled)
            .await
            .is_err()
    );
    let text = metrics().render(&db);
    assert!(!text.contains("private_example"));
    for result in ["ok", "error", "cancelled"] {
        assert!(text.contains(&format!(
            r#"db_queries_total{{operation="search",result="{result}"}} 1"#
        )));
    }
    drop(reader);
    // Compare the same synthetic warm query with and without both timers.
    // Report timings without a CI threshold sensitive to CPU scheduling.
    let mut times = [Duration::ZERO; 2];
    let pool = db.pools()[0].1;
    for _ in 0..256 {
        let started = Instant::now();
        sqlx::query("SELECT 1").fetch_one(pool).await.unwrap();
        times[0] += started.elapsed();
        let started = Instant::now();
        Sql::Search
            .query(sqlx::query("SELECT 1").fetch_one(&mut *db.read().acquire().await.unwrap()))
            .await
            .unwrap();
        times[1] += started.elapsed();
    }
    eprintln!("256 SELECT 1, raw and timed {times:?}, recursive query {elapsed:.6}s");
}
