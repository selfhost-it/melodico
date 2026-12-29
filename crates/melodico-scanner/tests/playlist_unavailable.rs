//! A playlist occurrence outlives the recording and its artist.
mod common;

use common::{Lib, tags};
use melodico_core::playlists;

#[tokio::test]
async fn a_full_scan_resolves_a_return_and_remembers_a_purge() {
    let lib = Lib::new().await;
    lib.exec("INSERT INTO users (id, username, display_name) VALUES (1, 'ada', 'Ada')")
        .await;
    for n in 0..5 {
        lib.add(
            &format!("A/{n}.flac"),
            300 + 10 * n,
            1,
            &tags(&format!("T{n}"), &format!("Artist {n}"), "A"),
        );
    }
    lib.scan().await;
    let track = lib.count("SELECT id FROM tracks WHERE title='T0'").await;
    let list = playlists::create(&lib.db, 1, "Road", "").await.unwrap();
    playlists::add(&lib.db, 1, list, &[track, track], None)
        .await
        .unwrap();
    let count = || async { playlists::list(&lib.db, 1).await.unwrap()[0].unavailable_count };
    let file = lib.path("A/0.flac");
    let bytes = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(lib.scan().await.missing, 1);
    assert_eq!(count().await, Some(2));
    std::fs::write(&file, &bytes).unwrap();
    lib.scan().await;
    assert_eq!(count().await, Some(0));
    lib.exec("INSERT INTO settings (key, value) VALUES ('scan.missing_days', '0')")
        .await;
    std::fs::remove_file(&file).unwrap();
    assert_eq!(lib.scan().await.removed, 1);
    std::fs::write(file, bytes).unwrap();
    lib.scan().await;
    assert_eq!(count().await, Some(2));
    let unavailable = playlists::unavailable(&lib.db, 1, list, 0, 50)
        .await
        .unwrap();
    for row in unavailable {
        let saved = row.unavailable.unwrap();
        assert!(saved.removed);
        assert_eq!(saved.title.as_deref(), Some("T0"));
        assert_eq!(saved.artist.as_deref(), Some("Artist 0"));
    }
}
