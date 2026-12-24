use std::{fs, path::Path, process::Command};

use melodico_core::audiobooks::{self, bookmarks, subsonic};
use melodico_core::db::{Db, testing::temp_db};
use melodico_core::events::Events;
use melodico_core::jobs::Jobs;

use super::finished;
use crate::job::{self, KIND};

async fn scan(db: &Db, root: &Path) -> Jobs {
    sqlx::query(
        "INSERT INTO users (id, username, display_name) VALUES (1, 'ada', 'Ada'), (2, 'mia', 'Mia')",
    )
    .execute(db.write())
    .await
    .unwrap();
    let events = Events::default();
    let books = Some((root.to_owned(), "ffprobe".into()));
    let work = job::with_audiobooks(db.clone(), events.clone(), None, books);
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    assert_eq!(finished(db, &jobs).await, "done");
    jobs
}

fn encode(path: &Path, seconds: u32, chapters: Option<&Path>) {
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args([
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        &format!("sine=duration={seconds}"),
    ]);
    if let Some(metadata) = chapters {
        ffmpeg.arg("-i").arg(metadata).args(["-map_chapters", "1"]);
    }
    assert!(ffmpeg.arg(path).status().unwrap().success());
}

#[tokio::test]
async fn rescans_relocate_absolute_positions_and_clamp_them_at_the_new_end() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("01.flac");
    let second = root.path().join("02.flac");
    let prologue = root.path().join("00.flac");
    encode(&first, 10, None);
    encode(&second, 20, None);
    let (_data, db) = temp_db().await;
    let jobs = scan(&db, root.path()).await;
    sqlx::raw_sql(
        "INSERT INTO audiobook_progress
            (user_id,book_id,chapter_idx,position_ms,started_at,updated_at,finished)
         VALUES (1,1,1,11000,10,20,0),(2,1,1,30000,11,21,1);
         INSERT INTO audiobook_bookmarks (id,user_id,book_id,chapter_idx,position_ms,note,created_at)
         VALUES (7,1,1,1,11000,'A note',12),(8,2,1,1,20000,NULL,13);",
    )
    .execute(db.write())
    .await
    .unwrap();
    let progress = || {
        sqlx::query_as::<_, (i64, i64, bool, i64, i64)>(
            "SELECT chapter_idx, position_ms, finished, started_at, updated_at
             FROM audiobook_progress ORDER BY user_id",
        )
        .fetch_all(db.read())
    };
    let notes = || {
        sqlx::query_as::<_, (i64, i64, i64, Option<String>, i64)>(
            "SELECT id, chapter_idx, position_ms, note, created_at FROM audiobook_bookmarks ORDER BY id",
        )
        .fetch_all(db.read())
    };

    fs::copy(&second, &prologue).unwrap();
    // A failed bookmark update must roll back both the new chapters and the resume positions.
    sqlx::raw_sql(
        "CREATE TRIGGER reject_note BEFORE UPDATE ON audiobook_bookmarks
         BEGIN SELECT RAISE(ABORT, 'bookmark update failed'); END;",
    )
    .execute(db.write())
    .await
    .unwrap();
    assert_eq!(finished(&db, &jobs).await, "failed");
    let unchanged = audiobooks::detail(&db, 1, 1).await.unwrap();
    assert_eq!(unchanged.chapters.len(), 2);
    assert_eq!(unchanged.book.progress.unwrap().chapter_idx, 1);
    sqlx::query("DROP TRIGGER reject_note")
        .execute(db.write())
        .await
        .unwrap();

    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(
        progress().await.unwrap(),
        [(0, 11_000, false, 10, 20), (2, 30_000, false, 11, 21)]
    );
    assert_eq!(
        notes().await.unwrap(),
        [
            (7, 0, 11_000, Some("A note".into()), 12),
            (8, 1, 20_000, None, 13)
        ]
    );
    let songs = subsonic::songs(&db, 1, subsonic::Selection::Bookmarks)
        .await
        .unwrap();
    assert_eq!(songs.len(), 1);
    assert_eq!(
        (songs[0].path.as_str(), songs[0].position),
        ("00.flac", Some(11_000))
    );

    fs::remove_file(prologue).unwrap();
    fs::remove_file(second).unwrap();
    crate::confirm_audiobook_removal(&db).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(
        progress().await.unwrap(),
        [(0, 10_000, true, 10, 20), (0, 10_000, true, 11, 21)]
    );
    assert_eq!(
        notes().await.unwrap(),
        [
            (7, 0, 10_000, Some("A note".into()), 12),
            (8, 0, 10_000, None, 13)
        ]
    );
}

