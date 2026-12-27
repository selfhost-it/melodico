//! The smart playlists over HTTP: rules checked when saved, computed when the playlist
//! opens, a page at a time, and the preview while they are edited.

mod common;

use common::TestApp;
use common::http::send_json as send;
use common::library::{load, rate};
use reqwest::Method as M;
use serde_json::{Value, json};

/// Rules matching all of `rules`, by title.
fn smart(rules: Value) -> Value {
    let mut smart = json!({ "v": 1, "match": "all", "order": "title" });
    smart["rules"] = rules;
    smart
}

/// The track ids of a page.
fn ids(page: &Value) -> Vec<i64> {
    let entries = page["tracks"].as_array().unwrap();
    entries
        .iter()
        .map(|e| e["track_id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn a_smart_playlist_is_saved_with_valid_rules_and_computed_when_it_opens() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna_id, anna) = app.user("anna", "user").await;
    let old = smart(json!([
        { "field": "genre", "op": "is", "value": 1 },
        { "field": "year", "op": "eq", "value": 1800 }
    ]));
    let body = json!({ "name": "Old", "smart": old });
    let (status, refused) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (422, &json!("invalid_rules"))
    );
    let problem = json!([{ "rule": 1, "message": "a year goes from 1950 to this year" }]);
    assert_eq!(refused["error"]["details"], problem);

    let jazz = smart(json!([{ "field": "genre", "op": "is", "value": 1 }]));
    let body = json!({ "name": "Jazz", "smart": jazz });
    let (status, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!((status, &page["kind"]), (201, &json!("smart")));
    assert_eq!(page["smart"]["rules"], jazz["rules"]);
    assert_eq!(
        ids(&page),
        [2, 3, 1],
        "by title; the missing track is left out"
    );
    assert_eq!(
        (&page["track_count"], &page["duration_ms"]),
        (&json!(3), &json!(1_500_000))
    );
    let (_, list) = send(&app, &anna, M::GET, "/api/playlists", None).await;
    let listed = (&list[0]["track_count"], &list[0]["duration_ms"]);
    assert_eq!(
        listed,
        (&json!(3), &json!(1_500_000)),
        "the list counts them too"
    );

    let id = page["id"].as_i64().unwrap();
    let path = format!("/api/playlists/{id}");
    let (_, window) = send(
        &app,
        &anna,
        M::GET,
        &format!("{path}?offset=1&limit=1"),
        None,
    )
    .await;
    assert_eq!(
        (ids(&window), &window["tracks"][0]["position"]),
        (vec![3], &json!(1))
    );
    assert_eq!(window["track_count"], 3);
    let (status, _) = send(&app, &anna, M::GET, &format!("{path}?limit=501"), None).await;
    assert_eq!(status, 422);

    rate(&app.db, anna_id, "track", 1, 5).await;
    let top = smart(json!([{ "field": "rating", "op": "gte", "value": 4 }]));
    let (status, _) = send(&app, &anna, M::PATCH, &path, Some(json!({ "smart": top }))).await;
    assert_eq!(status, 204);
    assert_eq!(ids(&send(&app, &anna, M::GET, &path, None).await.1), [1]);
    let (status, body) = send(&app, &anna, M::PATCH, &path, Some(json!({ "smart": old }))).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (422, &json!("invalid_rules"))
    );

    let body = json!({ "name": "Manual" });
    let (_, manual) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!(manual["smart"], Value::Null);
    let path = format!("/api/playlists/{}", manual["id"]);
    let (status, body) = send(&app, &anna, M::PATCH, &path, Some(json!({ "smart": jazz }))).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (422, &json!("invalid_request"))
    );
    app.stop().await;
}

#[tokio::test]
async fn a_random_draw_takes_any_track_of_the_playlist_that_plays() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, anna) = app.user("anna", "user").await;
    let (bruno_id, bruno) = app.user("bruno", "listener").await;
    let body = json!({ "name": "All", "smart": smart(json!([])) });
    let (_, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!(ids(&page), [2, 3, 1]);
    let path = format!("/api/playlists/{}", page["id"]);
    let shared = Some(json!({ "shared": true }));
    send(&app, &anna, M::PATCH, &path, shared).await;
    sqlx::query("INSERT INTO disabled_tracks (user_id, track_id) VALUES (?, 2)")
        .bind(bruno_id)
        .execute(app.db.write())
        .await
        .unwrap();
    let draw = format!("{path}?random=true&limit=1");
    for (client, expected) in [(&anna, vec![1, 2, 3]), (&bruno, vec![1, 3])] {
        let mut seen = Vec::new();
        // One draw in 3 gives each track: 60 draws miss one less than once in a billion runs.
        for _ in 0..60 {
            let (status, page) = send(&app, client, M::GET, &draw, None).await;
            assert_eq!((status, &page["track_count"]), (200, &json!(3)));
            assert_eq!(page["tracks"][0]["position"], 0);
            seen.extend(ids(&page));
        }
        assert_eq!(seen.len(), 60, "one track each");
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, expected);
    }
    app.stop().await;
}

