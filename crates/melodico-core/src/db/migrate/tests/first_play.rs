use super::{Db, FILE, MIGRATOR, Migrator};
use crate::settings::{
    self,
    storage::{
        Category::MusicLyrics,
        Destination::{Album, Data},
    },
};

#[tokio::test]
async fn upgrading_preserves_implicit_local_only_and_explicit_lyrics_choices() {
    // Build the old schema once. Copy only a closed database with its WAL flushed.
    let old = tempfile::tempdir().unwrap();
    let migrations = MIGRATOR
        .iter()
        .filter(|m| m.version <= 58)
        .cloned()
        .collect();
    let previous = Migrator::with_migrations(migrations);
    Db::open_with(old.path(), &previous)
        .await
        .unwrap()
        .close()
        .await;
    for (has_user, saved, mode, storage) in [
        (false, None, None, Data),
        (true, None, None, Data),
        (
            true,
            Some(r#"{"mode":"on_demand","storage":"album"}"#),
            Some("on_demand"),
            Album,
        ),
        (
            false,
            Some(r#"{"mode":"off","storage":"data"}"#),
            Some("off"),
            Data,
        ),
        (
            true,
            Some(r#"{"mode":"automatic","storage":"external"}"#),
            Some("automatic"),
            Data,
        ),
        (
            true,
            Some(r#"{"mode":"on_demand","storage":"external"}"#),
            Some("on_demand"),
            Data,
        ),
        (
            false,
            Some(r#"{"mode":"off","storage":"external"}"#),
            Some("off"),
            Data,
        ),
        (false, Some(r#"{"mode":"automatic"}"#), None, Data),
        (
            false,
            Some(r#"{"mode":"automatic","storage":"other"}"#),
            None,
            Data,
        ),
        (
            false,
            Some(r#"{"mode":"automatic","storage":"album","extra":0}"#),
            None,
            Data,
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(old.path().join(FILE), dir.path().join(FILE)).unwrap();
        let db = Db::open_with(dir.path(), &previous).await.unwrap();
        if has_user {
            sqlx::query("INSERT INTO users (username,display_name) VALUES ('ada','Ada')")
                .execute(db.write())
                .await
                .unwrap();
        }
        if let Some(value) = saved {
            settings::save(&db, &[("lyrics", value.into())])
                .await
                .unwrap();
        }
        db.close().await;
        for _ in 0..2 {
            let db = Db::open(dir.path()).await.unwrap();
            assert!(settings::value(&db, "lyrics").await.unwrap().is_none());
            assert_eq!(
                settings::value(&db, "lyrics.mode").await.unwrap(),
                mode.map(|m| serde_json::json!(m).to_string())
            );
            assert_eq!(
                MusicLyrics
                    .read(&mut db.read().acquire().await.unwrap())
                    .await
                    .unwrap(),
                storage
            );
            db.close().await;
        }
    }
}

#[tokio::test]
async fn first_start_sets_playback_lookup_once_before_account_creation() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    let saved = settings::value(&db, "lyrics.mode").await.unwrap().unwrap();
    assert_eq!(saved, r#""automatic""#);
    let off = r#""off""#;
    settings::save(&db, &[("lyrics.mode", off.into())])
        .await
        .unwrap();
    db.close().await;
    let db = Db::open(dir.path()).await.unwrap();
    assert_eq!(
        settings::value(&db, "lyrics.mode")
            .await
            .unwrap()
            .as_deref(),
        Some(off)
    );
}
