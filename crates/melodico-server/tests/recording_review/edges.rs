use super::{URL, apply, decide, read, review, scan_music, send, send_json, setup};
use melodico_core::settings::{
    self,
    storage::{Category, Destination},
};
use melodico_scanner::sync::issues::recordings;
use reqwest::Method;
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt};

#[tokio::test]
async fn reject_a_replacement_while_waiting_for_the_sqlite_writer() {
    let (app, admin) = setup().await;
    let before = read(&app).await;
    let root = app.music_dir();
    let view = review(&app, &admin).await;
    let input = serde_json::from_value(decide(&view, &[(0, true)])).unwrap();
    let writer = app.db.begin_write().await.unwrap();
    {
        let post = recordings::apply(&app.db, &root, 1, input);
        let replace = async {
            // The gate is acquired after the fingerprints have been checked.
            while app.db.transfer_gate.try_lock().is_ok() {
                tokio::task::yield_now().await;
            }
            fs::write(root.join("Record/1.flac"), b"replacement").unwrap();
            writer.rollback().await.unwrap();
        };
        tokio::pin!(post);
        tokio::select! {
            result = &mut post => panic!("unexpected early result {result:?}"),
            () = replace => (),
        }
        assert_eq!(post.await.unwrap(), None);
    }
    assert_eq!(read(&app).await, before);
    app.stop().await;
}

#[tokio::test]
async fn review_a_retained_document_without_recreating_it() {
    let (app, admin) = setup().await;
    let path = app.music_dir().join("Record/melodico.json");
    fs::remove_file(&path).unwrap();
    let comparison = "/api/admin/library/albums/1/comparison";
    let view = send_json(&app, &admin, Method::GET, comparison, None)
        .await
        .1;
    assert_eq!(view["issue"], "missing");
    let keep = json!({"revision":view["revision"],"action":"keep_database"});
    assert_eq!(
        send_json(&app, &admin, Method::POST, comparison, Some(keep))
            .await
            .0,
        204
    );
    scan_music(&app).await;
    let view = review(&app, &admin).await;
    let choices = decide(&view, &[(0, true), (1, true), (2, true), (3, false)]);
    assert_eq!(apply(&app, &admin, choices).await, 204);
    scan_music(&app).await;
    let after = read(&app).await;
    assert!(after.keep_database);
    assert!(after.issue.is_none());
    assert_eq!(after.visible["tracks"][0]["year"]["value"], 1998);
    assert!(!path.exists());
    app.stop().await;
}

#[tokio::test]
async fn report_pending_publication_separately_from_a_saved_decision() {
    let (app, admin) = setup().await;
    settings::save(
        &app.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    let folder = app.music_dir().join("Record");
    let permissions = fs::metadata(&folder).unwrap().permissions();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    // Privileged test environments may still write to a read-only directory.
    let denied = tempfile::tempfile_in(&folder).is_err();
    let view = review(&app, &admin).await;
    let choices = decide(&view, &[(0, true), (1, true), (2, true), (3, false)]);
    let response = send(&app, &admin, Method::POST, URL, Some(choices)).await;
    fs::set_permissions(&folder, permissions).unwrap();
    assert_eq!(response.status(), if denied { 202 } else { 204 });
    let after = read(&app).await;
    assert_eq!(after.pending, denied);
    assert_eq!(after.failure.is_some(), denied);
    assert_eq!(after.visible["tracks"][0]["year"]["value"], 1998);
    app.stop().await;
}

#[tokio::test]
async fn a_failed_file_precondition_also_keeps_the_review_open() {
    let (app, admin) = setup().await;
    settings::save(
        &app.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    // Simulate a file differing from the expected baseline at publication.
    sqlx::query(
        "CREATE TRIGGER changed_baseline AFTER UPDATE ON album_documents
         WHEN json_extract(NEW.state, '$.pending') AND NOT json_extract(OLD.state, '$.pending')
         BEGIN
           UPDATE album_documents SET state=json_set(state, '$.baseline_hash', 'old')
           WHERE album_id=NEW.album_id;
         END",
    )
    .execute(app.db.write())
    .await
    .unwrap();
    let view = review(&app, &admin).await;
    let choices = decide(&view, &[(0, true), (1, true), (2, true), (3, false)]);
    let response = send(&app, &admin, Method::POST, URL, Some(choices)).await;
    assert_eq!(response.status(), 202);
    let after = read(&app).await;
    assert!(after.pending);
    assert!(after.failure.is_none());
    assert_eq!(after.issue.as_deref(), Some("changed"));
    app.stop().await;
}
