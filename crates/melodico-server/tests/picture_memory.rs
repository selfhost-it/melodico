//! Many requests at once for pictures of artists that the cache lacks: each waits for its turn
//! without its source in memory. The peak RSS is measured in a child process (Linux) with the
//! thresholds of the allocator that every install sets, so a source freed leaves the RSS at once.

mod common;

use std::io::Cursor;
use std::process::Command;

use common::TestApp;
use image::{ImageFormat, Rgb, RgbImage};

const ARTISTS: u8 = 8;
/// The size of each source, near the 10 MiB of the largest one the archive takes.
const SOURCE: usize = 8 << 20;
/// The most the peak RSS may grow: the sources of all the requests together are 576 MiB.
const LIMIT_MIB: u64 = 150;

/// The peak RSS of the process since it was last reset, in KiB.
fn peak_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

/// The artists 1 to [`ARTISTS`], each with a picture in the Deezer archive: a JPEG of 1000×1000 and
/// a filler of its own up to [`SOURCE`] bytes.
async fn artists(app: &TestApp) {
    let dir = app.data_dir().join("deezer/artists");
    std::fs::create_dir_all(&dir).unwrap();
    let mut picture = Cursor::new(Vec::new());
    RgbImage::from_pixel(1000, 1000, Rgb([30, 90, 160]))
        .write_to(&mut picture, ImageFormat::Jpeg)
        .unwrap();
    for id in 1..=ARTISTS {
        let mut jpeg = picture.get_ref().clone();
        jpeg.resize(SOURCE - 2, id);
        jpeg.extend([0xFF, 0xD9]);
        std::fs::write(dir.join(format!("{id}.jpg")), jpeg).unwrap();
        let url = format!("http://127.0.0.1:9/{id}.jpg");
        let raw = serde_json::json!({"id": id, "name": "Artist", "picture_xl": url});
        std::fs::write(dir.join(format!("{id}.json")), raw.to_string()).unwrap();
        sqlx::query(
            "INSERT INTO artists (id, name, sort_name, name_norm, image_ref)
             VALUES (?1, 'Artist ' || ?1, 'Artist ' || ?1, 'artist ' || ?1, ?1)",
        )
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    }
}

#[test]
fn pictures_that_wait_for_their_turn_are_not_in_memory() {
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["measure", "--exact", "--ignored", "--nocapture"])
        .env(
            "GLIBC_TUNABLES",
            "glibc.malloc.mmap_threshold=1048576:glibc.malloc.trim_threshold=1048576",
        )
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&child.stdout);
    let err = String::from_utf8_lossy(&child.stderr);
    assert!(child.status.success(), "{out}{err}");
    let grown = out
        .split_once("growth_mib=")
        .and_then(|(_, rest)| rest.split_whitespace().next()?.parse::<u64>().ok())
        .expect("the child prints the growth");
    eprintln!("72 pictures of 8 MiB at once: peak RSS grew by {grown} MiB");
    assert!(grown < LIMIT_MIB, "peak RSS grew by {grown} MiB");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "run by pictures_that_wait_for_their_turn_are_not_in_memory"]
async fn measure() {
    let app = TestApp::start().await;
    artists(&app).await;
    let (_, client) = app.user("anna", "admin").await;
    let (_, key) = app.app_key(&client).await;
    let mut urls = Vec::new();
    for id in 1..=ARTISTS {
        for size in [64, 128, 256] {
            urls.extend([
                app.url(&format!("/api/images/artist/{id}?size={size}")),
                app.url(&format!("/api/deezer/artists/{id}/picture?size={size}")),
                app.url(&format!(
                    "/rest/getCoverArt?v=1.16.1&c=test&apiKey={key}&id=ar-{id}&size={size}"
                )),
            ]);
        }
    }

    // The peak starts again from the memory in use now.
    std::fs::write("/proc/self/clear_refs", "5").unwrap();
    let before = peak_kib();
    let requests: Vec<_> = urls
        .into_iter()
        .map(|url| tokio::spawn(client.get(url).send()))
        .collect();
    for request in requests {
        let response = request.await.unwrap().unwrap();
        assert_eq!(response.status(), 200);
        let kind = response.headers()["content-type"].to_str().unwrap();
        assert!(kind.starts_with("image/"), "{kind}");
    }
    println!("growth_mib={}", (peak_kib() - before) / 1024);
    app.stop().await;
}
