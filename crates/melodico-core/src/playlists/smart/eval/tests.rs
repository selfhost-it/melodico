use jiff::civil::date;
use serde_json::{Value, json};

use super::*;
use crate::db::testing::temp_db;
use crate::playlists::smart::Definition;

/// Unix seconds of "now" in these tests.
const NOW: i64 = 1_000_000_000;

/// Two albums of five tracks for Anna (1), the owner: a sixth she disabled, a seventh missing.
/// Bruno (2) has data of his own. Durations: 2, 5, 10, 4 and 15 minutes.
const LIBRARY: &str = r"
INSERT INTO users (id, username, display_name) VALUES (1, 'anna', 'Anna'), (2, 'bruno', 'Bruno');
INSERT INTO folders (id, path, parent_id, name, mtime) VALUES
    (1, 'A', NULL, 'A', 0), (2, 'A/X', 1, 'X', 0), (3, 'A/Y', 1, 'Y', 0);
INSERT INTO artists (id, name, sort_name, name_norm) VALUES
    (1, 'Alpha', 'alpha', 'alpha'), (2, 'Beta', 'beta', 'beta'), (3, 'Guest', 'guest', 'guest');
INSERT INTO genres (id, name, name_norm) VALUES (1, 'Jazz', 'jazz'), (2, 'Rock', 'rock');
INSERT INTO albums (id, folder_id, title, sort_title, album_artist_id, year, genre_primary_id) VALUES
    (1, 2, 'Xenon', 'xenon', 1, 1990, 1), (2, 3, 'Yonder', 'yonder', 2, 2020, 2);
INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint, track_no,
                    title, sort_title, duration_ms, year, codec, container, is_lossless, is_hires,
                    added_at, missing_since) VALUES
    (1, 1, 2, 'A/X/1', 1, 0, 'f1', 1, 'One', 'one', 120000, NULL, 'flac', 'flac', 1, 1, 999913600, NULL),
    (2, 1, 2, 'A/X/2', 1, 0, 'f2', 2, 'Two', 'two', 300000, 1995, 'flac', 'flac', 1, 0, 996544000, NULL),
    (3, 1, 2, 'A/X/3', 1, 0, 'f3', 3, 'Three', 'three', 600000, NULL, 'mp3', 'mp3', 0, 0, 965440000, NULL),
    (4, 2, 3, 'A/Y/1', 1, 0, 'f4', 1, 'Four', 'four', 240000, NULL, 'flac', 'flac', 1, 0, 999136000, NULL),
    (5, 2, 3, 'A/Y/2', 1, 0, 'f5', 2, 'Five', 'five', 900000, 2021, 'mp3', 'mp3', 0, 0, 982720000, NULL),
    (6, 2, 3, 'A/Y/3', 1, 0, 'f6', 3, 'Six', 'six', 60000, NULL, 'mp3', 'mp3', 0, 0, 999568000, NULL),
    (7, 2, 3, 'A/Y/4', 1, 0, 'f7', 4, 'Seven', 'seven', 60000, NULL, 'mp3', 'mp3', 0, 0, 0, 5);
INSERT INTO track_artists (track_id, artist_id, role, position) VALUES
    (1, 1, 'primary', 0), (1, 3, 'featured', 1), (2, 1, 'primary', 0), (3, 1, 'primary', 0),
    (4, 2, 'primary', 0), (5, 2, 'primary', 0), (5, 3, 'featured', 1), (6, 2, 'primary', 0),
    (7, 2, 'primary', 0);
INSERT INTO track_genres (track_id, genre_id, position) VALUES
    (1, 1, 0), (1, 2, 1), (2, 1, 0), (3, 1, 0), (4, 2, 0), (5, 2, 0), (6, 2, 0), (7, 2, 0);
INSERT INTO ratings (user_id, kind, ref_id, rating) VALUES
    (1, 'track', 1, 5), (1, 'track', 2, 3), (1, 'track', 4, 4), (2, 'track', 3, 5);
INSERT INTO favorites (user_id, kind, ref_id) VALUES (1, 'track', 2), (1, 'track', 5), (2, 'track', 3);
INSERT INTO disabled_tracks (user_id, track_id) VALUES (1, 6);
INSERT INTO plays (user_id, track_id, played_at, listened_ms, source) VALUES
    (1, 1, 999000000, 1000, 'web'), (1, 1, 999500000, 1000, 'web'), (1, 1, 999827200, 1000, 'web'),
    (1, 4, 991360000, 1000, 'web'), (1, 5, 998272000, 1000, 'web'), (2, 3, 999000000, 1000, 'web');
