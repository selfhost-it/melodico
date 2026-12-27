use std::{fs, path::Path, process::Command};

use melodico_core::audiobooks::{self, AudiobookProgress, bookmarks, favorites, ratings, subsonic};
use melodico_core::db::{Db, testing::temp_db};
use melodico_core::events::Events;
use melodico_core::jobs::Jobs;
use serde_json::{Value, json};

use super::finished;
use crate::job::{self, KIND};

pub(super) async fn scan(db: &Db, root: &Path) -> Jobs {
    sqlx::query(
        "INSERT INTO users (id, username, display_name)
         VALUES (1, 'ada', 'Ada'), (2, 'mia', 'Mia'), (3, 'leo', 'Leo')",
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

/// The place of `user` in the book, as the web app and the Subsonic apps show it.
async fn place(db: &Db, user: i64) -> Value {
    let book = audiobooks::detail(db, user, 1).await.unwrap().book;
    let notes = bookmarks::list(db, user, 1).await.unwrap();
    let songs = subsonic::songs(db, user, subsonic::Selection::Bookmarks)
        .await
        .unwrap();
    let app: Vec<_> = songs.iter().map(|s| (&s.path, s.position)).collect();
    json!({ "status": book.status, "progress": book.progress, "notes": notes, "app": app })
}

/// What an app does with the only bookmark of `user`: a new position, or none to delete it.
async fn bookmark(db: &Db, user: i64, position: Option<i64>) {
    let songs = subsonic::songs(db, user, subsonic::Selection::Bookmarks)
        .await
        .unwrap();
    subsonic::bookmark(db, user, songs[0].id, position)
        .await
        .unwrap();
}

/// A save of the book, with the number a page gives it or from a client that numbers none.
async fn save(
    db: &Db,
    user: i64,
    position: i64,
    auto_finish: bool,
    sequence: Option<i64>,
) -> AudiobookProgress {
    let order = sequence.map(|n| json!({ "client_id": 1, "sequence": n }));
    let at = serde_json::from_value(json!({ "position_ms": position, "order": order })).unwrap();
    audiobooks::save(db, user, 1, &at, auto_finish)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn places_in_a_book_come_back_with_its_files() {
    let root = tempfile::tempdir().unwrap();
    let away = tempfile::tempdir().unwrap();
    let names: Vec<_> = (1..=10).map(|n| format!("{n:02}.flac")).collect();
    encode(&root.path().join(&names[0]), 60, None);
    for name in &names[1..] {
        fs::copy(root.path().join(&names[0]), root.path().join(name)).unwrap();
    }
    let (_data, db) = temp_db().await;
    let jobs = scan(&db, root.path()).await;
    // Ada is at seven tenths of the book. Mia finished it, inside the last two minutes. Leo is
    // at the start of the sixth file.
    for (user, position) in [(1, 420_000), (2, 590_000), (3, 300_000)] {
        save(&db, user, position, true, Some(2)).await;
        for at in [150_000, position] {
            bookmarks::create(&db, user, 1, at, None).await.unwrap();
        }
    }
    let statuses = [(1, "in_progress"), (2, "finished"), (3, "in_progress")];
    let mut before = Vec::new();
    for (user, status) in statuses {
        let place = place(&db, user).await;
        assert_eq!(place["status"], status);
        before.push(place);
    }
    let relocate = |from: &Path, to: &Path| {
        for name in &names[5..] {
            fs::rename(from.join(name), to.join(name)).unwrap();
        }
    };

    relocate(root.path(), away.path());
    crate::confirm_audiobook_removal(&db).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    for (user, status) in statuses {
        let now = place(&db, user).await;
        assert_eq!(now["status"], status);
        let (progress, notes) = (&now["progress"], &now["notes"]);
        for (shown, at, chapter) in [
            (progress, 300_000, 4),
            (&notes[0], 150_000, 2),
            (&notes[1], 300_000, 4),
        ] {
            assert_eq!(shown["position_ms"], at);
            assert_eq!(shown["chapter_idx"], chapter);
        }
        assert_eq!(now["app"], json!([["05.flac", 60_000]]));
        // An app that opens it has nothing left to play: it deletes the bookmark or saves it again.
        for echo in [None, Some(60_000)] {
            bookmark(&db, user, echo).await;
            assert_eq!(place(&db, user).await, now);
        }
        // The other answers that carry a position; the save is older than the one kept.
        let recent = &bookmarks::recent(&db, user).await.unwrap()[0].bookmark;
        let edited = bookmarks::edit(&db, user, 1, recent.id, None)
            .await
            .unwrap();
        let late = save(&db, user, 0, true, Some(1)).await;
        assert_eq!(
            [recent.position_ms, edited.position_ms, late.position_ms],
            [300_000; 3]
        );
    }

    relocate(away.path(), root.path());
    assert_eq!(finished(&db, &jobs).await, "done");
    let order = json!({ "client_id": 2, "sequence": 1, "automatic": true });
    let left_behind = serde_json::from_value(json!({ "position_ms": 0, "order": order })).unwrap();
    for (user, place_before) in (1..).zip(before) {
        assert_eq!(place(&db, user).await, place_before);
        // A page still playing on another device takes nothing back after the scans either.
        let late = audiobooks::save(&db, user, 1, &left_behind, true).await;
        assert!(late.unwrap().is_none());
        assert_eq!(place(&db, user).await, place_before);
    }
}

#[tokio::test]
async fn a_book_that_loses_its_files_in_two_scans_comes_back_with_everything() {
    let root = tempfile::tempdir().unwrap();
    let away = tempfile::tempdir().unwrap();
    let names = ["01.flac", "02.flac", "03.flac", "04.flac"];
    for (name, seconds) in names.iter().zip(3..) {
        encode(&root.path().join(name), seconds, None);
    }
    let (_data, db) = temp_db().await;
    let jobs = scan(&db, root.path()).await;
    save(&db, 1, 5000, true, None).await;
    bookmarks::create(&db, 1, 1, 13_000, None).await.unwrap();
    ratings::set(&db, 1, 1, Some(4)).await.unwrap();
    favorites::set(&db, 1, 1, true).await.unwrap();
    let before = place(&db, 1).await;

    for gone in [&names[2..], &names[..2]] {
        for name in gone {
            fs::rename(root.path().join(name), away.path().join(name)).unwrap();
        }
        crate::confirm_audiobook_removal(&db).await.unwrap();
        assert_eq!(finished(&db, &jobs).await, "done");
    }
    // Another book in its folder is a new one.
    encode(&root.path().join("05.flac"), 9, None);
    assert_eq!(finished(&db, &jobs).await, "done");
    assert!(audiobooks::detail(&db, 1, 1).await.is_err());
    let other = json!(audiobooks::detail(&db, 1, 2).await.unwrap().book);
    assert_eq!(other["status"], "not_started");
    assert_eq!(other["rating"], Value::Null);

    fs::remove_file(root.path().join("05.flac")).unwrap();
    for name in names {
        fs::rename(away.path().join(name), root.path().join(name)).unwrap();
    }
    crate::confirm_audiobook_removal(&db).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(place(&db, 1).await, before);
    let book = audiobooks::detail(&db, 1, 1).await.unwrap().book;
    assert_eq!((book.rating, book.favorite), (Some(4), true));
}

#[tokio::test]
async fn rescans_relocate_absolute_positions_and_a_shorter_book_shows_them_at_its_end() {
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
    // The rows keep the positions as saved.
    assert_eq!(
        progress().await.unwrap(),
        [(0, 11_000, false, 10, 20), (0, 30_000, false, 11, 21)]
    );
    assert_eq!(
        notes().await.unwrap(),
        [
            (7, 0, 11_000, Some("A note".into()), 12),
            (8, 0, 20_000, None, 13)
        ]
    );
    let shown = place(&db, 1).await;
    assert_eq!(shown["progress"]["position_ms"], 10_000);
    assert_eq!(shown["notes"][0]["position_ms"], 10_000);
    assert_eq!(shown["app"], json!([["01.flac", 10_000]]));
    // The shorter book plays from any point to its end.
    for (position, done) in [(4_000, false), (10_000, true)] {
        let saved = save(&db, 1, position, true, None).await;
        assert_eq!((saved.position_ms, saved.finished), (position, done));
    }
    // Mia, who finished the longer book, keeps her place in it when she goes to the end again.
    let saved = save(&db, 2, 10_000, true, None).await;
    assert_eq!((saved.position_ms, saved.finished), (10_000, true));
    assert_eq!(progress().await.unwrap()[1].1, 30_000);
    // Once finished there, an app deletes the bookmark as usual.
    bookmark(&db, 1, None).await;
    assert_eq!(place(&db, 1).await["status"], "not_started");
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
    let progress = save(&db, 1, 0, true, None).await;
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
        let saved = save(&db, user, position, auto_finish, None).await;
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