#[tokio::test]
async fn late_mp3_chapter_markers_leave_the_intro_seekable_in_each_file() {
    let root = tempfile::tempdir().unwrap();
    let metadata = root.path().join("chapters.txt");
    fs::write(
        &metadata,
        ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=5000\nEND=7000\ntitle=First\n\
        [CHAPTER]\nTIMEBASE=1/1000\nSTART=7000\nEND=9000\ntitle=Second\n",
    )
    .unwrap();
    let first = root.path().join("01.mp3");
    encode(&first, 9, Some(&metadata));
    fs::copy(first, root.path().join("02.mp3")).unwrap();
    let (_data, db) = temp_db().await;
    let _jobs = scan(&db, root.path()).await;
    let detail = audiobooks::detail(&db, 1, 1).await.unwrap();
    let second_start = detail.files[0].duration_ms;
    let progress = audiobooks::save(&db, 1, 1, 0, true, None).await.unwrap();
    assert_eq!(progress.chapter_idx, 0);
    let note = bookmarks::create(&db, 1, 1, 1000, None).await.unwrap();
    assert_eq!(note.chapter_idx, 0);
    let note = bookmarks::create(&db, 1, 1, second_start + 1000, None)
        .await
        .unwrap();
    assert_eq!(note.chapter_idx, 2);
    let chapter = &detail.chapters[2];
    assert_eq!(
        (chapter.start_ms, chapter.file_offset_ms),
        (second_start, 0)
    );
    assert_eq!(chapter.file_id, detail.files[1].id);
    assert_eq!(detail.chapters[3].start_ms, second_start + 7000);
}

#[tokio::test]
async fn moving_a_chapter_marker_preserves_per_user_completion() {
    let root = tempfile::tempdir().unwrap();
    encode(&root.path().join("01.flac"), 130, None);
    let file = root.path().join("02.mp3");
    let encode_chapters = |boundary: i64| {
        let metadata = root.path().join("chapters.txt");
        fs::write(
            &metadata,
            format!(
                ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND={boundary}\ntitle=First\n\
                [CHAPTER]\nTIMEBASE=1/1000\nSTART={boundary}\nEND=9000\ntitle=Second\n"
            ),
        )
        .unwrap();
        encode(&file, 9, Some(&metadata));
    };
    encode_chapters(4000);
    let (_data, db) = temp_db().await;
    let jobs = scan(&db, root.path()).await;
    let before = audiobooks::detail(&db, 1, 1).await.unwrap();
    let position = before.files[0].duration_ms + 5000;
    let listeners = [(1, true), (2, false)];
    for (user, auto_finish) in listeners {
        let saved = audiobooks::save(&db, user, 1, position, auto_finish, None)
            .await
            .unwrap();
        assert_eq!((saved.chapter_idx, saved.finished), (2, auto_finish));
        let note = bookmarks::create(&db, user, 1, position, None)
            .await
            .unwrap();
        assert_eq!(note.chapter_idx, 2);
    }

    fs::remove_file(&file).unwrap();
    encode_chapters(6000);
    assert_eq!(finished(&db, &jobs).await, "done");
    for (user, auto_finish) in listeners {
        let after = audiobooks::detail(&db, user, 1).await.unwrap();
        assert_eq!(after.book.duration_ms, before.book.duration_ms);
        let saved = after.book.progress.unwrap();
        assert_eq!((saved.position_ms, saved.chapter_idx), (position, 1));
        let notes = bookmarks::list(&db, user, 1).await.unwrap();
        assert_eq!((notes[0].position_ms, notes[0].chapter_idx), (position, 1));
        assert_eq!(saved.finished, auto_finish);
    }
}