";

async fn library() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    (dir, db)
}

fn ctx(owner: i64) -> Context {
    Context {
        owner,
        now: NOW,
        seed: 42,
        hits: true,
    }
}

fn smart(matching: &str, rules: Value, order: &str, limit: Option<u32>) -> Checked {
    let mut def = json!({"v": 1, "match": matching, "order": order, "limit": limit});
    def["rules"] = rules;
    serde_json::from_value::<Definition>(def)
        .unwrap()
        .check_in(2026)
        .unwrap()
}

async fn ids(db: &Db, owner: i64, smart: &Checked) -> Vec<i64> {
    evaluate(db, ctx(owner), smart, 0, 100).await.unwrap().ids
}

/// The tracks of Anna that meet `rule`, by id.
async fn meet(db: &Db, rule: Value) -> Vec<i64> {
    let mut found = ids(db, 1, &smart("all", json!([rule]), "title", None)).await;
    found.sort_unstable();
    found
}

#[tokio::test]
async fn every_field_and_operator_selects_its_tracks() {
    let (_dir, db) = library().await;
    let r = |field: &str, op: &str, value: Value| json!({"field": field, "op": op, "value": value});
    let cases = [
        (r("rating", "gte", json!(4)), vec![1, 4]),
        (r("rating", "lte", json!(3)), vec![2, 3, 5]),
        (r("rating", "eq", json!(3)), vec![2]),
        (r("genre", "is", json!(1)), vec![1, 2, 3]),
        (r("genre", "is", json!(2)), vec![1, 4, 5]),
        (r("genre", "not", json!(1)), vec![4, 5]),
        (r("genre", "is", json!(99)), vec![]),
        (r("artist", "is", json!(3)), vec![1, 5]),
        (r("artist", "is", json!(1)), vec![1, 2, 3]),
        (r("artist", "not", json!(3)), vec![2, 3, 4]),
        (r("year", "gte", json!(1995)), vec![2, 4, 5]),
        (r("year", "lte", json!(1990)), vec![1, 3]),
        (r("year", "eq", json!(2020)), vec![4]),
        (r("plays", "gte", json!(2)), vec![1]),
        (r("plays", "lte", json!(1)), vec![2, 3, 4, 5]),
        (r("plays", "never", Value::Null), vec![2, 3]),
        (r("last_played", "within", json!(7)), vec![1]),
        (r("last_played", "within", json!(30)), vec![1, 5]),
        (r("last_played", "not_within", json!(30)), vec![2, 3, 4]),
        (r("added", "within", json!(30)), vec![1, 4]),
        (r("added", "before", json!(30)), vec![2, 3, 5]),
        (r("favorite", "is", json!(true)), vec![2, 5]),
        (r("favorite", "is", json!(false)), vec![1, 3, 4]),
        (r("quality", "is", json!("hires")), vec![1]),
        (r("quality", "is", json!("lossless")), vec![2, 4]),
        (r("quality", "is", json!("lossy")), vec![3, 5]),
        (r("quality", "not", json!("lossy")), vec![1, 2, 4]),
        (r("duration", "gt", json!(5)), vec![3, 5]),
        (r("duration", "lt", json!(5)), vec![1, 4]),
    ];
    for (rule, expected) in cases {
        assert_eq!(meet(&db, rule.clone()).await, expected, "{rule}");
    }
}

#[tokio::test]
async fn all_or_any_of_the_rules() {
    let (_dir, db) = library().await;
    let rules = json!([
        {"field": "rating", "op": "gte", "value": 3},
        {"field": "genre", "op": "is", "value": 1}
    ]);
    assert_eq!(
        ids(&db, 1, &smart("all", rules.clone(), "title", None)).await,
        [1, 2]
    );
    assert_eq!(
        ids(&db, 1, &smart("any", rules, "title", None)).await,
        [4, 1, 3, 2]
    );
}

#[tokio::test]
async fn without_rules_the_whole_library_but_missing_and_disabled_tracks() {
    let (_dir, db) = library().await;
    let all = smart("all", json!([]), "title", None);
    assert_eq!(ids(&db, 1, &all).await, [5, 4, 1, 3, 2]);
    assert_eq!(
        ids(&db, 2, &all).await,
        [5, 4, 1, 6, 3, 2],
        "Bruno did not disable Six"
    );
}

