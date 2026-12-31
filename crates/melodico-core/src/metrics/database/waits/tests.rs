use std::time::Duration;

use super::*;

#[tokio::test]
async fn one_wait_per_request_and_distinct_refusals() {
    let (_dir, db) = crate::db::testing::temp_db().await;
    let registry = Metrics::new();
    let writer = db.write().acquire().await.unwrap();
    let request = || registry.acquisition("write", db.pools()[1].1.acquire());
    let mut second = std::pin::pin!(request());
    assert!(
        tokio::time::timeout(Duration::from_millis(20), &mut second)
            .await
            .is_err()
    );
    let reader = registry
        .acquisition("read", db.pools()[0].1.acquire())
        .await
        .unwrap();
    drop(reader);
    assert!(
        tokio::time::timeout(Duration::from_millis(1), request())
            .await
            .is_err()
    );
    drop(writer);
    drop(second.await.unwrap());
    let result: sqlx::Result<()> = registry
        .acquisition("write", async { Err(sqlx::Error::PoolTimedOut) })
        .await;
    assert!(result.is_err());
    db.close().await;
    assert!(matches!(request().await, Err(sqlx::Error::PoolClosed)));
    let exposition = registry.render(&db);
    for result in ["ok", "timeout", "closed", "cancelled"] {
        assert!(exposition.contains(&format!(
            r#"db_acquires_total{{pool="write",result="{result}"}} 1"#
        )));
    }
    assert!(exposition.contains(r#"db_acquires_total{pool="read",result="ok"} 1"#));
    assert!(exposition.contains(r#"db_contention_total{pool="write",reason="timeout"} 1"#));
    assert!(exposition.contains(r#"db_acquire_seconds_count{pool="write"} 4"#));
    let wait = exposition
        .lines()
        .find_map(|s| s.strip_prefix(r#"melodico_db_acquire_seconds_sum{pool="write"} "#))
        .unwrap();
    assert!(wait.parse::<f64>().unwrap() >= 0.02);
}
