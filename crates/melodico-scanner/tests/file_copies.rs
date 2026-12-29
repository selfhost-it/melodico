//! Candidate copies use catalog identity only. Bytes outside the samples may differ.
mod common;

use common::{Lib, tags};
use melodico_core::library::health::HealthQuery;
use melodico_core::library::health::copies::{groups, tracks};
use melodico_scanner::tags::read;
use std::fs;

#[tokio::test]
async fn copies_with_different_tags_are_playable_and_follow_moves_and_absence() {
    let lib = Lib::new().await;
    lib.add("A/one.flac", 440, 8, &tags("First", "Artist", "Album"));
    let mut bytes = fs::read(lib.path("A/one.flac")).unwrap();
    // Change the title in the leading tag only, preserving size and every sampled block.
    let p = bytes[..bytes.len() / 4]
        .windows(5)
        .position(|w| w == b"First")
        .unwrap();
    bytes[p..p + 5].copy_from_slice(b"Other");
    fs::create_dir(lib.path("B")).unwrap();
    fs::write(lib.path("B/two.flac"), bytes).unwrap();
    for (path, title) in [("A/one.flac", "First"), ("B/two.flac", "Other")] {
        let audio = read(&lib.path(path)).unwrap();
        assert_eq!(audio.title, title);
        assert!(audio.audio.duration_ms > 0);
    }
    // Same title but different samples. Also leaves enough tracks for a real one-file loss.
    lib.add("A/three.flac", 482, 1, &tags("First", "Artist", "Album"));
    lib.add("A/four.flac", 490, 1, &tags("First", "Artist", "Album"));
    assert_eq!(lib.scan().await.added, 4);
    let list = groups(&lib.db, &HealthQuery::default()).await.unwrap();
    assert_eq!((list.total, list.files), (1, 2));
    let detail = tracks(&lib.db, list.items[0].id, &HealthQuery::default())
        .await
        .unwrap();
    assert_ne!(detail.items[0].title, detail.items[1].title);
    assert_ne!(detail.items[0].album_id, detail.items[1].album_id);
    let id = lib.id("B/two.flac").await;
    lib.rename("B/two.flac", "C/two.flac");
    assert_eq!(lib.scan().await.moved, 1);
    assert_eq!(lib.id("C/two.flac").await, id);
    assert_eq!(
        groups(&lib.db, &HealthQuery::default())
            .await
            .unwrap()
            .files,
        2
    );
    fs::remove_file(lib.path("C/two.flac")).unwrap();
    assert_eq!(lib.scan().await.missing, 1);
    assert_eq!(
        groups(&lib.db, &HealthQuery::default())
            .await
            .unwrap()
            .total,
        0
    );
}
