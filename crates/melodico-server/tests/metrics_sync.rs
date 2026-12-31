//! Exercise last-choice wins, replay after lost reply, cancellation and app writes.
mod common;

use common::{TestApp, library};
use futures_util::FutureExt;
use melodico_core::metrics::metrics;
use melodico_core::queue::{self, NewQueue};

fn choice(client: i64, sequence: i64, track: i64, automatic: bool) -> NewQueue {
    NewQueue {
        track_ids: vec![track],
        current_index: 0,
        position_ms: 0,
        client_id: Some(client),
        sequence: Some(sequence),
        automatic,
    }
}

#[tokio::test]
async fn stale_saves_and_retries_are_ignored_and_dropped_writes_failed() {
    let app = TestApp::start().await;
    library::load(&app.db).await;
    let (id, client) = app.user("listener", "user").await;
    let (_, key) = app.app_key(&client).await;
    let db = &app.db;
    let first = choice(1, 1, 1, false);
    queue::save(db, id, &first, "private-page").await.unwrap();
    // The first reply was lost. Resend the same sequence, then change devices.
    queue::save(db, id, &first, "private-page").await.unwrap();
    for change in [
        choice(1, 2, 1, true),
        choice(2, 1, 2, false),
        choice(1, 3, 3, true),
    ] {
        queue::save(db, id, &change, "private-page").await.unwrap();
    }
    assert_eq!(queue::load(db, id).await.unwrap().tracks[0].id, 2);
    // Simulate the transport dropping the handler while the sole writer is busy.
    let lock = db.begin_write().await.unwrap();
    let pending = queue::save(db, id, &first, "private-page");
    assert!(pending.now_or_never().is_none());
    lock.rollback().await.unwrap();

    let save = format!("c=private-app&apiKey={key}&v=1.16.1&id=tr-3&current=tr-3");
    let reply = common::subsonic::call(&app, "savePlayQueue", &save).await;
    assert_eq!(reply["status"], "ok");
    assert_eq!(queue::load(db, id).await.unwrap().tracks[0].id, 3);
    let text = metrics().render(db);
    assert!(!text.contains("private-") && !text.contains(&key));
    for (operation, result, count) in [
        ("queue", "accepted", 2),
        ("queue", "ignored", 1),
        ("queue", "failed", 1),
        ("progress", "accepted", 1),
        ("progress", "ignored", 1),
        ("app", "accepted", 1),
    ] {
        let expected = format!(
            r#"melodico_music_sync_total{{operation="{operation}",result="{result}"}} {count}"#
        );
        assert!(
            text.lines().any(|line| line == expected),
            "missing {expected} in {text}"
        );
    }
    for (operation, count) in [("queue", 4), ("progress", 2), ("app", 1)] {
        let expected =
            format!(r#"melodico_music_sync_seconds_count{{operation="{operation}"}} {count}"#);
        assert!(
            text.lines().any(|line| line == expected),
            "missing {expected}"
        );
    }
}
