//! An upgrade reads the new tags once, preserving existing tracks.

mod common;

use common::{Lib, tags};
use serde_json::{Value, json};

async fn stored(lib: &Lib, id: i64) -> Value {
    let text: String = sqlx::query_scalar("SELECT file_tags FROM tracks WHERE id = ?")
        .bind(id)
        .fetch_one(lib.db.read())
        .await
        .unwrap();
    serde_json::from_str::<Value>(&text).unwrap()["replay_gain"].clone()
}

#[tokio::test]
async fn the_first_scan_after_migration_restores_replay_gain_without_changing_ids() {
    let lib = Lib::new().await;
    let mut tagged = tags("Uno", "Lena Varo", "A");
    tagged.replaygain_track_gain = Some("-7.23 dB".into());
    tagged.replaygain_track_peak = Some("0.988553".into());
    tagged.replaygain_album_gain = Some("-6.5 dB".into());
    tagged.replaygain_album_peak = Some("1.0".into());
    lib.add("A/01.flac", 300, 1, &tagged);
    lib.add("A/02.flac", 400, 1, &tags("Due", "Lena Varo", "A"));
    assert_eq!(lib.scan().await.added, 2);
    let first = lib.id("A/01.flac").await;
    let second = lib.id("A/02.flac").await;
    let expected = json!({
        "track_gain": -7.23, "track_peak": 0.988_553, "album_gain": -6.5, "album_peak": 1.0
    });
    assert_eq!(stored(&lib, first).await, expected);

    lib.exec("UPDATE tracks SET file_tags = json_remove(file_tags, '$.replay_gain')")
        .await;
    assert_eq!(stored(&lib, first).await, Value::Null);
    lib.exec(include_str!(
        "../../melodico-core/migrations/0049_replay_gain_rescan.sql"
    ))
    .await;
    assert_eq!(lib.scan().await.changed, 2);
    assert_eq!(lib.id("A/01.flac").await, first);
    assert_eq!(lib.id("A/02.flac").await, second);
    assert_eq!(stored(&lib, first).await, expected);
    assert_eq!(stored(&lib, second).await, Value::Null);
    assert_eq!(lib.scan().await.unchanged, 2);
}
