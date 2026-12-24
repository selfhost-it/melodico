mod profile;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use image::{ImageFormat, Rgb, RgbImage};
use melodico_core::db::Db;
use melodico_core::events::{Audience, CAPACITY, Event, Events};
use melodico_core::playlists::{self, AlbumCover};
use melodico_scanner::covers;
use serde_json::json;
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tokio::time::{advance, pause, resume, sleep, timeout};
use tokio_util::sync::CancellationToken;

use super::{COVERS_DIR, Collages, Pending, Worker, save, scan_ended, sweep};
use profile::Phase;

#[test]
fn a_cover_is_saved_under_its_hash() {
    let dir = tempfile::tempdir().unwrap();
    let cover = save(&dir.path().join(COVERS_DIR), b"jpeg").unwrap();
    assert_eq!(cover.reference, format!("{}.jpg", cover.hash));
    let path = dir.path().join(COVERS_DIR).join(&cover.reference);
    assert_eq!(std::fs::read(path).unwrap(), b"jpeg");
    // The same image again: the same file.
    assert_eq!(save(&dir.path().join(COVERS_DIR), b"jpeg").unwrap(), cover);
}

#[test]
fn the_sweep_removes_old_files_no_playlist_uses() {
    let dir = tempfile::tempdir().unwrap();
    let old = SystemTime::now() - Duration::from_secs(3600);
    for (name, age) in [
        ("used.jpg", Some(old)),
        ("unused.jpg", Some(old)),
        ("young.jpg", None),
    ] {
        let file = File::create(dir.path().join(name)).unwrap();
        if let Some(time) = age {
            file.set_modified(time).unwrap();
        }
    }
    let used = BTreeSet::from(["used.jpg".to_owned()]);
    sweep(dir.path(), &used).unwrap();
    let mut left: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["used.jpg", "young.jpg"]);
    // A folder not made yet is no error.
    sweep(&dir.path().join("none"), &used).unwrap();
}

