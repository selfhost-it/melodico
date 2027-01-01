use super::{Category::*, Destination::*};
use crate::{db::Db, db::testing::temp_db, settings};

#[tokio::test]
async fn each_storage_choice_survives_independent_saves_and_restart() {
    let (dir, db) = temp_db().await;
    let categories = [
        MusicMetadata,
        MusicCovers,
        MusicLyrics,
        ArtistMetadata,
        ArtistPhotos,
        AudiobookMetadata,
        AudiobookCovers,
    ];
    let load = async |db: &Db| {
        let mut connection = db.read().acquire().await.unwrap();
        let mut choices = [Data; 7];
        for (i, category) in categories.iter().enumerate() {
            choices[i] = category.read(&mut connection).await.unwrap();
        }
        choices
    };
    assert_eq!(load(&db).await, [Data; 7]);
    for bits in 0..128 {
        let mut expected = [Data; 7];
        for (i, category) in categories.iter().enumerate() {
            if bits & (1 << i) != 0 {
                expected[i] = Album;
            }
            settings::save(&db, &[category.setting(expected[i])])
                .await
                .unwrap();
        }
        assert_eq!(load(&db).await, expected);
    }
    settings::save(&db, &[MusicCovers.setting(Data)])
        .await
        .unwrap();
    db.close().await;
    let db = Db::open(dir.path()).await.unwrap();
    assert_eq!(
        load(&db).await,
        [Album, Data, Album, Album, Album, Album, Album]
    );
    settings::save(&db, &[(MusicLyrics.key(), r#""external""#.into())])
        .await
        .unwrap();
    assert_eq!(
        load(&db).await,
        [Album, Data, Data, Album, Album, Album, Album]
    );
    assert_eq!(
        settings::value(&db, "lyrics.mode")
            .await
            .unwrap()
            .as_deref(),
        Some(r#""automatic""#)
    );
}

#[tokio::test]
async fn saving_a_destination_waits_for_an_authorized_file_write_without_blocking_sqlite() {
    use futures_util::FutureExt;

    let (_dir, db) = temp_db().await;
    settings::save(&db, &[MusicMetadata.setting(Album)])
        .await
        .unwrap();
    let permit = MusicMetadata.album_permit(&db).await.unwrap().unwrap();
    let rows = [MusicMetadata.setting(Data)];
    let mut change = std::pin::pin!(settings::save(&db, &rows));
    // Poll once so the writer is queued. A new copy cannot sneak ahead of it.
    assert!(change.as_mut().now_or_never().is_none());
    assert!(db.storage_writes.try_read().is_err());
    settings::save(&db, &[("lyrics.mode", r#""off""#.into())])
        .await
        .unwrap();
    drop(permit);
    change.await.unwrap();
    assert!(MusicMetadata.album_permit(&db).await.unwrap().is_none());
}
