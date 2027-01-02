use super::*;

async fn block(app: &TestApp, id: i64, kind: &str) {
    let mut tx = app.db.begin_write().await.unwrap();
    let mut album = portable::catalog(&mut tx, id).await.unwrap();
    if kind == "conflict" {
        album.conflicts.push("/album/title".into());
    } else {
        album.issue = Some(kind.to_owned());
    }
    portable::save(&mut tx, id, &album).await.unwrap();
    tx.commit().await.unwrap();
}

fn assert_conflict((status, body): (u16, Value), kind: &str) {
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"]["code"], "metadata_conflict");
    assert_eq!(body["error"]["details"]["kind"], kind);
}

#[tokio::test]
async fn every_step_checks_the_album_before_contacting_the_provider() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let (_, user) = app.user("sam", "user").await;
    let base = format!("/api/albums/{id}/deezer");
    let audio = hashes(&app);
    let request = json!({"deezer_album_id": 2, "use_cover": true, "mapping":[]});
    for kind in ["ambiguous", "conflict", "changed", "missing", "edition"] {
        block(&app, id, kind).await;
        for step in ["search", "preview", "match", "import", "restore"] {
            let url = format!("{base}/{step}");
            assert_conflict(post(&app, &admin, &url, &request).await, kind);
            assert_eq!(post(&app, &user, &url, &request).await.0, 403);
        }
    }
    assert!(server.received_requests().await.unwrap().is_empty());
    assert_eq!(hashes(&app), audio);
}

#[tokio::test]
async fn a_conflict_discovered_during_provider_io_stops_the_write() {
    during_provider_io(true).await;
}

#[tokio::test]
async fn a_new_recording_at_the_same_id_during_provider_io_stops_the_write() {
    during_provider_io(false).await;
}

async fn during_provider_io(disputed: bool) {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let url = format!("/api/albums/{id}/deezer/import");
    let request = import_body(&app, &admin, id).await;
    let initial = server.received_requests().await.unwrap().len();
    let lock = melodico_scanner::sync::lock(id).await;
    let interrupt = async {
        while server.received_requests().await.unwrap().len() == initial {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        replace_recording(&app, &request).await;
        if disputed {
            block(&app, id, "missing").await;
        }
        drop(lock);
    };
    let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(post(&app, &admin, &url, &request), interrupt)
    })
    .await
    .unwrap();
    if disputed {
        assert_conflict(result, "missing");
        assert_eq!(state(&app, id).await.issue.as_deref(), Some("missing"));
    } else {
        assert_stale(result);
    }
    assert_eq!(album(&app, &admin, id).await["year"], 2019);
}

async fn focused(app: &TestApp, client: &reqwest::Client, id: i64) -> Value {
    client
        .get(app.url(&format!("/api/admin/library/issues?album_id={id}")))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test]
async fn the_album_filter_includes_ignored_decisions_only_with_music_access() {
    let app = TestApp::start().await;
    let id = library(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let (other, restricted) = app.user("sam", "admin").await;
    sqlx::query("UPDATE users SET lib_music=0 WHERE id=?")
        .bind(other)
        .execute(app.db.write())
        .await
        .unwrap();
    block(&app, id, "missing").await;
    let result = focused(&app, &admin, id).await;
    assert_eq!(result["open"], 1);
    let issue = &result["items"][0];
    assert_eq!(issue["work_id"], id);
    let url = format!("/api/admin/library/issues/{}", issue["id"]);
    assert_eq!(
        post(&app, &admin, &url, &json!({"action":"ignore"}))
            .await
            .0,
        204
    );
    let ignored = focused(&app, &admin, id).await;
    assert_eq!(ignored["ignored"], 1);
    assert_eq!(ignored["items"][0]["id"], issue["id"]);
    assert!(ignored["items"][0]["ignored_at"].is_number());
    for hidden in [
        focused(&app, &restricted, id).await,
        focused(&app, &admin, id + 1).await,
    ] {
        assert_eq!(
            hidden,
            json!({"items":[],"open":0,"ignored":0,"resolved":0})
        );
    }
}

/// Simulate the scanner retaining the file row while replacing the recording.
async fn replace_recording(app: &TestApp, request: &Value) {
    let n = sqlx::query("UPDATE tracks SET fingerprint='replacement' WHERE id=?")
        .bind(request["mapping"][0]["track_id"].as_i64().unwrap())
        .execute(app.db.write())
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(n, 1);
}

fn assert_stale((status, body): (u16, Value)) {
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"]["code"], "comparison_changed");
}

#[tokio::test]
async fn resolving_a_replacement_cannot_revalidate_an_old_mapping() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("ada", "admin").await;
    let url = format!("/api/albums/{id}/deezer/import");
    let request = import_body(&app, &admin, id).await;
    let initial = server.received_requests().await.unwrap().len();

    let mut legacy = request.clone();
    legacy.as_object_mut().unwrap().remove("revision");
    assert_stale(post(&app, &admin, &url, &legacy).await);
    let mut other = request.clone();
    other["deezer_album_id"] = json!(4);
    assert_stale(post(&app, &admin, &url, &other).await);

    replace_recording(&app, &request).await;
    block(&app, id, "ambiguous").await;
    assert_conflict(post(&app, &admin, &url, &request).await, "ambiguous");
    // A second administrator finishes the decision before the original import is sent.
    let mut tx = app.db.begin_write().await.unwrap();
    let settled = portable::catalog(&mut tx, id).await.unwrap();
    portable::save(&mut tx, id, &settled).await.unwrap();
    tx.commit().await.unwrap();
    assert_stale(post(&app, &admin, &url, &request).await);
    let fresh = import_body(&app, &admin, id).await;
    assert_ne!(fresh["revision"], request["revision"]);
    assert_eq!(fresh["mapping"], request["mapping"]);

    // A tag edit can leave the sampled fingerprint and mtime identical.
    sqlx::query("UPDATE tracks SET file_tags=json_set(file_tags,'$.musicbrainz.recording','new-id') WHERE album_id=?")
        .bind(id).execute(app.db.write()).await.unwrap();
    assert_stale(post(&app, &admin, &url, &fresh).await);
    assert_eq!(server.received_requests().await.unwrap().len(), initial);
    assert_eq!(album(&app, &admin, id).await["year"], 2019);
    let revised = import_body(&app, &admin, id).await;
    assert_eq!(post(&app, &admin, &url, &revised).await.0, 200);
}
