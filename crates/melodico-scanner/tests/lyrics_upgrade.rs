//! An upgrade must count embedded lyrics even on tracks that never change.
mod common;

use common::{Lib, tags};
use lofty::prelude::{ItemKey, TagExt, TaggedFileExt};
use melodico_core::library::lyrics::counts;

#[tokio::test]
async fn next_scan_indexes_old_tracks_once_and_preserves_recording_ids() {
    let lib = Lib::new().await;
    for (number, lyrics) in [(1, "[00:01]timed"), (2, "plain")] {
        let path = format!("Collection/{number}.flac");
        lib.add(
            &path,
            330 * number,
            2,
            &tags("Track", "Artist", "Collection"),
        );
        let file = lib.path(&path);
        let mut audio = lofty::read_from_path(&file).unwrap();
        let tag = audio.primary_tag_mut().unwrap();
        tag.insert_text(ItemKey::Lyrics, lyrics.into());
        tag.save_to_path(&file, lofty::config::WriteOptions::default())
            .unwrap();
    }
    assert_eq!(lib.scan().await.added, 2);
    let id = lib.id("Collection/1.flac").await;
    sqlx::raw_sql(
        "DROP TABLE lyrics_batch_tracks;
         DROP TABLE lyrics_batch;
         UPDATE tracks SET file_tags=json_remove(file_tags,'$.embedded_lyrics');",
    )
    .execute(lib.db.write())
    .await
    .unwrap();
    assert_eq!(lib.scan().await.unchanged, 2);
    assert_eq!(counts(&lib.db).await.unwrap().todo, 2);

    sqlx::raw_sql(include_str!(
        "../../melodico-core/migrations/0063_lyrics_batch.sql"
    ))
    .execute(lib.db.write())
    .await
    .unwrap();
    assert_eq!(lib.scan().await.changed, 2);
    assert_eq!(lib.id("Collection/1.flac").await, id);
    let summary = counts(&lib.db).await.unwrap();
    assert_eq!((summary.synced, summary.plain, summary.todo), (1, 1, 0));
    assert_eq!(lib.scan().await.unchanged, 2);
}
