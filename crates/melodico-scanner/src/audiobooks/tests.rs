mod playing;
mod portable;
mod positions;
mod probe;
mod reuse;
mod review;
mod writes;

use std::fs;
use std::path::Path;
use std::time::Duration;

use melodico_core::db::testing::temp_db;
use melodico_core::events::Events;
use melodico_core::jobs::{Jobs, Trigger};

use crate::job::{self, KIND};

async fn finished(db: &melodico_core::db::Db, jobs: &Jobs) -> String {
    wait(db, jobs.start(KIND, Trigger::User(1)).await.unwrap()).await
}

async fn wait(db: &melodico_core::db::Db, id: i64) -> String {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let state: String = sqlx::query_scalar("SELECT state FROM jobs WHERE id = ?")
                .bind(id)
                .fetch_one(db.read())
                .await
                .unwrap();
            if state != "running" {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn cover_color_follows_the_folder_image_on_rescan() {
    let root = tempfile::tempdir().unwrap();
    let tone = synthlib::format::Tone {
        frequency: 440,
        seconds: 1,
    };
    synthlib::format::encode(
        synthlib::format::by_name("flac-16-44").unwrap(),
        tone,
        &root.path().join("chapter.flac"),
    )
    .unwrap();
    let cover = root.path().join("cover.jpg");
    synthlib::image::write("#1199cc", &cover).unwrap();
    let (_data, db) = temp_db().await;
    let events = Events::default();
    let books = Some((root.path().to_owned(), "ffprobe".into()));
    let work = job::with_audiobooks(db.clone(), events.clone(), None, books);
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    let color = || {
        sqlx::query_scalar::<_, Option<String>>("SELECT dominant_color FROM audiobooks WHERE id=1")
            .fetch_one(db.read())
    };
    assert_eq!(finished(&db, &jobs).await, "done");
    let stored = color().await.unwrap().unwrap();
    assert!(melodico_core::color::parse(&stored).is_some());

    fs::remove_file(cover).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(color().await.unwrap(), None);
}

#[tokio::test]
async fn scans_metadata_and_keeps_ids_on_move_and_unmount() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("books");
    synthlib::audiobooks::build(&root).unwrap();

    let (_data, db) = temp_db().await;
    let events = Events::default();
    let books = Some((root.clone(), Path::new("ffprobe").to_path_buf()));
    let work = job::with_audiobooks(db.clone(), events.clone(), None, books);
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let rows = sqlx::query_as::<_, (i64, String, String, String, String, String, f64)>(
        "SELECT id, title, kind, authors, narrators, series, series_index
         FROM audiobooks WHERE title <> 'The Open Road' ORDER BY title",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    let [
        (crossing, title, kind, authors, narrators, series, index),
        (_, title2, kind2, _, narrators2, _, index2),
    ] = rows.as_slice()
    else {
        panic!("expected two books with a series, got {rows:?}");
    };
    assert_eq!(title, "Crossing");
    assert_eq!(kind, "files");
    assert_eq!(authors, r#"["Ada North"]"#);
    assert_eq!(narrators, r#"["Mia Vale"]"#);
    assert_eq!(series, "Northern Tales");
    assert!((*index - 1.0).abs() < f64::EPSILON);
    assert_eq!(title2, "The Lighthouse");
    assert_eq!(kind2, "m4b");
    assert_eq!(narrators2, r#"["Mia Vale"]"#);
    assert!((*index2 - 2.0).abs() < f64::EPSILON);
    let starts = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT c.start_ms, c.file_offset_ms, f.duration_ms FROM audiobook_chapters c
         JOIN audiobook_files f ON f.id = c.file_id WHERE c.book_id = ? ORDER BY c.idx",
    )
    .bind(crossing)
    .fetch_all(db.read())
    .await
    .unwrap();
    assert_eq!(starts.len(), 3);
    let mut expected = 0;
    for (start, offset, duration) in starts {
        assert_eq!((start, offset), (expected, 0));
        expected += duration;
    }

    let original_file: i64 =
        sqlx::query_scalar("SELECT id FROM audiobook_files WHERE book_id = ? AND ord = 0")
            .bind(crossing)
            .fetch_one(db.read())
            .await
            .unwrap();
    fs::rename(
        root.join("Northern Tales 01 - Crossing [read by Mia Vale]"),
        root.join("Moved Crossing"),
    )
    .unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    add_multivolume_book(&root, &db, &jobs).await;
    let moved: (i64, i64) = sqlx::query_as(
        "SELECT b.id, f.id FROM audiobooks b JOIN audiobook_files f ON b.id = f.book_id
         WHERE b.folder_path = 'Moved Crossing' AND f.ord = 0",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(moved, (*crossing, original_file));

    let open_road: i64 =
        sqlx::query_scalar("SELECT id FROM audiobooks WHERE title = 'The Open Road'")
            .fetch_one(db.read())
            .await
            .unwrap();
    let temporary = parent.path().join("temporary");
    fs::rename(root.join("Moved Crossing"), &temporary).unwrap();
    fs::rename(root.join("The Open Road"), root.join("Moved Crossing")).unwrap();
    fs::rename(temporary, root.join("The Open Road")).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let swapped = sqlx::query_as::<_, (String, i64)>(
        "SELECT folder_path, id FROM audiobooks WHERE folder_path IN ('Moved Crossing', 'The Open Road') ORDER BY folder_path",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    assert_eq!(
        swapped,
        [
            ("Moved Crossing".to_owned(), open_road),
            ("The Open Road".to_owned(), *crossing)
        ]
    );

    fs::rename(&root, parent.path().join("unmounted")).unwrap();
    assert_eq!(finished(&db, &jobs).await, "failed");
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audiobooks WHERE missing_since IS NULL")
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(count, 4);
}

async fn add_multivolume_book(root: &Path, db: &melodico_core::db::Db, jobs: &Jobs) {
    let multi = root.join("Two Volumes");
    fs::create_dir(&multi).unwrap();
    for name in ["01.m4b", "02.m4b"] {
        fs::copy(
            root.join("Northern Tales 2/The Lighthouse.m4b"),
            multi.join(name),
        )
        .unwrap();
    }
    assert_eq!(finished(db, jobs).await, "done");
    let second_file = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT c.start_ms, c.file_offset_ms, f.ord FROM audiobook_chapters c
         JOIN audiobooks b ON c.book_id = b.id JOIN audiobook_files f ON c.file_id = f.id
         WHERE b.folder_path = 'Two Volumes' AND c.idx = 24",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert!((second_file.0 - 24_000).abs() <= 50);
    assert_eq!((second_file.1, second_file.2), (0, 1));
    let before = sqlx::query_as::<_, (i64, i64)>(
        "SELECT b.id, f.id FROM audiobooks b JOIN audiobook_files f ON b.id = f.book_id
         WHERE b.folder_path = 'Two Volumes' ORDER BY f.ord",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    fs::rename(multi, root.join("Two Volumes Relocated")).unwrap();
    assert_eq!(finished(db, jobs).await, "done");
    let after = sqlx::query_as::<_, (i64, i64)>(
        "SELECT b.id, f.id FROM audiobooks b JOIN audiobook_files f ON b.id = f.book_id
         WHERE b.folder_path = 'Two Volumes Relocated' ORDER BY f.ord",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    assert_eq!(before, after);
}

#[test]
fn reads_embedded_chapters_and_titles_in_order() {
    let dir = tempfile::tempdir().unwrap();
    synthlib::audiobooks::build(dir.path()).unwrap();
    let catalog = super::read(
        dir.path(),
        Path::new("ffprobe"),
        &crate::Scope::Full,
        crate::audiobooks::Cache::default(),
        || false,
    );
    let lighthouse = catalog
        .books
        .iter()
        .find(|book| book.meta.title == "The Lighthouse")
        .unwrap();
    let chapters = &lighthouse.files[0].chapters;
    assert_eq!(chapters.len(), 24);
    for (index, chapter) in (0_i64..).zip(chapters) {
        assert_eq!(chapter.title, Some(format!("Chapter {}", index + 1)));
        assert!((chapter.start - index * 1000).abs() <= 50);
        assert!((chapter.end - (index + 1) * 1000).abs() <= 50);
    }
    let mp3 = dir.path().join("Chaptered MP3");
    fs::create_dir(&mp3).unwrap();
    assert!(
        std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-i"])
            .arg(dir.path().join("Northern Tales 2/The Lighthouse.m4b"))
            .args(["-map", "0:a", "-map_chapters", "0", "-c:a", "libmp3lame"])
            .arg(mp3.join("book.mp3"))
            .status()
            .unwrap()
            .success()
    );
    let (id3, _) = super::metadata::File::read(
        dir.path(),
        "Chaptered MP3/book.mp3".to_owned(),
        Path::new("ffprobe"),
    )
    .unwrap();
    assert_eq!(id3.chapters.len(), 24);
    let road = catalog
        .books
        .iter()
        .find(|book| book.meta.title == "The Open Road")
        .unwrap();
    let titles: Vec<_> = road
        .files
        .iter()
        .map(|file| file.chapters[0].title.as_deref().unwrap())
        .collect();
    assert_eq!(titles, ["Dedica", "Cap. 01-03", "Cap. 04-06"]);
}

#[tokio::test]
async fn retagged_file_keeps_its_identity_and_import() {
    let root = tempfile::tempdir().unwrap();
    synthlib::audiobooks::build(root.path()).unwrap();
    let (_dir, db) = temp_db().await;
    let events = Events::default();
    let work = job::with_audiobooks(
        db.clone(),
        events.clone(),
        None,
        Some((root.path().to_owned(), "ffprobe".into())),
    );
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let id: i64 = sqlx::query_scalar("SELECT id FROM audiobooks WHERE title='The Lighthouse'")
        .fetch_one(db.read())
        .await
        .unwrap();
    // A changed fingerprint forces the same-path, title, author and duration fallback.
    sqlx::query("UPDATE audiobook_files SET fingerprint='old' WHERE book_id=?")
        .bind(id)
        .execute(db.write())
        .await
        .unwrap();
    sqlx::query(
        r#"UPDATE audiobooks SET authors='["Imported"]',year=2000,description='Plot',
        override_values='{"authors":["Imported"],"year":2000,"description":"Plot"}',
        file_values=json_set(file_values,'$.year',1001) WHERE id=?"#,
    )
    .bind(id)
    .execute(db.write())
    .await
    .unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let (authors,year,description,file):(String,i64,String,String)=sqlx::query_as("SELECT authors,year,description,file_values FROM audiobooks WHERE id=? AND missing_since IS NULL")
        .bind(id).fetch_one(db.read()).await.unwrap();
    assert_eq!(authors, r#"["Imported"]"#);
    assert_eq!(year, 2000);
    assert_eq!(description, "Plot");
    let values: serde_json::Value = serde_json::from_str(&file).unwrap();
    assert_eq!(values["authors"][0], "Ada North");
    assert_ne!(values["year"], 1001);
}

#[tokio::test]
async fn a_full_book_scan_expires_only_the_book_library_history() {
    let root = tempfile::tempdir().unwrap();
    synthlib::audiobooks::build(root.path()).unwrap();
    let (_data, db) = temp_db().await;
    let events = Events::default();
    let books = Some((root.path().to_owned(), "ffprobe".into()));
    let work = job::with_audiobooks(db.clone(), events.clone(), None, books);
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    sqlx::query(
        "INSERT INTO sync_issues(library,slot,revision,summary,resolved_at) VALUES
         ('music','root','a','{}',unixepoch('now','-31 days')),
         ('audiobooks','root','b','{}',unixepoch('now','-31 days')),
         ('audiobooks','root','c','{}',unixepoch('now','-29 days'))",
    )
    .execute(db.write())
    .await
    .unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let revisions = sqlx::query_scalar::<_, String>("SELECT revision FROM sync_issues ORDER BY id")
        .fetch_all(db.read())
        .await
        .unwrap();
    assert_eq!(revisions, ["a", "c"]);
}
