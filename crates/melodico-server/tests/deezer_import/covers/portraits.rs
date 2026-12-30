use super::*;
use melodico_scanner::{covers::hash, job, transfer};
use std::{os::unix::fs::PermissionsExt, path::Path};

const PHOTO: &str = "artist.jpg";
const DOC: &str = "melodico.json";
const OLD: &str = "2020-03-01T00:00:00Z";
const NEW: &str = "2022-01-03T00:00:00Z";

fn document(folder: &Path) -> Value {
    melodico_core::collection::read_album(&fs::read(folder.join(DOC)).unwrap()).unwrap()
}

fn song(app: &TestApp, folder: &str, number: u32, artist: &str) {
    let path = app.music_dir().join(folder);
    fs::create_dir_all(&path).unwrap();
    let file = path.join("track.flac");
    let tone = Tone {
        frequency: 400 + number,
        seconds: 1,
    };
    encode(by_name("flac-16-44").unwrap(), tone, &file).unwrap();
    let tags = Tags {
        title: Some(format!("Song {number}")),
        album: Some(folder.split('/').next().unwrap().into()),
        artist: Some(artist.into()),
        ..Tags::default()
    };
    synthlib::tags::write(&file, &tags, None).unwrap();
}

async fn selected(app: &TestApp) -> Option<String> {
    sqlx::query_scalar("SELECT image_ref FROM artists WHERE name='Synth Quartet'")
        .fetch_one(app.db.read())
        .await
        .unwrap()
}

async fn conflicts(app: &TestApp) -> usize {
    use melodico_core::config::media::MediaRoot;
    use sync::issues::{Access, IssueState, list};
    let access = Access {
        root: MediaRoot::Music,
        reason: None,
    };
    list(&app.db, &[access], IssueState::Open, 0, 50)
        .await
        .unwrap()
        .items
        .iter()
        .filter(|row| row.kind == "artist_photo" && row.category == "covers")
        .count()
}

#[tokio::test]
async fn one_newer_photo_outweighs_seven_regardless_of_folder_name_or_file_time() {
    for newer in [0, 7] {
        let app = TestApp::start().await;
        let a = jpeg([1, 4, 8]);
        let b = jpeg([20, 70, 200]);
        for i in 0..8 {
            let album = format!("Album {i}");
            song(&app, &album, i, "Synth Quartet");
            let dir = app.music_dir().join(album);
            let (bytes, date) = if i == newer { (&b, NEW) } else { (&a, OLD) };
            fs::write(dir.join(PHOTO), bytes).unwrap();
            let file = fs::File::options()
                .write(true)
                .open(dir.join(PHOTO))
                .unwrap();
            file.set_modified(
                std::time::UNIX_EPOCH + std::time::Duration::from_secs(u64::from(i) + 1),
            )
            .unwrap();
            let doc = json!({"format":"melodico","schemaVersion":2,"type":"album","album":{},
                "artist":{"photo":{"path":PHOTO,"updatedAt":date,"sha256":hash(bytes)}}});
            fs::write(dir.join(DOC), doc.to_string()).unwrap();
        }
        scan(&app).await;
        assert_eq!(selected(&app).await, Some(format!("local-{}", hash(&b))));
        assert_eq!(conflicts(&app).await, 0);
        let dir = app.music_dir().join(format!("Album {newer}"));
        let mut doc = document(&dir);
        doc["artist"]["photo"]["updatedAt"] = json!(OLD);
        fs::write(dir.join(DOC), doc.to_string()).unwrap();
        scan(&app).await;
        assert_eq!(conflicts(&app).await, 8);
        assert_eq!(fs::read(dir.join(PHOTO)).unwrap(), b);
        for i in 0..8 {
            let folder = app.music_dir().join(format!("Album {i}"));
            fs::remove_file(folder.join(DOC)).unwrap();
            assert_eq!(
                fs::read(folder.join(PHOTO)).unwrap(),
                if i == newer { &b } else { &a }.clone()
            );
        }
        scan(&app).await;
        assert_eq!(conflicts(&app).await, 8);
        fs::write(dir.join(PHOTO), &a).unwrap();
        scan(&app).await;
        assert_eq!(conflicts(&app).await, 0);
        assert_eq!(selected(&app).await, Some(format!("local-{}", hash(&a))));
    }
}

async fn recover(source: &Path) {
    let app = TestApp::start().await;
    let dir = app.music_dir().join("Moved");
    fs::create_dir(&dir).unwrap();
    for file in fs::read_dir(source).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.join(file.file_name())).unwrap();
    }
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    scan(&app).await;
    let (id, cover): (i64, String) =
        sqlx::query_as("SELECT album_artist_id,cover_hash FROM albums")
            .fetch_one(app.db.read())
            .await
            .unwrap();
    let (_, client) = app.user("anna", "user").await;
    let (_, key) = app.app_key(&client).await;
    let hash = hash(&jpeg([40, 40, 200]));
    assert_ne!(hash, cover);
    let response = client
        .get(app.url(&format!("/api/images/artist/{id}?size=64&v=local-{hash}")))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["etag"], format!("\"{hash}-64\""));
    let sub = app
        .get(&format!(
            "/rest/getCoverArt?v=1.16.1&c=test&apiKey={key}&id=ar-{id}&size=64"
        ))
        .await;
    assert_eq!(sub.status(), 200);
    assert_eq!(sub.headers()["etag"], format!("\"{hash}-64\""));
    assert!(!app.data_dir().join("deezer/artists/3.jpg").exists());
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
}

