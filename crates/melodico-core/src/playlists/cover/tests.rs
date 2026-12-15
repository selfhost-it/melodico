use super::*;
use crate::playlists::tests::library;
use crate::playlists::{add, create};

/// Gives albums 1 and 2 of the test library a cover; track 3 (back for now: missing tracks cannot be
/// added) and a new track 5 are on album 2, a new track 4 on a new album 3 without a cover.
async fn covers(db: &Db) {
    let sql =
        "UPDATE albums SET cover_source = 'folder', cover_ref = 'a/cover.jpg', cover_hash = 'aa'
                   WHERE id = 1;
               INSERT INTO folders (id, path, parent_id, name, mtime)
                   VALUES (3, 'Two', NULL, 'Two', 0), (4, 'Three', NULL, 'Three', 0);
               INSERT INTO albums (id, folder_id, title, sort_title, cover_source, cover_ref,
                                   cover_hash)
                   VALUES (2, 3, 'Two', 'Two', 'deezer', '42', 'bb'),
                          (3, 4, 'Three', 'Three', 'none', NULL, NULL);
               UPDATE tracks SET album_id = 2, missing_since = NULL WHERE id = 3;
               INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime,
                                   fingerprint, track_no, title, sort_title, codec, container,
                                   is_lossless, is_hires)
                   VALUES (4, 3, 2, 'Artist/Album/04.flac', 1, 0, 'fp4', 4, 'Four', 'Four',
                           'flac', 'flac', 1, 0),
                          (5, 2, 2, 'Artist/Album/05.flac', 1, 0, 'fp5', 5, 'Five', 'Five',
                           'flac', 'flac', 1, 0);";
    sqlx::raw_sql(sql).execute(db.write()).await.unwrap();
}

fn file(name: &str) -> CoverFile {
    CoverFile {
        reference: format!("{name}.jpg"),
        hash: name.to_owned(),
    }
}

#[tokio::test]
async fn the_collage_takes_each_album_with_a_cover_once_in_order() {
    let (_dir, db) = library().await;
    covers(&db).await;
    let id = create(&db, 1, "Mix", "").await.unwrap();
    assert_eq!(collage_albums(&db, id).await.unwrap(), Some(vec![]));
    // Track 3 is missing, track 4 has no cover: album 2 comes with track 5, after album 1.
    add(&db, 1, id, &[4, 3, 2, 5, 1], None).await.unwrap();
    sqlx::query("UPDATE tracks SET missing_since = 100 WHERE id = 3")
        .execute(db.write())
        .await
        .unwrap();
    let albums = collage_albums(&db, id).await.unwrap().unwrap();
    let hashes: Vec<&str> = albums.iter().map(|a| a.hash.as_str()).collect();
    assert_eq!(hashes, ["aa", "bb"]);
    assert_eq!(
        (albums[1].source.as_str(), albums[1].reference.as_str()),
        ("deezer", "42")
    );
    assert_eq!(collage_albums(&db, 999).await.unwrap(), None);
}

#[tokio::test]
async fn an_upload_replaces_the_collage_until_the_owner_goes_back_to_it() {
    let (_dir, db) = library().await;
    let id = create(&db, 1, "Mix", "").await.unwrap();
    let (owner, change) = set_collage(&db, id, Some(&file("c1")))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((owner, change.shared), (1, false));
    // The same collage again changes nothing.
    assert_eq!(set_collage(&db, id, Some(&file("c1"))).await.unwrap(), None);
    assert_eq!(cover(&db, 1, id).await.unwrap(), Some(file("c1")));

    assert_eq!(
        set_upload(&db, 2, id, &file("u1")).await,
        Err(Error::NotFound)
    );
    set_upload(&db, 1, id, &file("u1")).await.unwrap();
    assert_eq!(collage_albums(&db, id).await.unwrap(), None);
    // A collage made meanwhile does not replace the upload.
    assert_eq!(set_collage(&db, id, Some(&file("c2"))).await.unwrap(), None);
    assert_eq!(cover(&db, 1, id).await.unwrap(), Some(file("u1")));
    // The collage it replaced stays, as the previous cover.
    assert_eq!(cover_files(&db).await.unwrap(), ["c1.jpg", "u1.jpg"]);

    use_collage(&db, 1, id).await.unwrap();
    assert_eq!(cover(&db, 1, id).await.unwrap(), None);
    assert!(
        set_collage(&db, id, Some(&file("c2")))
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(cover(&db, 1, id).await.unwrap(), Some(file("c2")));
    // Another user does not see a playlist that is not shared.
    assert_eq!(cover(&db, 2, id).await, Err(Error::NotFound));
}

async fn kind(db: &Db, id: i64) -> String {
    sqlx::query_scalar("SELECT cover_kind FROM playlists WHERE id = ?")
        .bind(id)
        .fetch_one(db.read())
        .await
        .unwrap()
}

#[tokio::test]
async fn the_previous_cover_comes_back_and_a_second_time_goes_again() {
    let (_dir, db) = library().await;
    let id = create(&db, 1, "Mix", "").await.unwrap();
    // The owner never changed the cover: nothing to go back to.
    assert!(matches!(
        use_previous(&db, 1, id).await,
        Err(Error::Invalid(_))
    ));
    assert!(
        !crate::playlists::show(&db, 1, id)
            .await
            .unwrap()
            .summary
            .has_previous
    );
    set_upload(&db, 1, id, &file("u1")).await.unwrap();
    set_ai(&db, 1, id, &file("a1")).await.unwrap();
    assert_eq!(
        (
            kind(&db, id).await.as_str(),
            cover(&db, 1, id).await.unwrap()
        ),
        ("ai", Some(file("a1")))
    );
    assert!(
        crate::playlists::show(&db, 1, id)
            .await
            .unwrap()
            .summary
            .has_previous
    );
    // The previous file stays, as it may come back.
    let mut files = cover_files(&db).await.unwrap();
    files.sort();
    assert_eq!(files, ["a1.jpg", "u1.jpg"]);

    assert_eq!(use_previous(&db, 2, id).await, Err(Error::NotFound));
    use_previous(&db, 1, id).await.unwrap();
    assert_eq!(
        (
            kind(&db, id).await.as_str(),
            cover(&db, 1, id).await.unwrap()
        ),
        ("upload", Some(file("u1")))
    );
    use_previous(&db, 1, id).await.unwrap();
    assert_eq!(
        (
            kind(&db, id).await.as_str(),
            cover(&db, 1, id).await.unwrap()
        ),
        ("ai", Some(file("a1")))
    );
    // "Collage", then back to the generated cover.
    use_collage(&db, 1, id).await.unwrap();
    assert_eq!(kind(&db, id).await, "collage");
    use_previous(&db, 1, id).await.unwrap();
    assert_eq!(
        (
            kind(&db, id).await.as_str(),
            cover(&db, 1, id).await.unwrap()
        ),
        ("ai", Some(file("a1")))
    );
}
