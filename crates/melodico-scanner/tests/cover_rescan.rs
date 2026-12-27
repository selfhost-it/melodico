//! An upgrade chooses again the covers that an earlier version lost to a read error.

mod common;

use common::{Lib, tags};

/// The cover of each album, with the hash and the stamp the scan saved in `file_values`.
async fn covers(lib: &Lib) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT json_array(title, cover_source, cover_ref, cover_hash,
                           json_extract(file_values, '$.cover_hash'),
                           json_extract(file_values, '$.cover_stamp'))
         FROM albums ORDER BY title",
    )
    .fetch_all(lib.db.read())
    .await
    .unwrap()
}

#[tokio::test]
async fn the_first_scan_after_migration_finds_the_covers_lost_to_a_read_error() {
    let lib = Lib::new().await;
    for folder in ["A", "B", "C"] {
        let tags = tags("Uno", "Lena Varo", folder);
        let path = format!("{folder}/01.flac");
        lib.add(&path, 300, 1, &tags);
        let jpeg = synthlib::image::jpeg("#a02020", &lib.path(&path)).unwrap();
        synthlib::tags::write(&lib.path(&path), &tags, Some(jpeg)).unwrap();
        synthlib::image::write("#20a020", &lib.path(&format!("{folder}/cover.jpg"))).unwrap();
    }
    lib.scan().await;
    let before = covers(&lib).await;

    // What an earlier version saved for good when it could not read any file of A, or the image of B.
    lib.exec(
        "UPDATE albums SET cover_source = 'none', cover_ref = NULL, cover_hash = NULL,
             file_values = json_set(file_values, '$.cover_source', 'none', '$.cover_ref', NULL,
                                    '$.cover_hash', NULL)
         WHERE title = 'A'",
    )
    .await;
    lib.exec(
        "UPDATE albums SET cover_source = 'embedded', cover_ref = 'B/01.flac', cover_hash = 'b',
             file_values = json_set(file_values, '$.cover_source', 'embedded',
                                    '$.cover_ref', 'B/01.flac', '$.cover_hash', 'b')
         WHERE title = 'B'",
    )
    .await;
    let lost = covers(&lib).await;
    lib.scan().await;
    assert_eq!(covers(&lib).await, lost);

    lib.exec(include_str!(
        "../../melodico-core/migrations/0051_cover_rescan.sql"
    ))
    .await;
    let again = "SELECT count(*) FROM albums
                 WHERE json_extract(file_values, '$.cover_stamp') IS NULL";
    assert_eq!(lib.count(again).await, 2);
    lib.scan().await;
    assert_eq!(covers(&lib).await, before);
}