#[tokio::test]
async fn independent_destinations_and_offline_read_only_restore_with_or_without_metadata() {
    for images in [Destination::Album, Destination::Data] {
        for metadata in [Destination::Album, Destination::Data] {
            let (_server, app, id, admin, url) = setup().await;
            let dir = app.music_dir().join(DIR);
            destination(&app, images, metadata).await;
            let mut body = import_body(&app, &admin, id).await;
            body["use_cover"] = json!(false);
            assert_eq!(
                post(&app, &admin, &format!("{url}/import"), &body).await.0,
                200
            );
            assert_eq!(dir.join(PHOTO).exists(), images == Destination::Album);
            assert_eq!(dir.join(DOC).exists(), metadata == Destination::Album);
            assert_eq!(
                fs::read(dir.join("cover.jpg")).unwrap(),
                jpeg([40, 200, 40])
            );
            if metadata == Destination::Album {
                let photo = document(&dir)["artist"]["photo"].clone();
                assert_eq!(photo.is_object(), images == Destination::Album);
                if images == Destination::Album {
                    assert_eq!(photo["sha256"], hash(&jpeg([40, 40, 200])));
                    assert!(photo["updatedAt"].is_string());
                }
            }
            if images == Destination::Album {
                recover(&dir).await;
            }
        }
    }
}

async fn choose(app: &TestApp, admin: &reqwest::Client, artist: i64, provider: i64) {
    let response = admin
        .put(app.url(&format!("/api/artists/{artist}/image")))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({"deezer_artist_id":provider}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 204);
    tokio::time::timeout(std::time::Duration::from_secs(8),async{
        loop{
            let waiting=sqlx::query_scalar::<_,bool>(
                "SELECT EXISTS(SELECT 1 FROM artist_updates WHERE artist_id=? AND (metadata OR (portrait AND failure IS NULL)))")
                .bind(artist).fetch_one(app.db.read()).await.unwrap();
            if !waiting{break;}
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
    }).await.unwrap();
    // Retirement of the last portrait can precede publication of its JSON.
    // The writer holds the album guard until both operations finish.
    let albums = sqlx::query_scalar("SELECT id FROM albums WHERE album_artist_id=?")
        .bind(artist)
        .fetch_all(app.db.read())
        .await
        .unwrap();
    for album in albums {
        drop(sync::lock(album).await);
    }
}

#[tokio::test]
async fn one_confirmed_date_across_albums_and_no_ownership_of_personal_files() {
    let (server, app, _, admin, _) = setup().await;
    let a = jpeg([40, 40, 200]);
    let b = jpeg([99, 55, 77]);
    let root = app.music_dir();
    for (i, folder) in (1..).zip([
        "Disc/CD1",
        "Disc/CD2",
        "Other",
        "Personal",
        "Concurrent",
        "Unavailable",
    ]) {
        song(&app, folder, i, "Synth Quartet");
    }
    song(&app, "Guest", 10, "Someone feat. Synth Quartet");
    let personal = root.join("Personal").join(PHOTO);
    fs::write(&personal, &a).unwrap();
    scan(&app).await;
    let id = sqlx::query_scalar("SELECT id FROM artists WHERE name='Synth Quartet'")
        .fetch_one(app.db.read())
        .await
        .unwrap();
    destination(&app, Destination::Album, Destination::Album).await;
    choose(&app, &admin, id, 3).await;
    assert!(!root.join("Guest").join(PHOTO).exists());
    assert!(!root.join("Disc/CD1").join(PHOTO).exists());
    assert!(!root.join("Disc/CD2").join(PHOTO).exists());
    let first = document(&root.join("Disc"));
    let photo = first["artist"]["photo"].clone();
    assert_eq!(photo["sha256"], hash(&a));
    for folder in ["Disc", "Other", "Personal", "Concurrent", "Unavailable"] {
        assert_eq!(document(&root.join(folder))["artist"]["photo"], photo);
    }
    scan(&app).await;
    choose(&app, &admin, id, 3).await;
    assert_eq!(document(&root.join("Disc"))["artist"]["photo"], photo);
    let external = root.join("Concurrent").join(PHOTO);
    fs::write(&external, b"changed externally").unwrap();
    let blocked = root.join("Unavailable");
    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o555)).unwrap();
    let image = json!({"id":45,"name":"Synth Quartet","picture_xl":format!("{}/pictures/45.jpg",server.uri())});
    Mock::given(path("/artist/45"))
        .respond_with(ResponseTemplate::new(200).set_body_json(image))
        .mount(&server)
        .await;
    Mock::given(path("/pictures/45.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b.clone()))
        .mount(&server)
        .await;
    choose(&app, &admin, id, 45).await;
    assert_eq!(fs::read(&personal).unwrap(), a);
    assert_eq!(fs::read(&external).unwrap(), b"changed externally");
    let next = document(&root.join("Disc"));
    assert_eq!(next["album"], first["album"]);
    let selected = next["artist"]["photo"].clone();
    assert_ne!(selected["updatedAt"], photo["updatedAt"]);
    assert_eq!(selected["sha256"], hash(&b));
    assert_eq!(fs::read(blocked.join(PHOTO)).unwrap(), a);
    assert!(
        sync::recovery::failures(&app.db)
            .await
            .unwrap()
            .iter()
            .any(|(_, folder, _)| folder == Path::new("Unavailable"))
    );
    let queued = transfer::queued(&app.db).await.unwrap();
    assert_eq!(queued.len(), 2);
    let status = transfer::saves(&app.db).await.unwrap();
    assert_eq!((status.pending, status.conflicts), (2, 2));
    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o755)).unwrap();
    job::retry_music(&app.db, &root, app.data_dir(), || false)
        .await
        .unwrap();
    let result = transfer::results(&app.db, queued, 0).await.unwrap();
    assert_eq!((result.done, result.conflicts), (2, 0));
    for folder in ["Disc", "Other", "Unavailable"] {
        assert_eq!(fs::read(root.join(folder).join(PHOTO)).unwrap(), b);
        assert_eq!(document(&root.join(folder))["artist"]["photo"], selected);
    }
    assert_eq!(fs::read(&personal).unwrap(), a);
    assert_eq!(fs::read(&external).unwrap(), b"changed externally");
    let conflicts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM artist_updates WHERE portrait AND conflict")
            .fetch_one(app.db.read())
            .await
            .unwrap();
    assert_eq!(conflicts, 2);
    // Neither disappearance nor a return to the original bytes authorizes replacement.
    fs::remove_file(&personal).unwrap();
    fs::rename(root.join("Concurrent"), root.join(".offline")).unwrap();
    job::retry_music(&app.db, &root, app.data_dir(), || false)
        .await
        .unwrap();
    fs::rename(root.join(".offline"), root.join("Concurrent")).unwrap();
    fs::write(&external, &a).unwrap();
    job::retry_music(&app.db, &root, app.data_dir(), || false)
        .await
        .unwrap();
    assert!(!personal.exists());
    assert_eq!(fs::read(&external).unwrap(), a);
}

