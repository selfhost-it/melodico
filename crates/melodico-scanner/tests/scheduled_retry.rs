//! Scheduled music writes depend only on the music root.
mod common;

use common::{Lib, tags};
use melodico_core::{
    collection,
    jobs::{Jobs, Trigger},
    settings::{
        self,
        storage::{Category, Destination},
    },
};
use melodico_scanner::{KIND, job, portable, sync::recovery};
use std::time::Duration;

async fn scan(lib: &Lib, jobs: &Jobs, trigger: Trigger) -> job::Run {
    let mut events = lib.events.subscribe();
    let id = jobs.start(KIND, trigger).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while events.recv().await.unwrap().name != "job.finished" {}
    })
    .await
    .unwrap();
    let run = job::admin_state(&lib.db).await.unwrap().last.unwrap();
    assert_eq!(run.id, id);
    assert_eq!(run.state, "failed");
    assert!(run.audiobooks_refusal.is_some());
    run
}

#[tokio::test]
async fn scheduled_music_writes_recover_even_with_unmounted_audiobooks() {
    let lib = Lib::new().await;
    lib.add("A/01.flac", 440, 1, &tags("Song", "Lena Varo", "Neve"));
    lib.add("B/01.flac", 550, 1, &tags("Other", "Lena Varo", "Other"));
    lib.scan().await;
    settings::save(
        &lib.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    let album = lib
        .count("SELECT album_id FROM tracks WHERE path='A/01.flac'")
        .await;
    let mut tx = lib.db.begin_write().await.unwrap();
    let mut state = portable::current(&mut tx, album).await.unwrap();
    state.pending = true;
    portable::save(&mut tx, album, &state).await.unwrap();
    tx.commit().await.unwrap();

    let work = job::with_storage(
        lib.db.clone(),
        lib.events.clone(),
        Some(lib.root.clone()),
        Some((lib.path("../books"), "ffprobe".into())),
        Some(lib.data_dir()),
    );
    let jobs = Jobs::new(lib.db.clone(), lib.events.clone(), [(KIND, work)])
        .await
        .unwrap();
    let document = lib.path("A").join(collection::FILE_NAME);

    scan(&lib, &jobs, Trigger::User(1)).await;
    assert!(!document.exists());

    // A remains writable, but the missing half of the library trips the music guard.
    lib.rename("B", "../offline");
    let refused = scan(&lib, &jobs, Trigger::Schedule).await;
    assert!(refused.music_refusal.is_some());
    assert!(!document.exists());
    assert_eq!(recovery::pending(&lib.db).await.unwrap(), [album]);

    lib.rename("../offline", "B");
    let attempted = scan(&lib, &jobs, Trigger::Schedule).await;
    assert!(attempted.music_refusal.is_none());
    let saved = collection::read_album(&std::fs::read(document).unwrap()).unwrap();
    assert_eq!(saved["tracks"][0]["title"]["value"], "Song");
    assert_eq!(recovery::pending(&lib.db).await.unwrap(), Vec::<i64>::new());
}
