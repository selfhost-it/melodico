use melodico_core::db::{Db, testing::temp_db};
use melodico_core::events::Events;
use melodico_core::jobs::{Jobs, Trigger};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use super::{finished, wait};
use crate::job::{self, KIND};

async fn setup(db: &Db, root: &Path) -> Jobs {
    synthlib::audiobooks::build(root).unwrap();
    let events = Events::default();
    let work = job::with_audiobooks(
        db.clone(),
        events.clone(),
        None,
        Some((root.to_owned(), "ffprobe".into())),
    );
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    assert_eq!(finished(db, &jobs).await, "done");
    sqlx::raw_sql(
        r#"
        INSERT INTO users (id,username,display_name) VALUES(1,'ada','Ada');
        UPDATE audiobooks SET authors='["Imported"]',override_values='{"authors":["Imported"]}';
        INSERT INTO audiobook_progress(user_id,book_id,position_ms,chapter_idx,updated_at,finished)
        SELECT 1,id,100,0,350,0 FROM audiobooks;
        INSERT INTO audiobook_bookmarks(user_id,book_id,position_ms,chapter_idx,note)
        SELECT 1,id,100,0,'Note' FROM audiobooks;
    "#,
    )
    .execute(db.write())
    .await
    .unwrap();
    jobs
}

async fn snapshot(db: &Db) -> Vec<String> {
    sqlx::query_scalar("SELECT json_array(b.id,b.authors,b.cover_hash,b.folder_path,b.missing_since,
        f.id,f.path,f.fingerprint,f.analysis,c.idx,c.title,p.position_ms,p.updated_at,m.position_ms,m.note)
        FROM audiobooks b JOIN audiobook_files f ON b.id=f.book_id
        JOIN audiobook_chapters c ON f.id=c.file_id JOIN audiobook_progress p ON p.book_id=b.id
        JOIN audiobook_bookmarks m ON m.book_id=b.id ORDER BY b.id,c.idx")
        .fetch_all(db.read()).await.unwrap()
}

#[tokio::test]
async fn unchanged_cover_only_and_title_only_updates_write_just_the_changed_rows() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_data, db) = temp_db().await;
    let jobs = setup(&db, root).await;
    let events = Arc::new(Mutex::new(Vec::new()));
    let record = events.clone();
    db.write()
        .acquire()
        .await
        .unwrap()
        .lock_handle()
        .await
        .unwrap()
        .set_update_hook(move |update| {
            if update.table.starts_with("audiobook") {
                record.lock().unwrap().push(update.table.to_owned());
            }
        });
    let changes = || std::mem::take(&mut *events.lock().unwrap());
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(changes(), Vec::<String>::new());
    let road = root.join("The Open Road");
    synthlib::image::write("#1199cc", &road.join("cover.jpg")).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(changes(), ["audiobooks"]);
    let path = road.join("00.mp3");
    let mut bytes = fs::read(&path).unwrap();
    let index = bytes.windows(6).position(|s| s == b"Dedica").unwrap();
    bytes[index..index + 6].copy_from_slice(b"Edited");
    fs::write(&path, bytes).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(changes(), ["audiobook_files", "audiobook_chapters"]);
    let rows = snapshot(&db).await;
    assert!(
        rows.iter()
            .all(|row| row.contains("Imported") && row.contains("Note"))
    );
    assert!(rows.iter().any(|row| row.contains("Edited")));
}

#[tokio::test]
async fn cancelling_after_a_write_rolls_back_the_catalog_and_cached_analysis() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_data, db) = temp_db().await;
    let jobs = setup(&db, root).await;
    let before = snapshot(&db).await;
    fs::rename(root.join("Northern Tales 2"), root.join("A new path")).unwrap();
    let (ready, paused) = tokio::sync::oneshot::channel();
    let mut ready = Some(ready);
    let (resume, go) = mpsc::channel();
    db.write()
        .acquire()
        .await
        .unwrap()
        .lock_handle()
        .await
        .unwrap()
        .set_update_hook(move |update| {
            if update.table == "audiobook_files"
                && let Some(sender) = ready.take()
            {
                let _ = sender.send(());
                let _ = go.recv_timeout(Duration::from_secs(10));
            }
        });
    let id = jobs.start(KIND, Trigger::User(1)).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), paused)
        .await
        .unwrap()
        .unwrap();
    assert!(jobs.cancel(KIND).await);
    resume.send(()).unwrap();
    assert_eq!(wait(&db, id).await, "cancelled");
    assert_eq!(snapshot(&db).await, before);
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_ne!(snapshot(&db).await, before);
}

