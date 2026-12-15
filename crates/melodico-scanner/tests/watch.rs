//! The file watcher.

mod common;

use std::time::{Duration, Instant};

use common::{Lib, tags};
use melodico_core::jobs::Jobs;
use melodico_scanner::KIND;
use melodico_scanner::watch::{self, State, Status, Watcher};

async fn jobs(lib: &Lib) -> Jobs {
    let work =
        melodico_scanner::job::job(lib.db.clone(), lib.events.clone(), Some(lib.root.clone()));
    Jobs::new(lib.db.clone(), lib.events.clone(), [(KIND, work)])
        .await
        .unwrap()
}

#[tokio::test]
async fn an_album_added_to_the_watched_folder_appears_within_5_seconds() {
    let lib = Lib::new().await;
    std::fs::create_dir_all(&lib.root).unwrap();
    let watcher = Watcher::start(lib.root.clone(), jobs(&lib).await)
        .await
        .unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let watching = tokio::spawn(watcher.run(async {
        let _ = stopped.await;
    }));
    let added = Instant::now();
    lib.add("Neve/01.flac", 440, 1, &tags("Uno", "Lena Varo", "Neve"));
    lib.add("Neve/02.flac", 550, 1, &tags("Due", "Lena Varo", "Neve"));
    while lib.count("SELECT count(*) FROM tracks").await < 2 {
        assert!(
            added.elapsed() < Duration::from_secs(5),
            "no album after 5 s"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let albums = "SELECT count(*) FROM albums WHERE title = 'Neve'";
    assert_eq!(lib.count(albums).await, 1);
    let watcher_scans = "SELECT count(*) FROM jobs WHERE triggered_by = 'watcher'";
    assert!(lib.count(watcher_scans).await >= 1);
    stop.send(()).unwrap();
    watching.await.unwrap();
}

#[tokio::test]
async fn the_setting_turns_the_watcher_off() {
    let lib = Lib::new().await;
    lib.exec("INSERT INTO settings (key, value) VALUES ('scan.watch', 'false')")
        .await;
    let status = Status::default();
    let watching = watch::run(
        lib.db.clone(),
        jobs(&lib).await,
        lib.root.clone(),
        status.clone(),
        std::future::pending(),
    );
    tokio::time::timeout(Duration::from_secs(1), watching)
        .await
        .expect("no watcher");
    assert_eq!(status.get(), State::Off);
}

#[tokio::test]
async fn the_status_tells_whether_the_watcher_runs() {
    let lib = Lib::new().await;
    let status = Status::default();
    let missing = lib.root.join("not-there");
    let failed = watch::run(
        lib.db.clone(),
        jobs(&lib).await,
        missing,
        status.clone(),
        std::future::pending(),
    );
    tokio::time::timeout(Duration::from_secs(5), failed)
        .await
        .expect("a watcher without its folder");
    assert_eq!(status.get(), State::Failed);

    std::fs::create_dir_all(&lib.root).unwrap();
    let status = Status::default();
    assert_eq!(status.get(), State::Starting);
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let watching = tokio::spawn(watch::run(
        lib.db.clone(),
        jobs(&lib).await,
        lib.root.clone(),
        status.clone(),
        async {
            let _ = stopped.await;
        },
    ));
    let started = Instant::now();
    while status.get() != State::Running {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            status.get()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    stop.send(()).unwrap();
    watching.await.unwrap();
}
