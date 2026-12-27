//! The music folder disappears and comes back: what each user did with the tracks, and a shared
//! playlist that holds a track twice, are as before on the web and in the Subsonic apps.

mod common;

use std::fs;
use std::time::{Duration, Instant};

use common::http::send_json as send;
use common::{TestApp, library, subsonic};
use reqwest::{Client, Method as M};
use serde_json::{Value, json};
use synthlib::catalog::Tags;
use synthlib::format::{self, Tone};

/// A user in the browser and in a Subsonic app.
struct Reader {
    web: Client,
    /// The parameters of a request of the app.
    app: String,
}

struct Fixture {
    app: TestApp,
    /// The admin, who owns the playlist and shares it.
    ada: Reader,
    bruno: Reader,
    /// `Archive/First`, three tracks of eight.
    album: i64,
    /// The first two tracks of the album, the first again, then one of `Other/Second`.
    playlist: i64,
}

impl Fixture {
    /// The library and its two users. Each value of a track differs between them.
    async fn new() -> Fixture {
        let app = TestApp::start().await;
        let flac = format::by_name("flac-16-44").unwrap();
        let first = (1..=3).map(|n| format!("Archive/First/{n:02}.flac"));
        let paths: Vec<_> = first
            .chain((1..=5).map(|n| format!("Other/Second/{n:02}.flac")))
            .collect();
        for (frequency, path) in (300..).step_by(20).zip(&paths) {
            let file = app.music_dir().join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            let seconds = 1;
            format::encode(flac, Tone { frequency, seconds }, &file).unwrap();
            let tags = Tags {
                title: Some(format!("Song {frequency}")),
                artist: Some("Lena Varo".to_owned()),
                album: path.split('/').nth(1).map(str::to_owned),
                ..Tags::default()
            };
            synthlib::tags::write(&file, &tags, None).unwrap();
        }
        melodico_scanner::scan(&app.db, &app.events, &app.music_dir())
            .await
            .unwrap();
        let tracks: Vec<i64> = sqlx::query_scalar("SELECT id FROM tracks ORDER BY path")
            .fetch_all(app.db.read())
            .await
            .unwrap();
        let album: i64 = sqlx::query_scalar("SELECT album_id FROM tracks WHERE id = ?")
            .bind(tracks[0])
            .fetch_one(app.db.read())
            .await
            .unwrap();

        let mut readers = Vec::new();
        let [one, two, three, four] = [tracks[0], tracks[1], tracks[2], tracks[3]];
        for (name, role, stars, favorite, disabled, plays) in [
            (
                "ada",
                "admin",
                [(one, 5), (two, 3)],
                one,
                three,
                vec![one, one, four],
            ),
            (
                "bruno",
                "user",
                [(one, 1), (four, 2)],
                two,
                four,
                vec![two, three, two, two],
            ),
        ] {
            let (id, web) = app.user(name, role).await;
            for (track, rating) in stars {
                library::rate(&app.db, id, "track", track, rating).await;
            }
            library::rate(&app.db, id, "album", album, 6 - stars[0].1).await;
            library::favor(&app.db, id, "track", favorite).await;
            for (at, track) in (100..).zip(plays) {
                library::play(&app.db, id, track, at).await;
            }
            let path = format!("/api/disabled-tracks/{disabled}");
            assert_eq!(send(&app, &web, M::PUT, &path, None).await.0, 204);
            let (_, key) = app.app_key(&web).await;
            readers.push(Reader {
                web,
                app: format!("v=1.16.1&c=Symfonium&apiKey={key}"),
            });
        }
        let [ada, bruno] = readers.try_into().ok().unwrap();

        let body = Some(json!({ "name": "Viaggio" }));
        let (_, page) = send(&app, &ada.web, M::POST, "/api/playlists", body).await;
        let playlist = page["id"].as_i64().unwrap();
        let path = format!("/api/playlists/{playlist}");
        for (method, path, body) in [
            (
                M::POST,
                format!("{path}/tracks"),
                json!({ "tracks": [one, two, one, four] }),
            ),
            (M::PATCH, path, json!({ "shared": true })),
        ] {
            assert_eq!(send(&app, &ada.web, method, &path, Some(body)).await.0, 204);
        }
        Fixture {
            app,
            ada,
            bruno,
            album,
            playlist,
        }
    }