#[tokio::test]
async fn the_preview_counts_the_tracks_of_each_rule_and_suggests_a_name() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna_id, anna) = app.user("anna", "user").await;
    rate(&app.db, anna_id, "track", 3, 4).await;
    let rules = smart(json!([
        { "field": "genre", "op": "is", "value": 1 },
        { "field": "rating", "op": "gte", "value": 4 }
    ]));
    let (status, preview) = send(&app, &anna, M::POST, "/api/smart/preview", Some(rules)).await;
    assert_eq!(status, 200);
    let counts = (&preview["total"], &preview["matched"], &preview["hits"]);
    assert_eq!(counts, (&json!(1), &json!(1), &json!([3, 1])));
    assert_eq!(preview["duration_ms"], 600_000);
    assert_eq!(preview["tracks"][0]["title"], "Sinnerman");
    let name = json!({ "it": "Jazz da 4 stelle", "en": "Jazz, 4 stars and up" });
    assert_eq!(preview["name"], name);

    let jazz = smart(json!([{ "field": "genre", "op": "is", "value": 1 }]));
    let path = "/api/smart/preview?offset=1&limit=1";
    let (_, window) = send(&app, &anna, M::POST, path, Some(jazz.clone())).await;
    let titles: Vec<&Value> = window["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["id"])
        .collect();
    assert_eq!(
        (titles, &window["total"]),
        (vec![&json!(3)], &json!(3)),
        "the second by title"
    );
    let path = "/api/smart/preview?limit=501";
    let (status, _) = send(&app, &anna, M::POST, path, Some(jazz.clone())).await;
    assert_eq!(status, 422);

    let mut shuffled = smart(json!([]));
    shuffled["order"] = json!("random");
    let body = json!({ "name": "Shuffled", "smart": shuffled });
    let (_, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    let path = format!("/api/smart/preview?playlist={}", page["id"]);
    let (_, preview) = send(&app, &anna, M::POST, &path, Some(shuffled)).await;
    let shown: Vec<i64> = preview["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_i64().unwrap())
        .collect();
    assert_eq!(shown, ids(&page), "the order a caso of the playlist today");

    let unknown = smart(json!([{ "field": "mood", "op": "is", "value": "calm" }]));
    let (status, body) = send(&app, &anna, M::POST, "/api/smart/preview", Some(unknown)).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (422, &json!("invalid_rules"))
    );
    assert_eq!(body["error"]["details"][0]["message"], "unknown field");
    app.stop().await;
}

#[tokio::test]
async fn multi_value_rules_union_credits_then_apply_the_owners_rating() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (anna_id, anna) = app.user("anna", "user").await;
    let (_, bruno) = app.user("bruno", "listener").await;
    for (id, rating) in [(1, 5), (2, 3), (3, 4)] {
        rate(&app.db, anna_id, "track", id, rating).await;
    }
    let rules = smart(json!([
        {"field":"artist","op":"is","value":[2,1]},
        {"field":"rating","op":"gte","value":4}
    ]));
    let path = "/api/smart/preview";
    let (status, preview) = send(&app, &anna, M::POST, path, Some(rules.clone())).await;
    assert_eq!(status, 200);
    assert_eq!(preview["hits"], json!([3, 2]));
    assert_eq!(preview["total"], 2);
    assert_eq!(
        preview["name"]["it"],
        "Nina Simone o Miles Davis da 4 stelle"
    );
    assert_eq!(
        preview["name"]["en"],
        "Nina Simone or Miles Davis, 4 stars and up"
    );

    let body = json!({"name":"Best","smart":rules});
    let (_, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!(ids(&page), [3, 1]);
    assert_eq!(page["smart"]["rules"], rules["rules"]);
    assert_eq!(page["rule_artists"].as_array().unwrap().len(), 2);
    let path = format!("/api/playlists/{}", page["id"]);
    send(&app, &anna, M::PATCH, &path, Some(json!({"shared":true}))).await;
    assert_eq!(
        ids(&send(&app, &bruno, M::GET, &path, None).await.1),
        [3, 1]
    );
    let (status, copy) = send(&app, &anna, M::POST, &format!("{path}/copy"), None).await;
    assert_eq!(status, 201);
    assert_eq!(ids(&copy), [3, 1]);
    app.stop().await;
}

#[tokio::test]
async fn multi_value_counts_each_track_once_and_excludes_any_match() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, anna) = app.user("anna", "user").await;
    let path = "/api/smart/preview";
    let rules = smart(json!([
        {"field":"genre","op":"is","value":[2,1]},
        {"field":"artist","op":"not","value":[2,3]}
    ]));
    let (status, preview) = send(&app, &anna, M::POST, path, Some(rules)).await;
    assert_eq!(status, 200);
    assert_eq!(preview["name"]["it"], "Soul o Jazz · smart");
    assert_eq!(preview["hits"], json!([3, 1]));
    assert_eq!(preview["total"], 1);
    assert_eq!(preview["tracks"][0]["id"], 2);

    let rules = smart(json!([
        {"field":"artist","op":"is","value":[3,1,2]},
        {"field":"genre","op":"not","value":[2,99]}
    ]));
    let (_, preview) = send(&app, &anna, M::POST, path, Some(rules)).await;
    assert_eq!(preview["hits"], json!([3, 2]));
    assert_eq!(preview["name"]["en"], "John Coltrane and 2 more · smart");
    assert_eq!(preview["name"]["it"], "John Coltrane e altri 2 · smart");
    let single = smart(json!([{"field":"genre","op":"is","value":[1]}]));
    let body = json!({"name":"Jazz","smart":single});
    let (_, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!(page["smart"]["rules"][0]["value"], 1);
    app.stop().await;
}

