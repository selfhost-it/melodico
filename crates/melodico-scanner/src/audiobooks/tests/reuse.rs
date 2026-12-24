use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use melodico_core::db::{Db, testing::temp_db};
use melodico_core::events::Events;
use melodico_core::jobs::{Jobs, Trigger};

use super::{finished, wait};
use crate::job::{self, KIND};

async fn setup(db: &Db, dir: &Path, root: &Path) -> Jobs {
    let probe = dir.join("probe");
    fs::write(
        &probe,
        r#"#!/bin/sh
if [ "$1" = -version ]; then
    echo version >> "$0.versions"
    cat "$0.version"
    exit 0
fi
echo audio >> "$0.calls"
exec ffprobe "$@"
"#,
    )
    .unwrap();
    fs::write(probe.with_extension("version"), "1").unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o700)).unwrap();
    let events = Events::default();
    let books = Some((root.to_owned(), probe));
    let work = job::with_audiobooks(db.clone(), events.clone(), None, books);
    Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap()
}

fn calls(dir: &Path) -> usize {
    let path = dir.join("probe.calls");
    let count = fs::read_to_string(&path).unwrap().lines().count();
    fs::write(path, "").unwrap();
    count
}

async fn snapshot(db: &Db) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT json_array(b.id,b.folder_path,b.title,b.narrators,b.authors,b.cover_hash,b.missing_since,
         f.id,f.ord,f.path,f.fingerprint,f.duration_ms,f.codec,c.idx,c.title,c.start_ms,c.end_ms,c.file_offset_ms)
         FROM audiobooks b JOIN audiobook_files f ON b.id=f.book_id
         JOIN audiobook_chapters c ON f.id=c.file_id ORDER BY b.id,c.idx"
    ).fetch_all(db.read()).await.unwrap()
}

async fn scan_road(db: &Db, jobs: &Jobs) {
    let id = jobs
        .start_with(
            KIND,
            Trigger::Watcher,
            serde_json::json!({"audiobooks":true,"folders":["The Open Road"]}),
        )
        .await
        .unwrap();
    assert_eq!(wait(db, id).await, "done");
}

#[tokio::test]
async fn non_utf8_analysis_is_repaired_on_full_and_partial_scans() {
    let parent = tempfile::tempdir().unwrap();
    let dir = parent.path();
    let root = dir.join("books");
    synthlib::audiobooks::build(&root).unwrap();
    let (_data, db) = temp_db().await;
    let jobs = setup(&db, dir, &root).await;
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(calls(dir), 7);
    let initial = snapshot(&db).await;
    for partial in [false, true] {
        let changed = sqlx::query(
            "UPDATE audiobook_files SET analysis=CAST(x'FF' AS TEXT) WHERE path='The Open Road/00.mp3'",
        )
        .execute(db.write())
        .await
        .unwrap();
        assert_eq!(changed.rows_affected(), 1);
        if partial {
            scan_road(&db, &jobs).await;
        } else {
            assert_eq!(finished(&db, &jobs).await, "done");
        }
        assert_eq!(calls(dir), 1);
        assert_eq!(snapshot(&db).await, initial);
        assert_eq!(finished(&db, &jobs).await, "done");
        assert_eq!(calls(dir), 0);
    }
}

#[tokio::test]
async fn no_audio_probes_for_unchanged_files_even_when_the_cover_changes() {
    let parent = tempfile::tempdir().unwrap();
    let dir = parent.path();
    let root = dir.join("books");
    synthlib::audiobooks::build(&root).unwrap();
    let (_data, db) = temp_db().await;
    let jobs = setup(&db, dir, &root).await;
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(calls(dir), 7);
    let initial = snapshot(&db).await;
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(calls(dir), 0);
    assert_eq!(snapshot(&db).await, initial);

    let road = root.join("The Open Road");
    synthlib::image::write("#1199cc", &road.join("cover.jpg")).unwrap();
    scan_road(&db, &jobs).await;
    assert_eq!(calls(dir), 0);
    assert_ne!(snapshot(&db).await, initial);

    // Keep length and mtime identical. An in-place retag still changes ctime.
    let first = road.join("00.mp3");
    let mtime = first.metadata().unwrap().modified().unwrap();
    let mut bytes = fs::read(&first).unwrap();
    let index = bytes.windows(6).position(|part| part == b"Dedica").unwrap();
    bytes[index..index + 6].copy_from_slice(b"Edited");
    fs::write(&first, bytes).unwrap();
    fs::File::open(&first).unwrap().set_modified(mtime).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(calls(dir), 1);
    let cached = snapshot(&db).await;
    assert!(cached.iter().any(|entry| entry.contains("Edited")));

    // Missing, stale and corrupt entries all fall back to a complete read.
    sqlx::query(
        "UPDATE audiobook_files SET analysis=CASE ord WHEN 0 THEN NULL
        WHEN 1 THEN 'old/'||analysis ELSE analysis||'x' END",
    )
    .execute(db.write())
    .await
    .unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(calls(dir), 7);
    assert_eq!(snapshot(&db).await, cached);
    fs::write(dir.join("probe.version"), "2").unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(calls(dir), 7);
    assert_eq!(snapshot(&db).await, cached);
    assert_eq!(
        fs::read_to_string(dir.join("probe.versions"))
            .unwrap()
            .lines()
            .count(),
        6
    );
}

#[tokio::test]
async fn replacements_moves_and_returning_roots_match_a_full_reread() {
    let parent = tempfile::tempdir().unwrap();
    let dir = parent.path();
    let root = dir.join("books");
    synthlib::audiobooks::build(&root).unwrap();
    let (_data, db) = temp_db().await;
    let jobs = setup(&db, dir, &root).await;
    assert_eq!(finished(&db, &jobs).await, "done");
    let initial = snapshot(&db).await;
    assert_eq!(calls(dir), 7);
    let away = dir.join("unmounted");
    fs::rename(&root, &away).unwrap();
    assert_eq!(finished(&db, &jobs).await, "failed");
    assert_eq!(snapshot(&db).await, initial);
    fs::rename(&away, &root).unwrap();
    let road = root.join("The Open Road");
    fs::rename(road.join("00.mp3"), road.join("intro.mp3")).unwrap();
    fs::copy(road.join("02.mp3"), road.join("01.mp3")).unwrap();
    fs::rename(root.join("Northern Tales 2"), root.join("Moved")).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(calls(dir), 3);
    let cached = snapshot(&db).await;
    sqlx::query("UPDATE audiobook_files SET analysis=NULL")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(calls(dir), 7);
    assert_eq!(snapshot(&db).await, cached);
}

#[test]
fn an_unchanged_series_index_round_trips_exactly() {
    use crate::audiobooks::metadata::Metadata;
    for n in 1..100 {
        let index = f64::from(n) / 17.0;
        let meta = Metadata {
            series_index: Some(index),
            ..Metadata::default()
        };
        let json = serde_json::to_string(&meta).unwrap();
        let reread: Metadata = serde_json::from_str(&json).unwrap();
        assert_eq!(reread.series_index.map(f64::to_bits), Some(index.to_bits()));
    }
}