    /// What `reader` gets: the playlist, the tracks and the first album on the web, all but its
    /// folder, and the playlist in the app (id, stars, favorite and plays of each song).
    async fn view(&self, reader: &Reader) -> Value {
        let get = async |path: String| send(&self.app, &reader.web, M::GET, &path, None).await.1;
        let params = format!("{}&id=pl-{}", reader.app, self.playlist);
        let app = subsonic::call(&self.app, "getPlaylist", &params).await;
        let songs: Vec<_> = app["playlist"]["entry"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| json!([s["id"], s["userRating"], s["starred"], s["playCount"]]))
            .collect();
        let mut album = get(format!("/api/albums/{}", self.album)).await;
        album.as_object_mut().unwrap().remove("folder");
        json!({
            "playlist": get(format!("/api/playlists/{}", self.playlist)).await["tracks"],
            "tracks": get("/api/tracks".to_owned()).await["items"],
            "album": album,
            "app": songs,
        })
    }

    async fn views(&self) -> [Value; 2] {
        [self.view(&self.ada).await, self.view(&self.bruno).await]
    }

    /// How a scan of `folder`, or of the whole music folder if empty, ends, with the tracks it found
    /// new, changed or moved, and missing (a scan that stops at once counts none).
    async fn scan(&self, folder: &str) -> Value {
        let path = "/api/library/scan";
        let body = Some(json!({ "folder": folder }));
        let (status, started) = send(&self.app, &self.ada.web, M::POST, path, body).await;
        assert_eq!(status, 202, "{started}");
        let begin = Instant::now();
        loop {
            let (_, state) = send(&self.app, &self.ada.web, M::GET, path, None).await;
            if state["running"].is_null() && state["last"]["id"] == started["job_id"] {
                let (last, n) = (&state["last"], &state["last"]["counters"]);
                let [new, changed, missing] = ["added", "changed", "removed"]
                    .map(|c| n[format!("tracks_{c}")].as_i64().unwrap_or(0));
                return json!([last["state"], new, changed, missing]);
            }
            assert!(begin.elapsed() < Duration::from_secs(20), "{state}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The status of the confirmation of `reader` that the missing tracks were removed.
    async fn confirm(&self, reader: &Reader) -> u16 {
        let path = "/api/admin/library/confirm-removal";
        send(&self.app, &reader.web, M::POST, path, None).await.0
    }
}

/// The stars, the favorite, whether it is disabled and the plays of each entry of the playlist of
/// `view`; null when its track is not available.
fn marks(view: &Value) -> Value {
    let entries = view["playlist"].as_array().unwrap().iter();
    entries
        .map(|e| match &e["track"] {
            Value::Null => Value::Null,
            t => json!([t["rating"], t["favorite"], t["disabled"], t["plays"]]),
        })
        .collect()
}

/// The position and the track id of each entry of the playlist of `view`.
fn places(view: &Value) -> Value {
    let entries = view["playlist"].as_array().unwrap().iter();
    entries
        .map(|e| json!([e["position"], e["track_id"]]))
        .collect()
}

/// How many tracks of `view` have stars, plays or a favorite of the user.
fn known(view: &Value) -> usize {
    let tracks = view["tracks"].as_array().unwrap().iter();
    tracks
        .filter(|t| t["rating"] != Value::Null || t["favorite"] == true || t["plays"] != 0)
        .count()
}

#[tokio::test]
async fn ids_order_and_personal_data_are_as_before_once_the_files_are_back() {
    let f = Fixture::new().await;
    let before = f.views().await;
    let (one, two) = (json!([5, true, false, 2]), json!([3, false, false, 0]));
    let ada = json!([one, two, one, [null, false, false, 1]]);
    let (one, two) = (json!([1, false, false, 0]), json!([null, true, false, 3]));
    let bruno = json!([one, two, one, [2, false, true, 0]]);
    assert_eq!([marks(&before[0]), marks(&before[1])], [ada, bruno]);
    let music = f.app.music_dir();
    let away = f.app.data_dir().join("away");
    let stopped = json!(["failed", 0, 0, 0]);

    // The folder is gone, then it is an empty mount point.
    fs::rename(&music, &away).unwrap();
    assert_eq!(f.scan("").await, stopped);
    fs::create_dir(&music).unwrap();
    assert_eq!(f.scan("").await, stopped);
    fs::remove_dir(&music).unwrap();
    fs::rename(&away, &music).unwrap();
    assert_eq!(f.views().await, before);

    // Three tracks of eight are gone, more than a quarter: also a scan of their folder stops.
    let album = music.join("Archive/First");
    fs::rename(&album, &away).unwrap();
    assert_eq!(f.scan("Archive").await, stopped);
    // Only an admin confirms, and for the next full scan: that of a folder still stops.
    assert_eq!(f.confirm(&f.bruno).await, 403);
    assert_eq!(f.scan("").await, stopped);
    assert_eq!(f.confirm(&f.ada).await, 204);
    assert_eq!(f.scan("Archive").await, stopped);
    assert_eq!(f.views().await, before);
    assert_eq!(f.scan("").await, json!(["done", 0, 0, 3]));
    let during = f.views().await;
    assert!(during[0] != before[0] && during[1] != before[1]);

    // The album comes back under another name.
    let moved = music.join("Archive/First (2020)");
    fs::rename(&away, &moved).unwrap();
    assert_eq!(f.scan("").await, json!(["done", 0, 3, 0]));
    assert_eq!(f.views().await, before);

    // The confirmation was for one scan: the next loss stops it again.
    fs::rename(&moved, &away).unwrap();
    assert_eq!(f.scan("").await, stopped);
    assert_eq!(f.views().await, before);
    f.app.stop().await;
}

#[tokio::test]
async fn a_reader_sees_missing_tracks_in_their_place_and_only_their_own_data() {
    let f = Fixture::new().await;
    let before = f.view(&f.bruno).await;
    let album = f.app.music_dir().join("Archive/First");
    let away = f.app.data_dir().join("away");
    fs::rename(&album, &away).unwrap();
    assert_eq!(f.confirm(&f.ada).await, 204);
    assert_eq!(f.scan("").await, json!(["done", 0, 0, 3]));

    // The web keeps the place of each track; an app gets the songs that are there.
    let song = &before["app"][3][0];
    let ada = json!([null, false, false, 1]);
    let bruno = json!([2, false, true, 0]);
    for (reader, own) in [(&f.ada, &ada), (&f.bruno, &bruno)] {
        let view = f.view(reader).await;
        assert_eq!(places(&view), places(&before));
        assert_eq!(marks(&view), json!([null, null, null, own]));
        assert_eq!(view["app"], json!([[song, own[0], null, own[3]]]));
    }

    // Once the scan has deleted them, the same files are new tracks that nobody rated or played:
    // the playlist does not find them again.
    sqlx::query("UPDATE tracks SET missing_since = 1 WHERE missing_since IS NOT NULL")
        .execute(f.app.db.write())
        .await
        .unwrap();
    assert_eq!(f.scan("").await, json!(["done", 0, 0, 0]));
    fs::rename(&away, &album).unwrap();
    assert_eq!(f.scan("").await, json!(["done", 3, 0, 0]));
    let after = f.view(&f.bruno).await;
    assert_eq!(places(&after), places(&before));
    assert_eq!(marks(&after), json!([null, null, null, bruno]));
    assert_eq!((known(&before), known(&after)), (4, 1));
    f.app.stop().await;
}