#[tokio::test]
async fn multi_value_choices_include_guests_and_track_only_artists() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, anna) = app.user("anna", "user").await;
    sqlx::query("UPDATE artists SET album_count = 0 WHERE id = 2")
        .execute(app.db.write())
        .await
        .unwrap();
    let (status, choices) = send(&app, &anna, M::GET, "/api/smart/artists", None).await;
    assert_eq!(status, 200);
    assert_eq!(
        choices,
        json!([
            {"id":3,"name":"John Coltrane"},
            {"id":1,"name":"Miles Davis"},
            {"id":2,"name":"Nina Simone"}
        ])
    );
    app.stop().await;
}

#[tokio::test]
async fn multi_value_unreadable_rules_do_not_hide_other_playlists() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, anna) = app.user("anna", "user").await;
    let path = "/api/playlists";
    for name in ["Good", "Invalid", "Unknown"] {
        let body = json!({"name":name,"smart":smart(json!([]))});
        let (status, _) = send(&app, &anna, M::POST, path, Some(body)).await;
        assert_eq!(status, 201);
    }
    sqlx::query("UPDATE playlists SET rules = CASE name WHEN 'Invalid' THEN '{}' ELSE json_set(rules, '$.v', 2) END WHERE name <> 'Good'")
        .execute(app.db.write()).await.unwrap();
    let (status, list) = send(&app, &anna, M::GET, path, None).await;
    assert_eq!(status, 200);
    let rows = list.as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for row in rows {
        if row["name"] == "Good" {
            assert_eq!(row["track_count"], 3);
        } else {
            assert_eq!(row["track_count"], 0);
            assert_eq!(row["duration_ms"], 0);
        }
    }
    app.stop().await;
}

#[tokio::test]
async fn multi_value_duplicate_ids_keep_the_first_occurrence_in_preview_and_storage() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (_, anna) = app.user("anna", "user").await;
    let preview = "/api/smart/preview";
    let rules = smart(json!([{"field":"genre","op":"is","value":[1,1]}]));
    let (status, shown) = send(&app, &anna, M::POST, preview, Some(rules.clone())).await;
    assert_eq!(status, 200);
    assert_eq!(shown["name"]["it"], "Jazz · smart");
    assert_eq!(shown["hits"], json!([3]));
    let body = json!({"name":"Jazz","smart":rules});
    let (status, page) = send(&app, &anna, M::POST, "/api/playlists", Some(body)).await;
    assert_eq!(status, 201);
    assert_eq!(page["smart"]["rules"][0]["value"], 1);

    let path = format!("/api/playlists/{}", page["id"]);
    let rules = smart(json!([{"field":"artist","op":"is","value":[2,1,2]}]));
    let (_, shown) = send(&app, &anna, M::POST, preview, Some(rules.clone())).await;
    assert_eq!(shown["name"]["en"], "Nina Simone or Miles Davis · smart");
    let edit = json!({"smart":rules});
    let (status, _) = send(&app, &anna, M::PATCH, &path, Some(edit)).await;
    assert_eq!(status, 204);
    let (_, page) = send(&app, &anna, M::GET, &path, None).await;
    assert_eq!(page["smart"]["rules"][0]["value"], json!([2, 1]));
    app.stop().await;
}
