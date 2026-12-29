//! Unavailable positions belong to the owner, even when the playlist is shared.
mod common;

use common::{TestApp, http::send_json as send, library::load};
use melodico_core::playlists::{self, Edit};
use reqwest::Method;
use serde_json::json;

#[tokio::test]
async fn each_missing_position_keeps_its_identity_across_a_move_and_purge() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (owner, anna) = app.user("anna", "user").await;
    let (_, bruno) = app.user("bruno", "admin").await;
    let id = playlists::create(&app.db, owner, "Road", "").await.unwrap();
    playlists::add(&app.db, owner, id, &[3, 2, 3], None)
        .await
        .unwrap();
    let path = format!("/api/playlists/{id}");
    let missing = format!("{path}/unavailable");
    let hidden = send(&app, &bruno, Method::GET, &missing, None).await;
    assert_eq!(hidden.0, 404);
    assert_eq!(
        hidden,
        send(
            &app,
            &bruno,
            Method::GET,
            "/api/playlists/99999/unavailable",
            None
        )
        .await
    );
    for shared in [true, false] {
        let changes = Edit {
            shared: Some(shared),
            ..Edit::default()
        };
        playlists::update(&app.db, owner, id, &changes)
            .await
            .unwrap();
        let other = send(&app, &bruno, Method::GET, &path, None).await;
        assert_eq!(other.0, if shared { 200 } else { 404 });
        assert!(other.1.get("unavailable_count").is_none());
        assert_eq!(
            send(&app, &bruno, Method::GET, &missing, None).await.0,
            if shared { 403 } else { 404 }
        );
    }
    sqlx::query("UPDATE tracks SET missing_since=100 WHERE id=3")
        .execute(app.db.write())
        .await
        .unwrap();
    let (status, before) = send(&app, &anna, Method::GET, &missing, None).await;
    assert_eq!(status, 200);
    assert_eq!(before.as_array().unwrap().len(), 2);
    assert_ne!(before[0]["entry_id"], before[1]["entry_id"]);
    assert_eq!(before[1]["position"], 2);
    assert_eq!(before[1]["unavailable"]["title"], "Sinnerman");
    assert_eq!(before[1]["unavailable"]["removed"], false);
    assert_eq!(before[1]["track_id"], 3);
    assert!(before[1]["track"].is_null());
    playlists::move_to(&app.db, owner, id, 2, 0).await.unwrap();
    sqlx::query("DELETE FROM tracks WHERE id=3")
        .execute(app.db.write())
        .await
        .unwrap();
    let query = format!("{missing}?offset=1&limit=1");
    let (status, after) = send(&app, &anna, Method::GET, &query, None).await;
    assert_eq!(status, 200);
    assert_eq!(after.as_array().unwrap().len(), 1);
    assert_eq!(after[0]["entry_id"], before[0]["entry_id"]);
    assert_eq!(after[0]["position"], 1);
    assert_eq!(after[0]["unavailable"]["removed"], true);
    assert_eq!(after[0]["unavailable"]["title"], "Sinnerman");
    assert_eq!(
        after[0]["unavailable"]["artist"],
        before[0]["unavailable"]["artist"]
    );
    assert_eq!(
        send(&app, &anna, Method::GET, &path, None).await.1["tracks"][1],
        after[0]
    );
    for params in ["limit=501", "limit=0", "offset=-1"] {
        assert_eq!(
            send(
                &app,
                &anna,
                Method::GET,
                &format!("{missing}?{params}"),
                None
            )
            .await
            .0,
            422
        );
    }
    sqlx::query("INSERT INTO playlist_tracks(playlist_id,position,track_id) VALUES (?,3,2323)")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let (_, all) = send(&app, &anna, Method::GET, &missing, None).await;
    assert_eq!(
        all[2]["unavailable"],
        json!({"removed":true,"title":null,"artist":null})
    );
    app.stop().await;
}

#[tokio::test]
async fn one_small_summary_counts_ten_thousand_positions_after_each_change() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let (owner, anna) = app.user("anna", "user").await;
    let id = playlists::create(&app.db, owner, "Road", "").await.unwrap();
    sqlx::query(
        "WITH RECURSIVE n(i) AS (VALUES(0) UNION ALL SELECT i+1 FROM n WHERE i<9999)
         INSERT INTO playlist_tracks(playlist_id,position,track_id) SELECT ?,i,1+i%2 FROM n",
    )
    .bind(id)
    .execute(app.db.write())
    .await
    .unwrap();
    for (change, expected) in [
        ("UPDATE tracks SET missing_since=NULL WHERE id=1", 0),
        ("UPDATE tracks SET missing_since=100 WHERE id=1", 5000),
        ("UPDATE tracks SET missing_since=NULL WHERE id=1", 0),
        ("DELETE FROM tracks WHERE id=1", 5000),
        ("UPDATE tracks SET missing_since=100 WHERE id=2", 10000),
    ] {
        sqlx::query(change).execute(app.db.write()).await.unwrap();
        let start = std::time::Instant::now();
        let (status, list) = send(&app, &anna, Method::GET, "/api/playlists", None).await;
        let bytes = serde_json::to_vec(&list).unwrap().len();
        println!(
            "unavailable={expected} bytes={bytes} elapsed={:?}",
            start.elapsed()
        );
        assert_eq!(status, 200);
        assert_eq!(list[0]["track_count"], 10000);
        assert_eq!(list[0]["unavailable_count"], expected);
        assert!(list[0].get("tracks").is_none());
        assert!(bytes < 1024);
    }
    app.stop().await;
}
