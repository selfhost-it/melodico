use super::*;

#[tokio::test]
async fn importing_only_album_fields_keeps_the_existing_track_index() {
    let lib = Lib::new().await;
    lib.add("A/01.flac", 300, 2, &tags("Audio", "Artist", "Original"));
    lib.scan().await;
    lib.exec("CREATE TRIGGER monitor_tracks BEFORE UPDATE ON tracks BEGIN SELECT RAISE(FAIL,'unexpected track write'); END").await;
    lib.exec("CREATE TRIGGER monitor_artists BEFORE DELETE ON track_artists BEGIN SELECT RAISE(FAIL,'unexpected credit change'); END").await;
    write(&lib, &document(1976, "Jazz"));
    partial(&lib, "A").await;
    assert_eq!(
        lib.count("SELECT count(*) FROM albums WHERE year=1976 AND title='From document'")
            .await,
        1
    );
    assert_eq!(
        lib.count("SELECT count(*) FROM tracks WHERE title='Audio'")
            .await,
        1
    );
}

#[tokio::test]
async fn first_import_replaces_an_old_gain_override_not_in_the_legacy_fallback() {
    let lib = Lib::new().await;
    let mut tagged = tags("Audio", "Artist", "Original");
    tagged.replaygain_track_gain = Some("-7.25 dB".into());
    lib.add("A/01.flac", 300, 2, &tagged);
    lib.scan().await;
    // A track moved from a different album can carry an old gain override.
    lib.exec(r#"UPDATE tracks SET override_values='{"replay_gain":{"track_gain":-4}}'"#)
        .await;
    write(&lib, &document(1976, "Jazz"));
    partial(&lib, "A").await;
    assert_eq!(
        state(&lib).await.visible["tracks"][0]["trackGain"]["value"],
        -7.25
    );
    assert_eq!(lib.count("SELECT count(*) FROM tracks WHERE json_extract(override_values,'$.replay_gain') IS NULL").await, 1);
}
