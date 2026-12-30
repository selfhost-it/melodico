use super::*;
use std::fs;

#[tokio::test]
async fn a_failed_explicit_edit_after_keep_database_preserves_manual_fields() {
    let (app, id, admin, path, mut body, _server) = setup().await;
    let endpoint = format!("/api/admin/library/albums/{id}/comparison");
    let mut doc = state(&app, id).await.file;
    let manual = json!({"value":"TEST12345678","source":"manual"});
    doc["tracks"][1]["isrc"] = manual.clone();
    fs::write(&path, collection::encode_album(&doc).unwrap()).unwrap();
    rescan(&app).await;
    fs::remove_file(&path).unwrap();
    let view = compare(&app, &admin, id).await;
    let keep = json!({"action":"keep_database","revision":view["revision"]});
    assert_eq!(post(&app, &admin, &endpoint, &keep).await.0, 204);
    let dir = path.parent().unwrap();
    let hidden = dir.with_extension("hidden");
    fs::rename(dir, &hidden).unwrap();
    body["mapping"][1]["deezer_track_id"] = Value::Null;
    let import = format!("/api/albums/{id}/deezer/import");
    assert_eq!(post(&app, &admin, &import, &body).await.0, 200);
    assert!(state(&app, id).await.failure.is_some());
    fs::rename(&hidden, dir).unwrap();
    let check = json!({"action":"recheck"});
    assert_eq!(
        post(&app, &admin, "/api/admin/library/access/music", &check)
            .await
            .0,
        200
    );
    let written = collection::read_album(&fs::read(path).unwrap()).unwrap();
    assert_eq!(written["tracks"][1]["isrc"], manual);
}

#[tokio::test]
async fn restore_clears_the_provider_on_temporarily_missing_tracks_too() {
    let (app, id, admin, path, _, _server) = setup().await;
    let track = path.parent().unwrap().join(FILES[1].0);
    let hidden = app.data_dir().join("offline");
    // Keep the simulated loss within the scanner's one-quarter safety limit.
    let other = app.music_dir().join("Another album");
    fs::create_dir(&other).unwrap();
    for (name, ..) in FILES {
        fs::copy(path.parent().unwrap().join(name), other.join(name)).unwrap();
    }
    rescan(&app).await;
    fs::rename(&track, &hidden).unwrap();
    rescan(&app).await;
    assert_eq!(state(&app, id).await.missing.len(), 1);
    let restore = format!("/api/albums/{id}/deezer/restore");
    assert_eq!(post(&app, &admin, &restore, &json!({})).await.0, 204);
    let written = collection::read_album(&fs::read(path).unwrap()).unwrap();
    assert!(written["tracks"][1]["deezerId"].is_null());
    fs::rename(hidden, track).unwrap();
    rescan(&app).await;
    assert!(state(&app, id).await.visible["tracks"][1]["deezerId"].is_null());
}

#[tokio::test]
async fn database_undo_follows_later_retagging() {
    check_retag(false).await;
    check_retag(true).await;
}

async fn check_retag(conflict: bool) {
    let (app, id, admin, path, _, _server) = setup().await;
    destination(&app, Destination::Data).await;
    let restore = format!("/api/albums/{id}/deezer/restore");
    assert_eq!(post(&app, &admin, &restore, &json!({})).await.0, 204);
    if conflict {
        let mut external = state(&app, id).await.file;
        external["album"]["year"]["value"] = json!(1999);
        fs::write(&path, collection::encode_album(&external).unwrap()).unwrap();
        rescan(&app).await;
        assert!(
            state(&app, id)
                .await
                .conflicts
                .contains(&"/album/year".into())
        );
    }
    let expected = if conflict { 2019 } else { 2022 };
    for (n, (name, title, artist, _)) in (1..).zip(FILES) {
        let tags = Tags {
            title: Some(title.into()),
            artist: Some(artist.into()),
            year: Some(2022),
            album: Some("Night Lines".into()),
            track: Some(n),
            ..Tags::default()
        };
        let audio = path.parent().unwrap().join(name);
        let before = fs::metadata(&audio).unwrap().modified().unwrap();
        synthlib::tags::write(&audio, &tags, None).unwrap();
        fs::File::options()
            .write(true)
            .open(audio)
            .unwrap()
            .set_modified(before + std::time::Duration::from_secs(5))
            .unwrap();
    }
    rescan(&app).await;
    let saved = state(&app, id).await;
    assert_eq!(saved.tags["album"]["year"]["value"], 2022);
    assert_eq!(
        saved.visible["album"]["year"]["value"], expected,
        "{:?}",
        saved.issue
    );
    assert_eq!(album(&app, &admin, id).await["year"], expected);
    if conflict {
        let endpoint = format!("/api/admin/library/albums/{id}/comparison");
        let view = compare(&app, &admin, id).await;
        let body = json!({"action":"database","revision":view["revision"]});
        assert_eq!(post(&app, &admin, &endpoint, &body).await.0, 204);
        rescan(&app).await;
        let after = state(&app, id).await;
        assert_eq!(
            after.visible["album"]["year"],
            json!({"source":"manual","value":2019})
        );
        assert_eq!(album(&app, &admin, id).await["year"], 2019);
    }
}

