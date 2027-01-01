mod common;

use std::io::ErrorKind;
use std::path::Path;

use common::{Lib, tags};
use melodico_core::metrics::{CollectionHistory, LibraryKind, metrics};
use melodico_scanner::publish::{self, Target};

#[tokio::test]
async fn ignored_pending_saves_and_conflicts_still_count_until_repaired() {
    let lib = Lib::new().await;
    lib.add("One/x.flac", 300, 1, &tags("Private", "X", "One"));
    lib.scan().await;
    let db = &lib.db;
    sqlx::raw_sql(
        "INSERT INTO album_documents (album_id,state) SELECT id,json_object('pending',1)
        FROM albums WHERE track_count > 0 ON CONFLICT(album_id) DO UPDATE SET state=excluded.state;
        INSERT INTO sync_issues(library,slot,revision,summary,detected_at,ignored_at)
        SELECT 'music','metadata:'||album_id,'a','{}',123,124 FROM album_documents",
    )
    .execute(db.write())
    .await
    .unwrap();
    let mut history = CollectionHistory::default();
    history.refresh(db).await.unwrap();
    let text = metrics().render(db);
    assert!(text.contains(r#"collection_pending{library="music",kind="metadata"} 1"#));
    assert!(text.contains(r#"collection_oldest_pending_timestamp_seconds{library="music"} 123"#));
    sqlx::query(
        "UPDATE album_documents SET state=json_set(state,'$.conflicts',json_array('title'))",
    )
    .execute(db.write())
    .await
    .unwrap();
    history.refresh(db).await.unwrap();
    let conflicts = metrics().render(db);
    assert!(conflicts.contains(r#"collection_conflicts{library="music",kind="metadata"} 1"#));
    assert!(conflicts.contains(r#"collection_pending{library="music",kind="metadata"} 0"#));
    assert!(!conflicts.contains(r#"collection_oldest_pending_timestamp_seconds{library="music"}"#));
    sqlx::query("UPDATE album_documents SET state='{}'")
        .execute(db.write())
        .await
        .unwrap();
    history.refresh(db).await.unwrap();
    let denied = std::io::Error::from(ErrorKind::ReadOnlyFilesystem);
    for _ in 0..2 {
        LibraryKind::Music.collection_write(Some(&denied));
    }
    let publish = || publish::write(&lib.root, Path::new("One"), Target::Cover, b"new", None);
    publish().unwrap();
    assert_eq!(publish().unwrap_err().kind(), ErrorKind::AlreadyExists);
    let repaired = metrics().render(db);
    assert!(repaired.contains(r#"collection_conflicts{library="music",kind="metadata"} 0"#));
    assert!(repaired.contains(r#"collection_writes_total{library="music",result="ok"} 1"#));
    assert!(repaired.contains(r#"collection_writes_total{library="music",result="conflict"} 1"#));
    assert!(repaired.contains(r#"collection_writes_total{library="music",result="read_only"} 2"#));
    assert!(!repaired.contains("Private"));
    verify_shared_saves(db).await;
    verify_saved_ages(db).await;
}

async fn verify_saved_ages(db: &melodico_core::db::Db) {
    // The transfer stores an artist id for a portrait. The save view keys
    // portraits by album. Its ordinary and transfer notices may both survive.
    sqlx::raw_sql(
        "INSERT INTO collection_failures(album_id,kind,item_id,reason,revision,conflict)
             SELECT id,'portrait',777,'io','r',0 FROM albums;
         INSERT INTO sync_issues(library,slot,revision,summary,detected_at,ignored_at)
             SELECT 'music','artist_photo:'||id,'a','{}',10,11 FROM albums;
         INSERT INTO sync_issues(library,slot,revision,summary,detected_at)
             SELECT 'music','transfer:'||id||':portrait:777','b','{}',20 FROM albums",
    )
    .execute(db.write())
    .await
    .unwrap();
    for timestamp in [10, 20, 30] {
        let mut restarted = CollectionHistory::default();
        restarted.refresh(db).await.unwrap();
        let text = metrics().render(db);
        assert!(text.contains(r#"collection_pending{library="music",kind="artwork"} 1"#));
        assert!(text.contains(&format!(
            r#"collection_oldest_pending_timestamp_seconds{{library="music"}} {timestamp}"#
        )));
        if timestamp == 10 {
            sqlx::query("UPDATE sync_issues SET resolved_at=99 WHERE slot GLOB 'artist_photo:*'")
                .execute(db.write())
                .await
                .unwrap();
        } else if timestamp == 20 {
            sqlx::raw_sql(
                "DELETE FROM collection_failures;
                 INSERT INTO collection_failures(album_id,kind,item_id,reason,revision,conflict)
                     SELECT id,'cover',888,'io','r',0 FROM albums;
                 INSERT INTO sync_issues(library,slot,revision,summary,detected_at,ignored_at)
                     SELECT 'music','transfer:'||id||':cover:888','c','{}',30,31 FROM albums",
            )
            .execute(db.write())
            .await
            .unwrap();
        }
    }
}

async fn verify_shared_saves(db: &melodico_core::db::Db) {
    sqlx::raw_sql(
        "INSERT INTO shared_profiles(artist_id,uuid,pending) SELECT artist_id,uuid,1 FROM artist_profiles;
         INSERT INTO shared_portraits(artist_id,uuid,pending) SELECT artist_id,uuid,1 FROM artist_profiles;
         INSERT INTO sync_issues(library,slot,revision,summary,detected_at)
             SELECT 'music','shared_profile:'||artist_id,'a','{}',50 FROM shared_profiles
             UNION ALL SELECT 'music','shared_photo:'||artist_id,'b','{}',60 FROM shared_portraits"
    ).execute(db.write()).await.unwrap();
    for timestamp in [50, 60] {
        CollectionHistory::default().refresh(db).await.unwrap();
        let text = metrics().render(db);
        assert!(text.contains(&format!(
            r#"collection_oldest_pending_timestamp_seconds{{library="music"}} {timestamp}"#
        )));
        assert!(text.contains(r#"collection_pending{library="music",kind="artwork"} 1"#));
        if timestamp == 50 {
            assert!(text.contains(r#"collection_pending{library="music",kind="metadata"} 1"#));
            sqlx::query("DELETE FROM shared_profiles")
                .execute(db.write())
                .await
                .unwrap();
        }
    }
    sqlx::query("DELETE FROM shared_portraits")
        .execute(db.write())
        .await
        .unwrap();
}
