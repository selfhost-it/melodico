use super::retry::access_failures;
use super::*;
use melodico_core::jobs::Trigger;
use std::{fs, time::Duration};

#[tokio::test]
async fn undo_keeps_the_manual_genre_and_removes_only_the_import() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("anna", "admin").await;
    let path = app.music_dir().join(DIR).join(collection::FILE_NAME);
    let url = format!("/api/albums/{id}/deezer");
    destination(&app, Destination::Album).await;
    let body = import_body(&app, &admin, id).await;
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    let mut doc = state(&app, id).await.file;
    doc["album"]["genres"]["value"] = json!(["Ambient"]);
    std::fs::write(&path, collection::encode_album(&doc).unwrap()).unwrap();
    rescan(&app).await;
    assert_eq!(
        state(&app, id).await.visible["album"]["genres"]["source"],
        "manual"
    );
    assert_eq!(
        post(&app, &admin, &format!("{url}/restore"), &json!({}))
            .await
            .0,
        204
    );
    rescan(&app).await;
    let shown = album(&app, &admin, id).await;
    assert_eq!(shown["year"], 2019);
    assert_eq!(shown["genres"][0]["name"], "Ambient");
    let data = collection::read_album(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(data["album"]["genres"]["source"], "manual");
    assert_eq!(data["album"]["year"]["source"], "tags");
    assert!(data["album"]["deezerId"].is_null());

    let fresh = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let relocated = fresh.music_dir().join("Moved");
    fs::create_dir(&relocated).unwrap();
    let dir = app.music_dir().join(DIR);
    for entry in fs::read_dir(&dir).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), relocated.join(entry.file_name())).unwrap();
    }
    let requests = server.received_requests().await.unwrap().len();
    rescan(&fresh).await;
    let (_, listener) = fresh.user("listener", "user").await;
    let recovered = album(&fresh, &listener, 1).await;
    assert_eq!(recovered["year"], 2019);
    assert_eq!(recovered["genres"][0]["name"], "Ambient");
    let file = state(&fresh, 1).await.file;
    assert_eq!(file["album"]["genres"]["source"], "manual");
    assert!(file["album"]["deezerId"].is_null());
    assert_eq!(server.received_requests().await.unwrap().len(), requests);
}