#[tokio::test]
async fn the_data_of_the_owner_count() {
    let (_dir, db) = library().await;
    let rated = smart(
        "all",
        json!([{"field": "rating", "op": "eq", "value": 5}]),
        "title",
        None,
    );
    assert_eq!(ids(&db, 1, &rated).await, [1]);
    assert_eq!(ids(&db, 2, &rated).await, [3]);
    let played = smart(
        "all",
        json!([{"field": "plays", "op": "gte", "value": 1}]),
        "title",
        None,
    );
    assert_eq!(ids(&db, 2, &played).await, [3]);
}

#[tokio::test]
async fn every_order() {
    let (_dir, db) = library().await;
    let cases = [
        ("rating", vec![1, 4, 2, 5, 3]),
        ("plays", vec![1, 4, 5, 2, 3]),
        ("longest", vec![5, 3, 2, 4, 1]),
        ("shortest", vec![1, 4, 2, 3, 5]),
        ("added", vec![1, 4, 2, 5, 3]),
        ("last_played", vec![1, 5, 4, 2, 3]),
        ("year", vec![5, 4, 2, 1, 3]),
        ("title", vec![5, 4, 1, 3, 2]),
        ("artist_album", vec![1, 2, 3, 4, 5]),
    ];
    for (order, expected) in cases {
        assert_eq!(
            ids(&db, 1, &smart("all", json!([]), order, None)).await,
            expected,
            "{order}"
        );
    }
}

#[tokio::test]
async fn the_random_order_stays_all_day_and_changes_with_the_day() {
    let (_dir, db) = library().await;
    let random = smart("all", json!([]), "random", None);
    let order = |seed: i64| {
        let (db, random) = (&db, &random);
        async move {
            let ctx = Context { seed, ..ctx(1) };
            evaluate(db, ctx, random, 0, 100).await.unwrap().ids
        }
    };
    let day = date(2026, 12, 8);
    assert_eq!(seed(7, day), seed(7, day), "the same all day");
    assert_ne!(seed(7, day), seed(7, day.tomorrow().unwrap()));
    assert_ne!(seed(7, day), seed(8, day), "each playlist has its own");
    assert_eq!(Context::today(1, 7).seed, Context::today(1, 7).seed);
    let today = order(seed(7, day)).await;
    assert_eq!(order(seed(7, day)).await, today);
    let mut sorted = today.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, [1, 2, 3, 4, 5]);
    let mut days = Vec::new();
    for n in 0..10 {
        days.push(order(seed(7, day.checked_add(jiff::Span::new().days(n)).unwrap())).await);
    }
    days.sort();
    days.dedup();
    assert!(
        days.len() > 3,
        "the order changes from day to day: {days:?}"
    );
}

#[tokio::test]
async fn the_limit_keeps_the_first_tracks() {
    let (_dir, db) = library().await;
    let top = smart("all", json!([]), "rating", Some(2));
    let out = evaluate(&db, ctx(1), &top, 0, 100).await.unwrap();
    assert_eq!((out.total, out.matched, out.duration_ms), (2, 5, 360_000));
    assert_eq!(out.ids, [1, 4]);
    assert_eq!(evaluate(&db, ctx(1), &top, 1, 5).await.unwrap().ids, [4]);
    assert_eq!(
        evaluate(&db, ctx(1), &top, 2, 5).await.unwrap().ids,
        Vec::<i64>::new()
    );
    let all = smart("all", json!([]), "rating", None);
    let out = evaluate(&db, ctx(1), &all, 2, 2).await.unwrap();
    assert_eq!(
        (out.total, out.duration_ms, out.ids),
        (5, 2_160_000, vec![2, 5])
    );
}

