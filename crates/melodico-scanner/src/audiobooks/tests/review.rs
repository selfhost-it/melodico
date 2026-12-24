use std::fs;
use std::path::Path;

use melodico_core::db::testing::temp_db;
use melodico_core::events::Events;
use melodico_core::jobs::{Jobs, Trigger};

use super::{finished, wait};
use crate::job::{self, KIND};

fn encode(path: &Path, frequency: u32, metadata: &[&str]) {
    let source = format!("sine=frequency={frequency}:duration=1");
    assert!(
        std::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                &source
            ])
            .args(metadata)
            .arg(path)
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn track_zero_and_numbered_suffix_are_sorted_before_track_one() {
    let root = tempfile::tempdir().unwrap();
    let files = [
        ("Dedica.mp3", "track=0/5"),
        ("book_00.mp3", "track=5"),
        ("1.mp3", "track=1"),
    ];
    for (index, (name, track)) in (0u32..).zip(files) {
        encode(
            &root.path().join(name),
            100 + index * 100,
            &["-metadata", track],
        );
    }
    let catalog = super::super::read(
        root.path(),
        Path::new("ffprobe"),
        &crate::Scope::Full,
        crate::audiobooks::Cache::default(),
        || false,
    );
    let paths: Vec<_> = catalog.books[0]
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(paths.last(), Some(&"1.mp3"));
    assert!(paths[..2].contains(&"Dedica.mp3"));
    assert!(paths[..2].contains(&"book_00.mp3"));
}

#[test]
fn reads_private_mp4_ilst_atoms_from_the_probe() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("Book.m4a");
    encode(
        &path,
        330,
        &[
            "-metadata",
            "comment=Mia Vale",
            "-metadata",
            "grouping=Northern Tales",
            "-metadata",
            "title=2",
        ],
    );
    let mut bytes = fs::read(&path).unwrap();
    for (original, renamed) in [
        (b"\xa9cmt", b"\xa9nrt"),
        (b"\xa9grp", b"\xa9mvn"),
        (b"\xa9nam", b"\xa9mvi"),
    ] {
        let start = bytes.windows(4).position(|atom| atom == original).unwrap();
        bytes[start..start + 4].copy_from_slice(renamed);
    }
    fs::write(&path, bytes).unwrap();
    let catalog = super::super::read(
        root.path(),
        Path::new("ffprobe"),
        &crate::Scope::Full,
        crate::audiobooks::Cache::default(),
        || false,
    );
    let meta = &catalog.books[0].meta;
    assert_eq!(meta.narrators, ["Mia Vale"]);
    assert_eq!(meta.series.as_deref(), Some("Northern Tales"));
    assert_eq!(meta.series_index.map(f64::to_bits), Some(2.0_f64.to_bits()));
}

#[tokio::test]
async fn watches_only_the_selected_root_and_book() {
    let temp = tempfile::tempdir().unwrap();
    let books = temp.path().join("books");
    synthlib::audiobooks::build(&books).unwrap();
    let music = temp.path().join("music");
    fs::create_dir(&music).unwrap();
    encode(&music.join("track.mp3"), 556, &[]);
    let (_data, db) = temp_db().await;
    let events = Events::default();
    let work = job::with_audiobooks(
        db.clone(),
        events.clone(),
        Some(music),
        Some((books.clone(), "ffprobe".into())),
    );
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    sqlx::query("UPDATE audiobooks SET title = 'sentinel'")
        .execute(db.write())
        .await
        .unwrap();
    let id = jobs
        .start_with(
            KIND,
            Trigger::Watcher,
            serde_json::json!({"audiobooks": true, "folders": ["The Open Road"]}),
        )
        .await
        .unwrap();
    assert_eq!(wait(&db, id).await, "done");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audiobooks WHERE title = 'sentinel'")
            .fetch_one(db.read())
            .await
            .unwrap(),
        2
    );
    fs::rename(&books, temp.path().join("unmounted")).unwrap();
    let id = jobs
        .start_with(KIND, Trigger::Watcher, serde_json::json!({"folders": [""]}))
        .await
        .unwrap();
    assert_eq!(wait(&db, id).await, "done");
}