#[tokio::test]
async fn a_failed_file_update_rolls_back_swapped_books_and_a_return_keeps_user_data() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("books");
    let (_data, db) = temp_db().await;
    let jobs = setup(&db, &root).await;
    let before = snapshot(&db).await;
    let lighthouse = root.join("Northern Tales 2");
    let road = root.join("The Open Road");
    let away = dir.path().join("away");
    fs::rename(&lighthouse, &away).unwrap();
    // One of seven files disappears, below the removal guard.
    assert_eq!(finished(&db, &jobs).await, "done");
    fs::rename(&away, &lighthouse).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(snapshot(&db).await, before);
    fs::rename(&lighthouse, &away).unwrap();
    fs::rename(&road, &lighthouse).unwrap();
    fs::rename(away, &road).unwrap();
    sqlx::raw_sql(
        "CREATE TRIGGER stop_swap AFTER UPDATE ON audiobook_files
        BEGIN SELECT RAISE(ABORT,'interrupted'); END;",
    )
    .execute(db.write())
    .await
    .unwrap();
    assert_eq!(finished(&db, &jobs).await, "failed");
    assert_eq!(snapshot(&db).await, before);
    sqlx::query("DROP TRIGGER stop_swap")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let after = snapshot(&db).await;
    let stable = |rows: Vec<String>| {
        rows.into_iter()
            .map(|row| {
                let row: serde_json::Value = serde_json::from_str(&row).unwrap();
                [0, 1, 5, 7, 9, 10, 11, 12, 13, 14].map(|i| row[i].clone())
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(stable(after), stable(before));
}

#[tokio::test]
async fn fewer_markers_in_the_same_file_relocate_positions_without_a_new_play() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (_data, db) = temp_db().await;
    let jobs = setup(&db, root).await;
    let id: i64 = sqlx::query_scalar("SELECT id FROM audiobooks WHERE title='The Lighthouse'")
        .fetch_one(db.read())
        .await
        .unwrap();
    for sql in [
        "UPDATE audiobook_bookmarks SET position_ms=22500,chapter_idx=22 WHERE book_id=?",
        "UPDATE audiobook_progress SET position_ms=22500,chapter_idx=22 WHERE book_id=?",
    ] {
        sqlx::query(sql).bind(id).execute(db.write()).await.unwrap();
    }
    let file = root.join("Northern Tales 2/The Lighthouse.m4b");
    let replacement = root.join("new.m4b");
    assert!(
        std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-i"])
            .arg(&file)
            .args([
                "-map",
                "0:a",
                "-map_chapters",
                "-1",
                "-map_metadata",
                "0",
                "-c",
                "copy",
                "-movflags",
                "use_metadata_tags"
            ])
            .arg(&replacement)
            .status()
            .unwrap()
            .success()
    );
    fs::rename(replacement, file).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let rows = sqlx::query_as::<_,(i64,i64,i64,i64,i64,String,String)>(
        "SELECT p.position_ms,p.chapter_idx,p.updated_at,m.position_ms,m.chapter_idx,m.note,b.authors
         FROM audiobooks b JOIN audiobook_progress p ON p.book_id=b.id
         JOIN audiobook_bookmarks m ON b.id=m.book_id JOIN audiobook_chapters c ON b.id=c.book_id
         WHERE b.id=? AND missing_since IS NULL"
    ).bind(id).fetch_all(db.read()).await.unwrap();
    assert_eq!(
        rows,
        [(
            22500,
            0,
            350,
            22500,
            0,
            "Note".to_owned(),
            r#"["Imported"]"#.to_owned()
        )]
    );
}