#[tokio::test]
async fn retries_recheck_the_baseline_and_honor_database_switches() {
    for variant in ["recheck", "night", "conflict", "night-conflict", "database"] {
        let (app, id, admin, path, mut body, server) = setup().await;
        let dir = path.parent().unwrap();
        let hidden = dir.with_extension("hidden");
        let bytes = fs::read(&path).unwrap();
        fs::rename(dir, &hidden).unwrap();
        body["revision"] = edition_body(&app, &admin, id, 4).await["revision"].take();
        body["deezer_album_id"] = json!(4);
        assert_eq!(
            post(
                &app,
                &admin,
                &format!("/api/albums/{id}/deezer/import"),
                &body
            )
            .await
            .0,
            200
        );
        let pending = state(&app, id).await;
        assert!(pending.pending && pending.failure.is_some());
        assert_eq!(access_failures(&app, &admin).await, 1);
        fs::rename(&hidden, dir).unwrap();
        if variant == "database" {
            destination(&app, Destination::Data).await;
        }
        if variant.ends_with("conflict") {
            let mut external = collection::read_album(&bytes).unwrap();
            external["album"]["year"]["value"] = json!(1989);
            fs::write(&path, collection::encode_album(&external).unwrap()).unwrap();
        }
        let external = fs::read(&path).unwrap();
        let requests = server.received_requests().await.unwrap().len();
        let night = variant.starts_with("night");
        recover(&app, &admin, night).await;
        let current = state(&app, id).await;
        assert_eq!(current.visible["album"]["year"]["value"], 2025);
        assert_eq!(
            current.visible["album"]["updatedAt"], pending.visible["album"]["updatedAt"],
            "{variant}"
        );
        assert_eq!(
            current.pending,
            variant.ends_with("conflict"),
            "{variant} {:?}",
            current.issue
        );
        // A conflict prevents the scheduled write. Only a real write or
        // an explicit probe can retire the previous access error.
        assert_eq!(
            access_failures(&app, &admin).await,
            u64::from(variant == "night-conflict"),
            "{variant}"
        );
        if variant == "database" || variant.ends_with("conflict") {
            assert_eq!(fs::read(&path).unwrap(), external);
        } else {
            assert_eq!(
                collection::read_album(&fs::read(&path).unwrap()).unwrap()["album"]["year"]["value"],
                2025
            );
        }

        let stamp = fs::metadata(&path).unwrap().modified().unwrap();
        let bytes = fs::read(&path).unwrap();
        recover(&app, &admin, night).await;
        assert_eq!(fs::read(&path).unwrap(), bytes, "{variant}");
        assert_eq!(
            fs::metadata(&path).unwrap().modified().unwrap(),
            stamp,
            "{variant}"
        );
        if variant == "night-conflict" {
            recover(&app, &admin, false).await;
            assert_eq!(access_failures(&app, &admin).await, 0);
            assert!(state(&app, id).await.pending);
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        assert_eq!(server.received_requests().await.unwrap().len(), requests);
    }
}

async fn recover(app: &TestApp, admin: &reqwest::Client, night: bool) {
    if night {
        let job = app.jobs.start("scan", Trigger::Schedule).await.unwrap();
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let status: String = sqlx::query_scalar("SELECT state FROM jobs WHERE id=?")
                    .bind(job)
                    .fetch_one(app.db.read())
                    .await
                    .unwrap();
                if status != "running" {
                    assert_eq!(status, "done");
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .unwrap();
    } else {
        let request = json!({"action":"recheck"});
        let check = || post(app, admin, "/api/admin/library/access/music", &request);
        let (a, b) = tokio::join!(check(), check());
        assert_eq!((a.0, b.0), (200, 200));
    }
}

#[tokio::test]
async fn one_server_publishes_and_the_other_only_merges_uncontested_fields() {
    use melodico_scanner::portable::{current, project, save};

    let server = deezer().await;
    let writer = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let reader = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&writer).await;
    let (_, admin) = writer.user("ada", "admin").await;
    let root = writer.music_dir();
    let path = root.join(DIR).join(collection::FILE_NAME);
    let initial = json!({"format":"melodico","schemaVersion":2,"type":"album",
        "album":{"year":{"value":2019,"source":"tags"}}});
    fs::write(&path, initial.to_string()).unwrap();
    rescan(&writer).await;
    let read = || melodico_scanner::scan(&reader.db, &reader.events, &root);
    read().await.unwrap();
    let mut tx = reader.db.begin_write().await.unwrap();
    let mut local = current(&mut tx, 1).await.unwrap();
    let year = json!({"value":1977, "source":"manual"});
    local.local["album"]["year"] = year.clone();
    local.visible["album"]["year"] = year;
    project(&mut tx, 1, &local).await.unwrap();
    save(&mut tx, 1, &local).await.unwrap();
    tx.commit().await.unwrap();

    destination(&writer, Destination::Album).await;
    let body = import_body(&writer, &admin, id).await;
    let url = format!("/api/albums/{id}/deezer/import");
    assert_eq!(post(&writer, &admin, &url, &body).await.0, 200);
    let bytes = fs::read(&path).unwrap();
    let doc = collection::read_album(&bytes).unwrap();
    assert_eq!(doc["album"]["year"]["value"], 2021);
    assert_eq!(doc["album"]["genres"]["value"][0], "Jazz");
    let requests = server.received_requests().await.unwrap().len();
    for _ in 0..2 {
        read().await.unwrap();
        let recovered = state(&reader, 1).await;
        assert_eq!(recovered.visible["album"]["year"]["value"], 1977);
        assert_eq!(recovered.visible["album"]["genres"]["value"][0], "Jazz");
        assert_eq!(recovered.conflicts.len(), 1);
        assert!(recovered.conflicts.contains(&"/album/year".into()));
        assert!(!recovered.pending);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(server.received_requests().await.unwrap().len(), requests);
    }
}

#[tokio::test]
async fn a_fill_import_writes_mixed_sources_before_the_next_scan() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("editor", "admin").await;
    let dir = app.music_dir().join(DIR);
    for (n, (name, title, artist, _)) in (1..).zip(FILES) {
        let tags = Tags {
            title: Some(title.into()),
            artist: Some(artist.into()),
            album: Some("Night Lines".into()),
            track: Some(n),
            ..Tags::default()
        };
        let audio = dir.join(name);
        let modified = fs::metadata(&audio).unwrap().modified().unwrap();
        synthlib::tags::write(&audio, &tags, None).unwrap();
        fs::File::options()
            .write(true)
            .open(audio)
            .unwrap()
            .set_modified(modified + Duration::from_secs(5))
            .unwrap();
    }
    let path = dir.join(collection::FILE_NAME);
    let genre = json!({"value":["Ambient"],"source":"manual"});
    let doc =
        json!({"format":"melodico","schemaVersion":2,"type":"album","album":{"genres":genre}});
    fs::write(&path, doc.to_string()).unwrap();
    rescan(&app).await;
    destination(&app, Destination::Album).await;
    let mut body = import_body(&app, &admin, id).await;
    body["mode"] = json!("fill");
    body["mapping"][1]["deezer_track_id"] = Value::Null;
    let url = format!("/api/albums/{id}/deezer/import");
    assert_eq!(post(&app, &admin, &url, &body).await.0, 200);
    let saved = collection::read_album(&fs::read(path).unwrap()).unwrap();
    assert_eq!(
        saved["album"]["title"],
        json!({"value":"Night Lines","source":"tags"})
    );
    assert_eq!(
        saved["album"]["year"],
        json!({"value":2021,"source":"deezer"})
    );
    assert_eq!(saved["album"]["genres"], genre);
    assert_eq!(
        saved["tracks"][1]["title"],
        json!({"value":"Ember","source":"tags"})
    );
}
