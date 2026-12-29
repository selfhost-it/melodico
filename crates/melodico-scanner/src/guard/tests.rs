use super::{Reason, Refusal, check};

#[test]
fn a_missing_or_empty_folder_stops_the_scan() {
    let missing = check(false, 0, 0, 10).unwrap();
    assert_eq!(missing.reason, Reason::Missing);
    assert_eq!(check(true, 0, 10, 10).unwrap().reason, Reason::Empty);
    // Even with an empty library.
    assert_eq!(check(true, 0, 0, 0).unwrap().reason, Reason::Empty);
}

#[test]
fn more_than_a_quarter_missing_stops_the_scan() {
    assert_eq!(check(true, 5, 1, 4), None);
    assert_eq!(check(true, 5, 25, 100), None);
    assert_eq!(
        check(true, 5, 26, 100),
        Some(Refusal {
            reason: Reason::TooManyMissing,
            missing: 26,
            known: 100
        })
    );
    assert_eq!(check(true, 5, 0, 0), None);
}

#[test]
fn the_event_data_is_json_in_snake_case() {
    let data = serde_json::to_value(check(true, 3, 2, 4).unwrap()).unwrap();
    assert_eq!(
        data,
        serde_json::json!({ "reason": "too_many_missing", "missing": 2, "known": 4 })
    );
}

#[test]
fn a_refusal_reads_as_words() {
    let empty = check(true, 0, 83, 83).unwrap();
    assert_eq!(
        empty.to_string(),
        "the folder has no audio file; 83 of 83 tracks missing"
    );
    let many = check(true, 5, 26, 100).unwrap();
    assert_eq!(
        many.to_string(),
        "more than a quarter of the tracks would go missing; 26 of 100 tracks missing"
    );
}

#[tokio::test]
async fn a_shorter_period_during_the_walk_prevents_marking() {
    use crate::scan::{ScanError, scan_approved};
    use crate::scope::Scope;
    use melodico_core::db::testing::temp_db;
    use melodico_core::events::Events;
    use synthlib::format::{Tone, by_name, encode};

    let (_data, db) = temp_db().await;
    let events = Events::default();
    let music = tempfile::tempdir().unwrap();
    let track = music.path().join("one.flac");
    encode(
        by_name("flac-16-44").unwrap(),
        Tone {
            frequency: 400,
            seconds: 1,
        },
        &track,
    )
    .unwrap();
    assert_eq!(
        crate::scan(&db, &events, music.path()).await.unwrap().added,
        1
    );
    std::fs::remove_file(track).unwrap();
    let expected = check(true, 0, 1, 1).unwrap();
    sqlx::query("INSERT INTO settings (key, value) VALUES ('scan.missing_days', '0')")
        .execute(db.write())
        .await
        .unwrap();
    let result = scan_approved(
        &db,
        &events,
        music.path(),
        &Scope::Full,
        None,
        &(),
        Some((expected, 365)),
    )
    .await;
    assert!(matches!(result, Err(ScanError::Refused(r)) if r == expected));
    let present: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM tracks WHERE missing_since IS NULL")
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(present, 1);
}