#[tokio::test]
async fn a_broken_symlink_leaves_its_book_untouched_and_probe_failure_is_reported() {
    let temp = tempfile::tempdir().unwrap();
    synthlib::audiobooks::build(temp.path()).unwrap();
    std::os::unix::fs::symlink(
        temp.path().join("missing"),
        temp.path().join("The Open Road/03.mp3"),
    )
    .unwrap();
    let (_data, db) = temp_db().await;
    let events = Events::default();
    let work = job::with_audiobooks(
        db.clone(),
        events.clone(),
        None,
        Some((temp.path().into(), "ffprobe".into())),
    );
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audiobooks")
            .fetch_one(db.read())
            .await
            .unwrap(),
        2
    );

    let (_data, db) = temp_db().await;
    let events = Events::default();
    let work = job::with_audiobooks(
        db.clone(),
        events.clone(),
        None,
        Some((temp.path().into(), temp.path().join("missing-ffprobe"))),
    );
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "failed");
    let error = sqlx::query_scalar::<_, String>("SELECT error FROM jobs WHERE state = 'failed'")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert!(error.contains("cannot start audiobook ffprobe"));
}

#[tokio::test]
async fn a_different_title_in_the_same_folder_does_not_inherit_the_book_id() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("books");
    synthlib::audiobooks::build(&root).unwrap();
    let (_data, db) = temp_db().await;
    let events = Events::default();
    let work = job::with_audiobooks(
        db.clone(),
        events.clone(),
        None,
        Some((root.clone(), "ffprobe".into())),
    );
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let active = || {
        sqlx::query_scalar::<_, i64>(
        "SELECT id FROM audiobooks WHERE folder_path = 'Northern Tales 2' AND missing_since IS NULL",
    ).fetch_one(db.read())
    };
    let original = active().await.unwrap();

    let original_file = root.join("Northern Tales 2/The Lighthouse.m4b");
    let backup = parent.path().join("original.m4b");
    fs::rename(&original_file, &backup).unwrap();
    let replacement = root.join("Northern Tales 2/replacement.mp3");
    encode(&replacement, 969, &["-metadata", "album=Another Book"]);
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_ne!(active().await.unwrap(), original);

    fs::remove_file(replacement).unwrap();
    fs::rename(backup, original_file).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(active().await.unwrap(), original);
}

#[tokio::test]
async fn an_unmounted_root_consumes_its_confirmation() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("books");
    synthlib::audiobooks::build(&root).unwrap();
    let (_data, db) = temp_db().await;
    let events = Events::default();
    let work = job::with_audiobooks(
        db.clone(),
        events.clone(),
        None,
        Some((root.clone(), "ffprobe".into())),
    );
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");

    crate::confirm_audiobook_removal(&db).await.unwrap();
    fs::rename(&root, parent.path().join("unmounted")).unwrap();
    assert_eq!(finished(&db, &jobs).await, "failed");
    fs::create_dir(&root).unwrap();
    assert_eq!(finished(&db, &jobs).await, "failed");
    let active =
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audiobooks WHERE missing_since IS NULL")
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(active, 3);
}

#[tokio::test]
async fn retagging_the_only_book_keeps_its_identity() {
    let fixtures = tempfile::tempdir().unwrap();
    synthlib::audiobooks::build(fixtures.path()).unwrap();
    let root = tempfile::tempdir().unwrap();
    let relative = "Northern Tales 2/The Lighthouse.m4b";
    let book = root.path().join(relative);
    fs::create_dir(book.parent().unwrap()).unwrap();
    fs::copy(fixtures.path().join(relative), &book).unwrap();
    let (_data, db) = temp_db().await;
    let events = Events::default();
    let work = job::with_audiobooks(
        db.clone(),
        events.clone(),
        None,
        Some((root.path().into(), "ffprobe".into())),
    );
    let jobs = Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let active = || {
        sqlx::query_as::<_, (i64, String)>(
            "SELECT id, narrators FROM audiobooks WHERE missing_since IS NULL",
        )
        .fetch_one(db.read())
    };
    let (id, _) = active().await.unwrap();

    let rewritten = fixtures.path().join("retagged.m4b");
    assert!(
        std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-i"])
            .arg(&book)
            .args([
                "-map",
                "0:a",
                "-map_metadata",
                "0",
                "-map_chapters",
                "0",
                "-c",
                "copy",
                "-movflags",
                "use_metadata_tags",
                "-metadata",
                "narrator=A different narrator name"
            ])
            .arg(&rewritten)
            .status()
            .unwrap()
            .success()
    );
    assert_ne!(
        crate::fingerprint::fingerprint(&book).unwrap(),
        crate::fingerprint::fingerprint(&rewritten).unwrap()
    );
    fs::rename(rewritten, book).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(
        active().await.unwrap(),
        (id, r#"["A different narrator name"]"#.into())
    );
}
