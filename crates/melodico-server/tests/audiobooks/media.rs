use std::{fs, path::Path, time::Duration};

use axum::{Router, body::Body, http::Request};
use melodico_core::jobs::{Jobs, Trigger};
use melodico_scanner::{covers, job};
use synthlib::format::{self, Tone};

use crate::{
    common::{Launch, TestApp},
    fixture::{get, send},
};

fn encode(codec: &str, path: &Path) {
    let tone = Tone {
        frequency: 440,
        seconds: 1,
    };
    format::encode(format::by_name(codec).unwrap(), tone, path).unwrap();
}

async fn scanned(build: impl FnOnce(&Path)) -> (TestApp, Router, String) {
    let app = TestApp::in_process(Launch {
        audiobooks: true,
        ..Launch::default()
    })
    .await;
    let root = app.state.audiobooks_dir.clone().unwrap();
    fs::create_dir(&root).unwrap();
    build(&root);
    let (user, _) = app.user("ada", "user").await;
    let cookie = app.cookie(user, None, None).await;
    let work = job::with_audiobooks(
        app.db.clone(),
        app.events.clone(),
        None,
        Some((root, "ffprobe".into())),
    );
    let jobs = Jobs::new(app.db.clone(), app.events.clone(), [(job::KIND, work)])
        .await
        .unwrap();
    let mut events = app.events.subscribe();
    jobs.start(job::KIND, Trigger::User(user)).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while events.recv().await.unwrap().name != "job.finished" {}
    })
    .await
    .unwrap();
    let run = job::state(&app.db).await.unwrap().last.unwrap();
    assert_eq!(run.state, "done", "{:?}", run.error);
    let router = melodico_server::app(app.state.clone());
    (app, router, cookie)
}

#[tokio::test]
async fn cards_include_the_scanned_cover_color_and_its_ambient_variant() {
    let (app, router, cookie) = scanned(|root| {
        encode("flac-16-44", &root.join("chapter.flac"));
        synthlib::image::write("#ffffff", &root.join("cover.jpg")).unwrap();
        let other = root.join("Other");
        fs::create_dir(&other).unwrap();
        encode("flac-16-44", &other.join("other.flac"));
    })
    .await;
    let detail = get(&router, &cookie, "/api/audiobooks/1").await;
    let book = &detail["book"];
    let color = book["dominant_color"].as_str().unwrap();
    let ambient = melodico_core::color::ambient_hex(color).unwrap();
    assert_ne!(ambient, color);
    assert_eq!(book["ambient_color"], ambient);
    let list = get(&router, &cookie, "/api/audiobooks").await;
    assert!(list["items"].as_array().unwrap().contains(book));
    let other = get(&router, &cookie, "/api/audiobooks/2").await;
    for field in ["dominant_color", "ambient_color"] {
        assert_eq!(other["book"].get(field), Some(&serde_json::Value::Null));
    }
    app.stop().await;
}

#[tokio::test]
async fn unplayable_matches_each_scanned_codec_inside_mp4_and_ogg() {
    let cases = [
        ("alac", "1.m4a", "aac"),
        ("aac", "2.m4a", "alac"),
        ("opus", "3.ogg", "vorbis"),
        ("vorbis", "4.ogg", "opus"),
    ];
    let (app, router, cookie) = scanned(|root| {
        for (codec, name, _) in cases {
            encode(codec, &root.join(name));
        }
    })
    .await;
    for (codec, name, other) in cases {
        let (book, file, stored): (i64, i64, String) =
            sqlx::query_as("SELECT book_id,id,codec FROM audiobook_files WHERE path=?")
                .bind(name)
                .fetch_one(app.db.read())
                .await
                .unwrap();
        assert_eq!(stored, codec);
        for (unsupported, profile) in [(codec, "mp3_320"), (other, "original")] {
            let url =
                format!("/api/audiobooks/{book}/files/{file}/stream?unplayable={unsupported}");
            let request = Request::head(url)
                .header("cookie", &cookie)
                .body(Body::empty())
                .unwrap();
            let (headers, _) = send(&router, request, 200).await;
            assert_eq!(
                headers["x-melodico-stream"], profile,
                "{name} / {unsupported}"
            );
        }
    }
    app.stop().await;
}

#[tokio::test]
async fn embedded_ape_and_wavpack_covers_use_the_open_file() {
    let cases = [
        ("ape", "Book/1.ape", "#ff9966"),
        ("wavpack", "Tales/1.wv", "#1199cc"),
    ];
    let (app, router, cookie) = scanned(|root| {
        for (codec, name, color) in cases {
            let path = root.join(name);
            fs::create_dir(path.parent().unwrap()).unwrap();
            encode(codec, &path);
            let jpeg = synthlib::image::jpeg(color, &path).unwrap();
            synthlib::tags::write(&path, &synthlib::catalog::Tags::default(), Some(jpeg)).unwrap();
        }
    })
    .await;
    for (_, name, _) in cases {
        let (book, hash): (i64, String) = sqlx::query_as(
            "SELECT id,cover_hash FROM audiobooks WHERE cover_source='embedded' AND cover_ref=?",
        )
        .bind(name)
        .fetch_one(app.db.read())
        .await
        .unwrap();
        let url = format!("/api/audiobooks/{book}/cover?size=64");
        let request = Request::get(url)
            .header("cookie", &cookie)
            .body(Body::empty())
            .unwrap();
        let (headers, bytes) = send(&router, request, 200).await;
        assert_eq!(headers["content-type"], "image/webp");
        assert_eq!(image::load_from_memory(&bytes).unwrap().width(), 64);

        let path = app.state.audiobooks_dir.as_ref().unwrap().join(name);
        let file = fs::File::open(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(covers::hash(&covers::embedded_from(file).unwrap()), hash);
    }
    app.stop().await;
}

#[tokio::test]
async fn imported_cover_has_priority_and_requires_a_numeric_reference_and_matching_hash() {
    let (app, router, cookie) = crate::fixture::start().await;
    let dir = app.data_dir().join("openlibrary/covers");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("5.jpg");
    synthlib::image::write("#1199cc", &file).unwrap();
    let hash = covers::hash_file(&file).unwrap();
    for (reference, expected, status) in [
        ("../covers/5", &hash[..], 404),
        ("5", "wrong", 404),
        ("5", &hash[..], 200),
    ] {
        sqlx::query("UPDATE audiobooks SET override_values=json_object('cover_ref',?,'cover_hash',?) WHERE id=1").bind(reference).bind(expected).execute(app.db.write()).await.unwrap();
        let card = melodico_core::audiobooks::detail(&app.db, 1, 1)
            .await
            .unwrap()
            .book;
        assert_eq!(card.cover_hash.as_deref(), Some(expected));
        let req = Request::get("/api/audiobooks/1/cover?size=64")
            .header("cookie", &cookie)
            .body(Body::empty())
            .unwrap();
        let (headers, _) = send(&router, req, status).await;
        if status == 200 {
            assert_eq!(headers["content-type"], "image/webp");
        }
    }
    app.stop().await;
}