#[tokio::test]
async fn no_json_or_checksum_never_turns_a_scan_order_into_permission() {
    let app = TestApp::start().await;
    for (n, folder) in [(1, "Here"), (2, "There")] {
        song(&app, folder, n, "Synth Quartet");
        fs::write(
            app.music_dir().join(folder).join(PHOTO),
            jpeg([u8::try_from(n * 50).unwrap(), 1, 2]),
        )
        .unwrap();
    }
    scan(&app).await;
    assert_eq!(conflicts(&app).await, 2);
    assert_eq!(selected(&app).await, None);
    for (date, folder) in [(OLD, "Here"), (NEW, "There")] {
        let doc = json!({"format":"melodico","schemaVersion":2,"type":"album","album":{},
            "artist":{"photo":{"path":PHOTO,"updatedAt":date}}});
        fs::write(app.music_dir().join(folder).join(DOC), doc.to_string()).unwrap();
    }
    scan(&app).await;
    assert_eq!(conflicts(&app).await, 0);
    let path = app.music_dir().join("There").join(PHOTO);
    assert_eq!(
        selected(&app).await,
        Some(format!("local-{}", hash(&fs::read(&path).unwrap())))
    );
    let replacement = jpeg([10, 20, 30]);
    fs::write(&path, &replacement).unwrap();
    for _ in 0..2 {
        scan(&app).await;
        assert_eq!(conflicts(&app).await, 2);
        assert_eq!(fs::read(&path).unwrap(), replacement);
    }
}

#[tokio::test]
async fn saving_an_album_can_reuse_a_local_picture_without_inventing_a_date() {
    let (_server, app, id, admin, url) = setup().await;
    song(&app, "Earlier", 9, "Synth Quartet");
    let photo = jpeg([230, 130, 30]);
    let root = app.music_dir();
    fs::write(root.join("Earlier").join(PHOTO), &photo).unwrap();
    scan(&app).await;
    destination(&app, Destination::Album, Destination::Album).await;
    let mut body = import_body(&app, &admin, id).await;
    body["use_cover"] = json!(false);
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    assert_eq!(fs::read(root.join(DIR).join(PHOTO)).unwrap(), photo);
    assert_eq!(
        document(&root.join(DIR))["artist"]["photo"],
        json!({"path":PHOTO,"sha256":hash(&photo)})
    );
    assert_eq!(fs::read(root.join("Earlier").join(PHOTO)).unwrap(), photo);
}

#[path = "portraits/version.rs"]
mod version;