#[test]
fn only_the_end_of_a_scan_asks_for_every_collage() {
    let event = |name, data: &str| Event {
        name,
        data: data.into(),
        audience: Audience::All,
    };
    assert!(scan_ended(&event(
        "job.finished",
        r#"{"kind":"scan","state":"done"}"#
    )));
    assert!(!scan_ended(&event("job.finished", r#"{"kind":"backup"}"#)));
    assert!(!scan_ended(&event("job.progress", r#"{"kind":"scan"}"#)));
}

/// Generate one distinct, reproducible folder cover per album. No audio files are read.
fn source(dir: &Path, album: u8, side: u32) -> AlbumCover {
    let mut seed = u32::from(album);
    let image = RgbImage::from_fn(side + side / 4, side, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [_, r, g, b] = seed.to_le_bytes();
        Rgb([r, g, b])
    });
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png).unwrap();
    let reference = format!("source-{album}.png");
    fs::write(dir.join(&reference), out.get_ref()).unwrap();
    AlbumCover {
        album_id: album.into(),
        source: "folder".into(),
        reference,
        hash: covers::hash(out.get_ref()),
    }
}

async fn library(dir: &Path) -> Db {
    let db = Db::open(dir).await.unwrap();
    let cover = source(dir, 1, 64);
    sqlx::raw_sql(
        "INSERT INTO users (id, username, display_name) VALUES (1,'anna','Anna');
         INSERT INTO folders (id, path, name, mtime) VALUES (1,'A','A',0);
         INSERT INTO albums (id, folder_id, title, sort_title) VALUES (1,1,'A','A');
         INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint,
                             title, sort_title, codec, container, is_lossless, is_hires)
             VALUES (1,1,1,'A/01.flac',1,0,'fp1','One','One','flac','flac',1,0);
         INSERT INTO playlists (id, owner_id, name) VALUES (1,1,'One'),(2,1,'Two'),(3,1,'Three');
         INSERT INTO playlist_tracks (playlist_id, position, track_id) VALUES (1,0,1),(2,0,1),(3,0,1);
         INSERT INTO playlist_covers (id, playlist_id, user_id, source, file, hash)
             VALUES (1,2,1,'upload','chosen.jpg','chosen')",
    )
    .execute(db.write())
    .await
    .unwrap();
    sqlx::query("UPDATE albums SET cover_source='folder', cover_ref=?, cover_hash=?")
        .bind(cover.reference)
        .bind(cover.hash)
        .execute(db.write())
        .await
        .unwrap();
    db
}

const WAIT: Duration = Duration::from_secs(30);

async fn changed(events: &mut Receiver<Event>) {
    let event = timeout(WAIT, events.recv()).await.unwrap().unwrap();
    assert_eq!(event.name, "playlist.changed");
    assert_eq!(event.audience, Audience::User(1));
    assert_eq!(event.data.as_ref(), r#"{"id":1}"#);
}

async fn saved_file(folder: &Path) -> PathBuf {
    loop {
        if let Ok(files) = fs::read_dir(folder) {
            for file in files {
                let path = file.unwrap().path();
                if path.extension().is_some_and(|ext| ext == "jpg") {
                    return path;
                }
            }
        }
        sleep(Duration::from_millis(10)).await;
    }
}

async fn exercise_worker(measure: bool) {
    let dir = tempfile::tempdir().unwrap();
    let db = library(dir.path()).await;
    let events = Events::default();
    let mut changes = events.subscribe();
    let stop = CancellationToken::new();

    // Hold the only writer. Startup can render the first collage but cannot publish it yet.
    let mut tx = db.begin_write().await.unwrap();
    let phase = measure.then(Phase::start);
    let collages = Collages::start(
        db.clone(),
        events.clone(),
        dir.path(),
        Some(dir.path().into()),
        stop.clone(),
    );
    let folder = dir.path().join(COVERS_DIR);
    let file = timeout(WAIT, saved_file(&folder)).await.unwrap();
    if let Some(phase) = phase {
        phase.report("startup");
    }
    let hash = covers::hash(&fs::read(file).unwrap());
    println!("startup_hash={hash}");

    // Edit the in-flight ID, select an upload and remove the last playlist in the same round.
    sqlx::raw_sql(
        "DELETE FROM playlist_tracks WHERE playlist_id=1;
         UPDATE playlists SET cover_kind='upload', cover_id=1, cover_hash='chosen',
                              cover_ref='chosen.jpg' WHERE id=2;
         DELETE FROM playlists WHERE id=3",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let phase = measure.then(Phase::start);
    let requests = if measure { 1_000_000 } else { 1_000 };
    for _ in 0..requests {
        collages.schedule(1);
    }
    collages.schedule(2);
    collages.schedule(3);
    tx.commit().await.unwrap();
    changed(&mut changes).await; // startup
    changed(&mut changes).await; // removal of the last track
    if let Some(phase) = phase {
        phase.report("burst");
    }
    assert!(playlists::cover(&db, 1, 1).await.unwrap().is_none());
    assert_eq!(
        playlists::cover(&db, 1, 2).await.unwrap().unwrap().hash,
        "chosen"
    );
    assert!(matches!(
        playlists::cover(&db, 1, 3).await,
        Err(playlists::Error::NotFound)
    ));

    drop(changes);
    refreshes(&db, &events, &folder, &hash, measure).await;

    // Stop with a pending change. The worker must release its event sender.
    playlists::set_collage(&db, 1, None).await.unwrap();
    let phase = measure.then(Phase::start);
    let mut changes = events.subscribe();
    collages.schedule(1);
    stop.cancel();
    drop(events);
    assert!(matches!(
        timeout(WAIT, changes.recv()).await.unwrap(),
        Err(RecvError::Closed)
    ));
    if let Some(phase) = phase {
        phase.report("shutdown");
        profile::idle().await;
    }
    assert!(playlists::cover(&db, 1, 1).await.unwrap().is_none());
}

async fn refreshes(db: &Db, events: &Events, folder: &Path, hash: &str, measure: bool) {
    // No explicit schedule. The scan must discover the restored track. Then leave the
    // inputs alone and clear the published cover to observe two checks of the cached file.
    playlists::add(db, 1, 1, &[1], None).await.unwrap();
    for trigger in ["scan", "midnight", "lag"] {
        playlists::set_collage(db, 1, None).await.unwrap();
        let phase = measure.then(Phase::start);
        match trigger {
            "scan" => events.publish("job.finished", Audience::All, &json!({"kind":"scan"})),
            "midnight" => {
                // Expire the local-midnight timer without changing the system clock.
                pause();
                advance(Duration::from_hours(26)).await;
                resume();
            }
            _ => {
                // The runtime has one thread, so the subscriber must miss at least one.
                for _ in 0..=CAPACITY {
                    events.publish("job.progress", Audience::All, &());
                }
            }
        }
        let mut changes = events.subscribe();
        changed(&mut changes).await;
        if let Some(phase) = phase {
            phase.report(trigger);
        }
        let current = playlists::cover(db, 1, 1).await.unwrap().unwrap();
        assert_eq!(current.hash, hash);
        assert_eq!(
            covers::hash(&fs::read(folder.join(current.reference)).unwrap()),
            hash
        );
    }
}

#[tokio::test]
async fn changes_while_rendering_and_full_refreshes_reach_the_final_cover() {
    exercise_worker(false).await;
}

#[tokio::test]
#[ignore = "isolated Linux worker profile"]
async fn profile_worker() {
    exercise_worker(true).await;
}

#[tokio::test]
#[ignore = "isolated Linux queue profile"]
async fn profile_pending() {
    for distinct in [1, 4096] {
        let rx = Arc::new(Pending::default());
        let collages = Collages(Arc::downgrade(&rx));
        let phase = Phase::start();
        for n in 0..1_048_576 {
            collages.schedule(n % distinct + 1);
        }
        phase.report("pending");
        println!("distinct={distinct} pending={}", rx.len());
        drop((collages, rx));
        profile::idle().await;
    }
}

async fn renderer(dir: &Path) -> Worker {
    Worker {
        db: Db::open(dir).await.unwrap(),
        events: Events::default(),
        data_dir: dir.into(),
        music_dir: Some(dir.into()),
    }
}

#[tokio::test]
async fn missing_and_changed_files_do_not_count_toward_the_four_covers() {
    let dir = tempfile::tempdir().unwrap();
    let worker = renderer(dir.path()).await;
    let missing = source(dir.path(), 1, 64);
    let stale = source(dir.path(), 2, 64);
    fs::remove_file(dir.path().join(&missing.reference)).unwrap();
    fs::write(dir.path().join(&stale.reference), b"changed").unwrap();
    let valid: Vec<_> = (3..=6).map(|id| source(dir.path(), id, 64)).collect();
    let mut list = vec![missing, stale.clone()];
    let missing = worker.render(list.clone()).await.unwrap();
    assert!(missing.cover.is_none());
    assert!(!missing.complete);
    list.extend_from_slice(&valid[..3]);
    let first = worker.render(valid[..1].to_vec()).await.unwrap();
    let fallback = worker.render(list.clone()).await.unwrap();
    assert_eq!(fallback.cover, Some(first.cover.unwrap()));
    assert!(!fallback.complete);
    list.extend([stale, valid[3].clone()]);
    let grid = worker.render(valid).await.unwrap();
    let shifted = worker.render(list).await.unwrap();
    assert!(grid.complete);
    assert_eq!(shifted.cover, Some(grid.cover.unwrap()));
    assert!(!shifted.complete);
}

#[tokio::test]
#[ignore = "isolated Linux render profile"]
async fn profile_render() {
    let dir = tempfile::tempdir().unwrap();
    let worker = renderer(dir.path()).await;
    for side in [512, 2048] {
        let albums: Vec<_> = (1..=4).map(|id| source(dir.path(), id, side)).collect();
        for count in [3, 4] {
            let inputs = &albums[..count];
            let bytes: u64 = inputs
                .iter()
                .map(|a| fs::metadata(dir.path().join(&a.reference)).unwrap().len())
                .sum();
            let phase = Phase::start();
            let mut last = None;
            for _ in 0..3 {
                let cover = worker.render(inputs.to_vec()).await.unwrap().cover.unwrap();
                if let Some(previous) = last.replace(cover) {
                    assert_eq!(Some(&previous), last.as_ref());
                }
            }
            phase.report("render");
            let cover = last.unwrap();
            let jpeg = fs::read(dir.path().join(COVERS_DIR).join(cover.reference)).unwrap();
            assert_eq!(covers::hash(&jpeg), cover.hash);
            println!(
                "side={side} sources={count} bytes={bytes} hash={}",
                cover.hash
            );
            profile::idle().await;
        }
    }
}