#[tokio::test]
async fn each_rule_counts_its_tracks() {
    let (_dir, db) = library().await;
    let rules = json!([
        {"field": "rating", "op": "gte", "value": 4},
        {"field": "genre", "op": "is", "value": 1},
        {"field": "year", "op": "eq", "value": 2020}
    ]);
    let all = smart("all", rules.clone(), "title", None);
    let all = evaluate(&db, ctx(1), &all, 0, 10).await.unwrap();
    assert_eq!((all.hits, all.matched, all.ids), (vec![2, 3, 1], 0, vec![]));
    let any = smart("any", rules, "title", None);
    let any = evaluate(&db, ctx(1), &any, 0, 10).await.unwrap();
    assert_eq!((any.matched, any.duration_ms), (4, 1_260_000));
    let only = Context {
        hits: false,
        ..ctx(1)
    };
    let rules = smart(
        "all",
        json!([{"field": "genre", "op": "not", "value": 1}]),
        "title",
        None,
    );
    let without = evaluate(&db, only, &rules, 0, 10).await.unwrap();
    let with = evaluate(&db, ctx(1), &rules, 0, 10).await.unwrap();
    assert_eq!((without.hits, with.hits), (vec![], vec![2]));
    assert_eq!(
        (without.matched, without.duration_ms),
        (with.matched, with.duration_ms)
    );
    let none = smart("all", json!([]), "title", None);
    let none = evaluate(&db, ctx(1), &none, 0, 0).await.unwrap();
    assert_eq!((none.matched, none.hits, none.ids), (5, vec![], vec![]));
}

#[tokio::test]
async fn malicious_values_never_reach_the_sql() {
    let (_dir, db) = library().await;
    let evil = "1); DROP TABLE tracks; --";
    let defs = [
        json!({"field": evil, "op": "is", "value": 1}),
        json!({"field": "genre", "op": evil, "value": 1}),
        json!({"field": "genre", "op": "is", "value": evil}),
        json!({"field": "quality", "op": "is", "value": evil}),
        json!({"field": "year", "op": "gte", "value": "1990 OR 1 = 1"}),
    ];
    for rule in defs {
        let def = json!({"v": 1, "match": "all", "rules": [rule], "order": "title"});
        let problems = serde_json::from_value::<Definition>(def)
            .unwrap()
            .check_in(2026);
        assert_eq!(problems.unwrap_err()[0].rule, Some(0), "{rule}");
    }
    let order = json!({"v": 1, "match": "all", "rules": [], "order": "t.id; DROP TABLE tracks"});
    assert!(serde_json::from_value::<Definition>(order).is_err());
    let matching = json!({"v": 1, "match": "OR 1=1", "rules": [], "order": "title"});
    assert!(serde_json::from_value::<Definition>(matching).is_err());
    let huge = json!([{"field": "genre", "op": "is", "value": i64::MAX}]);
    assert_eq!(
        ids(&db, 1, &smart("all", huge, "random", None)).await,
        Vec::<i64>::new()
    );
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM tracks")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(left, 7);
}

#[tokio::test]
async fn the_tracks_come_as_the_reader_sees_them_in_order() {
    let (_dir, db) = library().await;
    let found = tracks(&db, 2, &[3, 7, 1]).await.unwrap();
    let seen: Vec<(i64, Option<i64>, bool)> =
        found.iter().map(|t| (t.id, t.rating, t.favorite)).collect();
    assert_eq!(
        seen,
        [(3, Some(5), true), (1, None, false)],
        "the missing track is left out"
    );
}

#[tokio::test]
async fn rediscoveries_exclude_never_played_and_the_entire_recent_period_for_each_owner() {
    let (_dir, db) = library().await;
    let rediscoveries = |days: i64| {
        smart(
            "all",
            json!([
                {"field":"plays","op":"gte","value":1},
                {"field":"last_played","op":"not_within","value":days}
            ]),
            "rating",
            None,
        )
    };
    let week = rediscoveries(7);
    assert_eq!(ids(&db, 1, &rediscoveries(90)).await, [4]);
    assert_eq!(ids(&db, 2, &rediscoveries(90)).await, Vec::<i64>::new());
    assert_eq!(
        ids(&db, 1, &week).await,
        [4, 5],
        "including an unrated track"
    );
    assert_eq!(ids(&db, 2, &week).await, [3]);

    sqlx::query("INSERT INTO plays (user_id, track_id, played_at, listened_ms, source) VALUES (1, 2, ?, 1000, 'web')")
        .bind(NOW - 7 * 86_400)
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(
        ids(&db, 1, &week).await,
        [4, 5],
        "exactly seven days is still recent"
    );
    let later = Context {
        now: NOW + 1,
        ..ctx(1)
    };
    assert_eq!(
        evaluate(&db, later, &week, 0, 100).await.unwrap().ids,
        [4, 2, 5]
    );
}