#[tokio::test]
async fn filling_a_missing_title_replaces_only_the_generated_filename() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("fill", "admin").await;
    let dir = app.music_dir().join(DIR);
    let tags = Tags {
        artist: Some(FILES[0].2.into()),
        album: Some("Night Lines".into()),
        track: Some(1),
        ..Tags::default()
    };
    synthlib::tags::write(&dir.join(FILES[0].0), &tags, None).unwrap();
    rescan(&app).await;
    let mut body = import_body(&app, &admin, id).await;
    body["mode"] = json!("fill");
    body["mapping"][0]["deezer_track_id"] = json!(10);
    let url = format!("/api/albums/{id}/deezer/import");
    assert_eq!(post(&app, &admin, &url, &body).await.0, 200);
    assert_eq!(
        state(&app, id).await.visible["tracks"][0]["title"],
        json!({"source":"deezer","value":"Aurora"})
    );
}

#[tokio::test]
async fn a_first_import_preserves_manual_values_identical_to_the_preview() {
    let server = deezer().await;
    let app = TestApp::start_deezer(server.uri().parse().unwrap()).await;
    let id = library(&app).await;
    let (_, admin) = app.user("preview", "admin").await;
    let path = app.music_dir().join(DIR).join(collection::FILE_NAME);
    let title = json!({"source":"manual","value":"Night Lines (Remastered)"});
    let doc = json!({"format":"melodico","schemaVersion":2,"type":"album","album":{"title":title}});
    fs::write(&path, collection::encode_album(&doc).unwrap()).unwrap();
    rescan(&app).await;
    let body = import_body(&app, &admin, id).await;
    let url = format!("/api/albums/{id}/deezer");
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    assert_eq!(state(&app, id).await.visible["album"]["title"], title);
    assert_eq!(
        post(&app, &admin, &format!("{url}/restore"), &json!({}))
            .await
            .0,
        204
    );
    assert_eq!(state(&app, id).await.visible["album"]["title"], title);
}

pub(super) async fn access_failures(app: &TestApp, admin: &reqwest::Client) -> u64 {
    let list = admin
        .get(app.url("/api/admin/library/access"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    list[0]["affected_works"].as_u64().unwrap()
}

#[tokio::test]
async fn reimport_preview_and_fill_keep_the_same_manual_genre() {
    let (app, id, admin, path, mut body, _server) = setup().await;
    let mut doc = state(&app, id).await.file;
    doc["album"]["genres"]["value"] = json!(["Ambient"]);
    fs::write(&path, collection::encode_album(&doc).unwrap()).unwrap();
    rescan(&app).await;
    let url = format!("/api/albums/{id}/deezer");
    body["mode"] = json!("fill");
    let (status, preview) = post(&app, &admin, &format!("{url}/preview"), &body).await;
    assert_eq!(status, 200);
    assert_eq!(preview["fields"][4]["result"], "Ambient");
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    let after = state(&app, id).await;
    assert_eq!(
        after.visible["album"]["genres"]["value"],
        json!(["Ambient"])
    );
    assert!(after.fallback["album"]["genres"].is_null());
}
