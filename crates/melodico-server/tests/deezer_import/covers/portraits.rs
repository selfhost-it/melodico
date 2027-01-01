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

async fn photo_destination(app: &TestApp, images: Destination) {
    settings::save(&app.db, &[Category::ArtistPhotos.setting(images)])
        .await
        .unwrap();
}

async fn shared(app: &TestApp, artist: i64) -> std::path::PathBuf {
    let uuid: String = sqlx::query_scalar("SELECT uuid FROM artist_profiles WHERE artist_id=?")
        .bind(artist)
        .fetch_one(app.db.read())
        .await
        .unwrap();
    app.music_dir()
        .join(".melodico/artists")
        .join(uuid)
        .join(PHOTO)
}

async fn recover(source: &Path, image: &Path) {
    let app = TestApp::start().await;
    let dir = app.music_dir().join("Moved");
    fs::create_dir(&dir).unwrap();
    for file in fs::read_dir(source).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.join(file.file_name())).unwrap();
    }
    let uuid = document(source)["artist"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let photos = app.music_dir().join(".melodico/artists").join(uuid);
    fs::create_dir_all(&photos).unwrap();
    fs::copy(image, photos.join(PHOTO)).unwrap();
    fs::set_permissions(&photos, fs::Permissions::from_mode(0o555)).unwrap();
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
    fs::set_permissions(&photos, fs::Permissions::from_mode(0o755)).unwrap();
}

#[tokio::test]
async fn independent_destinations_and_read_only_restore_from_a_portable_id() {
    for images in [Destination::Album, Destination::Data] {
        for metadata in [Destination::Album, Destination::Data] {
            let (_server, app, id, admin, url) = setup().await;
            let dir = app.music_dir().join(DIR);
            let covers = if images == Destination::Album {
                Destination::Data
            } else {
                Destination::Album
            };
            destination(&app, covers, metadata).await;
            photo_destination(&app, images).await;
            let mut body = import_body(&app, &admin, id).await;
            body["use_cover"] = json!(false);
            assert_eq!(
                post(&app, &admin, &format!("{url}/import"), &body).await.0,
                200
            );
            let artist = sqlx::query_scalar("SELECT album_artist_id FROM albums")
                .fetch_one(app.db.read())
                .await
                .unwrap();
            let image = shared(&app, artist).await;
            assert_eq!(image.exists(), images == Destination::Album);
            assert!(!dir.join(PHOTO).exists());
            assert_eq!(dir.join(DOC).exists(), metadata == Destination::Album);
            assert_eq!(
                fs::read(dir.join("cover.jpg")).unwrap(),
                jpeg([40, 200, 40])
            );
            if metadata == Destination::Album {
                assert!(document(&dir)["artist"]["photo"].is_null());
                if images == Destination::Album {
                    recover(&dir, &image).await;
                }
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
                "SELECT EXISTS(SELECT 1 FROM shared_portraits WHERE artist_id=? AND pending AND failure IS NULL)")
                .bind(artist).fetch_one(app.db.read()).await.unwrap();
            if !waiting{break;}
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
    }).await.unwrap();
}

async fn photo_date(app: &TestApp, id: i64) -> String {
    sqlx::query_scalar("SELECT photo_updated FROM artist_profiles WHERE artist_id=?")
        .bind(id)
        .fetch_one(app.db.read())
        .await
        .unwrap()
}

#[tokio::test]
async fn one_confirmed_date_across_albums_and_no_ownership_of_personal_files() {
    let (server, app, _, admin, _) = setup().await;
    let a = jpeg([40, 40, 200]);
    let b = jpeg([99, 55, 77]);
    let root = app.music_dir();
    for (i, folder) in (1..).zip(["Disc/CD1", "Disc/CD2", "Other", "Personal"]) {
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
    photo_destination(&app, Destination::Album).await;
    choose(&app, &admin, id, 3).await;
    let photo = shared(&app, id).await;
    assert_eq!(fs::read(&photo).unwrap(), a);
    for folder in [DIR, "Guest", "Disc", "Disc/CD1", "Disc/CD2", "Other"] {
        assert!(!root.join(folder).join(PHOTO).exists());
        assert!(!root.join(folder).join(DOC).exists());
    }
    let first = photo_date(&app, id).await;
    scan(&app).await;
    choose(&app, &admin, id, 3).await;
    assert_eq!(photo_date(&app, id).await, first);
    let blocked = photo.parent().unwrap();
    fs::set_permissions(blocked, fs::Permissions::from_mode(0o555)).unwrap();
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
    let next = photo_date(&app, id).await;
    assert_ne!(next, first);
    assert_eq!(fs::read(&photo).unwrap(), a);
    let queued = transfer::queued(&app.db).await.unwrap();
    assert_eq!(queued.len(), 1);
    let status = transfer::saves(&app.db).await.unwrap();
    assert_eq!((status.pending, status.conflicts), (1, 0));
    fs::set_permissions(blocked, fs::Permissions::from_mode(0o755)).unwrap();
    job::retry_music(&app.db, &root, app.data_dir(), || false)
        .await
        .unwrap();
    let result = transfer::results(&app.db, queued, 0).await.unwrap();
    assert_eq!((result.done, result.conflicts), (1, 0));
    assert_eq!(fs::read(&photo).unwrap(), b);
    assert_eq!(photo_date(&app, id).await, next);
    assert_eq!(fs::read(&personal).unwrap(), a);

    fs::write(&photo, b"changed externally").unwrap();
    choose(&app, &admin, id, 3).await;
    assert_eq!(fs::read(&photo).unwrap(), b"changed externally");
    assert_eq!(transfer::saves(&app.db).await.unwrap().conflicts, 1);
    // Neither disappearance nor a return to the original bytes authorizes replacement.
    fs::remove_file(&photo).unwrap();
    job::retry_music(&app.db, &root, app.data_dir(), || false)
        .await
        .unwrap();
    assert!(!photo.exists());
    fs::write(&photo, &b).unwrap();
    job::retry_music(&app.db, &root, app.data_dir(), || false)
        .await
        .unwrap();
    assert_eq!(fs::read(&photo).unwrap(), b);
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
    destination(&app, Destination::Data, Destination::Album).await;
    photo_destination(&app, Destination::Album).await;
    let mut body = import_body(&app, &admin, id).await;
    body["use_cover"] = json!(false);
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    let artist = sqlx::query_scalar("SELECT album_artist_id FROM albums WHERE id=?")
        .bind(id)
        .fetch_one(app.db.read())
        .await
        .unwrap();
    assert_eq!(fs::read(shared(&app, artist).await).unwrap(), photo);
    assert!(!root.join(DIR).join(PHOTO).exists());
    assert!(document(&root.join(DIR))["artist"]["photo"].is_null());
    let date: Option<String> =
        sqlx::query_scalar("SELECT photo_updated FROM artist_profiles WHERE artist_id=?")
            .bind(artist)
            .fetch_one(app.db.read())
            .await
            .unwrap();
    assert!(date.is_none());
    assert_eq!(fs::read(root.join("Earlier").join(PHOTO)).unwrap(), photo);
}

#[path = "portraits/version.rs"]
mod version;
