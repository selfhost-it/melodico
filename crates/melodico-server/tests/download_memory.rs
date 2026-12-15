//! The ZIP of a 2 GiB album keeps the memory of the server flat. Its files are sparse, so
//! the test writes nearly nothing to disk; it measures the peak RSS of the process (Linux).

mod common;

use std::fmt::Write as _;

use common::TestApp;

const TRACKS: u64 = 8;
/// 256 MiB each: 2 GiB in all.
const SIZE: u64 = 256 << 20;
/// The most the peak RSS may grow while the ZIP is sent.
const LIMIT_MIB: u64 = 64;

/// The peak RSS of the process so far, in KiB.
fn peak_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

/// The album 1, "Big", with [`TRACKS`] sparse files of [`SIZE`] bytes.
async fn big_album(app: &TestApp) {
    let folder = app.music_dir().join("Big");
    std::fs::create_dir_all(&folder).unwrap();
    let mut sql = String::from(
        "INSERT INTO folders (id, path, parent_id, name, mtime) VALUES (1, 'Big', NULL, 'Big', 0);
         INSERT INTO albums (id, folder_id, title, sort_title, track_count, disc_count, added_at)
             VALUES (1, 1, 'Big', 'big', 8, 1, 0);",
    );
    for n in 1..=TRACKS {
        let file = std::fs::File::create(folder.join(format!("{n:02}.flac"))).unwrap();
        file.set_len(SIZE).unwrap();
        write!(
            sql,
            "INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint,
                                 track_no, title, sort_title, codec, container, is_lossless,
                                 is_hires)
                 VALUES ({n}, 1, 1, 'Big/{n:02}.flac', {SIZE}, 0, 'fp{n}', {n}, 'Track {n}',
                         'track {n}', 'flac', 'flac', 1, 0);"
        )
        .unwrap();
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(app.db.write())
        .await
        .unwrap();
}

#[tokio::test]
async fn the_zip_of_a_2_gib_album_stays_within_its_memory() {
    let app = TestApp::start().await;
    big_album(&app).await;
    let (_, client) = app.user("anna", "user").await;

    let before = peak_kib();
    let mut response = client
        .get(app.url("/api/albums/1/download"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let (mut sent, mut tail) = (0, Vec::new());
    while let Some(chunk) = response.chunk().await.unwrap() {
        sent += chunk.len() as u64;
        tail.extend_from_slice(&chunk);
        tail.drain(..tail.len().saturating_sub(22));
    }
    let grown = (peak_kib() - before) / 1024;
    eprintln!("ZIP of {sent} bytes; peak RSS grew by {grown} MiB");
    assert!(sent > TRACKS * SIZE, "{sent} bytes");
    // The end of the central directory closes a whole ZIP.
    assert!(tail.starts_with(b"PK\x05\x06"), "{tail:?}");
    assert!(grown < LIMIT_MIB, "peak RSS grew by {grown} MiB");
    app.stop().await;
}
