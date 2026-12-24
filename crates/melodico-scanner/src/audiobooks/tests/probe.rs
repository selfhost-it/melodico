use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use melodico_core::db::{Db, testing::temp_db};
use melodico_core::events::Events;
use melodico_core::jobs::{Jobs, Trigger};

use super::{finished, wait};
use crate::job::{self, KIND};

async fn setup(db: &Db, root: &Path, script: &str) -> Jobs {
    let probe = root.join("probe");
    fs::write(
        &probe,
        format!("#!/bin/sh\n[ \"$1\" = -version ] && exit 0\n{script}"),
    )
    .unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o700)).unwrap();
    let events = Events::default();
    let books = Some((root.to_owned(), probe));
    let work = job::with_audiobooks(db.clone(), events.clone(), None, books);
    Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap()
}

fn tone(path: &Path) {
    synthlib::format::encode(
        synthlib::format::by_name("flac-16-44").unwrap(),
        synthlib::format::Tone {
            frequency: 440,
            seconds: 1,
        },
        path,
    )
    .unwrap();
}

#[tokio::test]
async fn metadata_and_chapters_follow_sorted_files_and_millisecond_rounding() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("10.flac");
    tone(&first);
    fs::copy(&first, root.path().join("2.flac")).unwrap();
    let (_data, db) = temp_db().await;
    let jobs = setup(
        &db,
        root.path(),
        r#"
case "$*" in
  *10.flac)
    echo '{
      "streams":[{"codec_name":"pcm_s16le"}],
      "format":{"tags":{"TRACKNUMBER":"0/2","Album":"  Book  ","Author":"Writer",
        "albumartist":" Ada ","[169]nrt":" Mia ","composer":"Other","©mvn":" Series ",
        "movement_index":"1.5","description":"  ","SYNOPSIS":" Plot ","comment":"Other"}},
      "chapters":[
        {"start_time":"0.500500","end_time":"1.9","tags":{"title":" "}},
        {"start_time":"0.100000","end_time":"0.500499","tags":{"TITLE":" Intro "}},
        {"start_time":"-0.123","end_time":"0.6"},
        {"start_time":"0.123x","end_time":"0.6"},
        {"start_time":"0.1102","end_time":"0.1103"},
        {"start_time":"9223372036854776","end_time":"1"}
      ]}' ;;
  *)
    echo '{"streams":[{"codec_name":"unknown"}],"format":{"tags":{"album":"Other"}},
      "chapters":[{"start_time":"2","end_time":"3"}]}' ;;
esac
"#,
    )
    .await;
    assert_eq!(finished(&db, &jobs).await, "done");
    let book: String = sqlx::query_scalar(
        "SELECT json_array(title,json(authors),json(narrators),series,series_index,description)
         FROM audiobooks",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(book, r#"["Book",["Ada"],["Mia"],"Series",1.5,"Plot"]"#);
    let chapters = sqlx::query_as::<_, (String, String, String, i64, i64, i64)>(
        "SELECT f.path,f.codec,c.title,c.start_ms,c.end_ms,c.file_offset_ms
         FROM audiobook_chapters c JOIN audiobook_files f ON c.file_id=f.id ORDER BY c.idx",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    let rows: Vec<_> = chapters
        .iter()
        .map(|(p, c, t, s, e, o)| (p.as_str(), c.as_str(), t.as_str(), *s, *e, *o))
        .collect();
    assert_eq!(
        rows,
        [
            ("10.flac", "pcm", "Intro", 0, 500, 0),
            ("10.flac", "pcm", "Capitolo 2", 501, 1000, 501),
            ("2.flac", "flac", "Capitolo 3", 1000, 2000, 0),
        ]
    );
}

#[tokio::test]
async fn failed_file_or_missing_probe_preserves_the_whole_stored_book() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("1.flac");
    tone(&first);
    let (_data, db) = temp_db().await;
    let jobs = setup(
        &db,
        root.path(),
        r#"case "$*" in *broken.flac) exit 1 ;; esac
echo '{"format":{"tags":{"Album":"Original"}}}'"#,
    )
    .await;
    assert_eq!(finished(&db, &jobs).await, "done");
    let snapshot = || {
        sqlx::query_as::<_, (i64, String, i64, String, i64, String)>(
            "SELECT b.id,b.title,f.id,f.path,c.idx,c.title FROM audiobooks b
             JOIN audiobook_files f ON b.id=f.book_id
             JOIN audiobook_chapters c ON f.id=c.file_id WHERE b.missing_since IS NULL",
        )
        .fetch_all(db.read())
    };
    let before = snapshot().await.unwrap();
    assert_eq!(before.len(), 1);
    fs::copy(&first, root.path().join("2.flac")).unwrap();
    let broken = root.path().join("broken.flac");
    fs::copy(&first, &broken).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(snapshot().await.unwrap(), before);
    fs::remove_file(broken).unwrap();
    fs::remove_file(root.path().join("probe")).unwrap();
    assert_eq!(finished(&db, &jobs).await, "failed");
    assert_eq!(snapshot().await.unwrap(), before);
}

#[tokio::test]
async fn cancelling_during_a_large_book_skips_all_later_probes_and_writes() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("1.flac");
    tone(&first);
    for index in 2..=128 {
        fs::copy(&first, root.path().join(format!("{index}.flac"))).unwrap();
    }
    let (_data, db) = temp_db().await;
    let jobs = setup(
        &db,
        root.path(),
        r#"
echo called >> "$0.calls"
while [ -f "$0.hold" ]; do sleep 0.01; done
echo '{}'"#,
    )
    .await;
    let hold = root.path().join("probe.hold");
    let calls = root.path().join("probe.calls");
    fs::write(&hold, "").unwrap();
    let id = jobs.start(KIND, Trigger::User(1)).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while !calls.exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert!(jobs.cancel(KIND).await);
    fs::remove_file(hold).unwrap();
    assert_eq!(wait(&db, id).await, "cancelled");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audiobooks")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(count, 0);
    assert_eq!(fs::read_to_string(calls).unwrap(), "called\n");
}
