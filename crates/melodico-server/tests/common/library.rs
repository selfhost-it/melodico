//! A small music library for the tests of the library API: two albums of two artists, a guest, two
//! genres, and the helpers that give a user ratings, favorites and plays.

use melodico_core::db::Db;

/// "Kind of Blue" (1959) of Miles Davis, with John Coltrane as a guest on "So What", and "Pastel
/// Blues" (1965) of Nina Simone, added later. A third album has only a missing track. "Blue in
/// Green" has no tags.
pub const LIBRARY: &str = r"
INSERT INTO folders (id, path, parent_id, name, mtime) VALUES
    (1, 'Miles Davis', NULL, 'Miles Davis', 0),
    (2, 'Miles Davis/Kind of Blue', 1, 'Kind of Blue', 0),
    (3, 'Nina Simone', NULL, 'Nina Simone', 0),
    (4, 'Nina Simone/Pastel Blues', 3, 'Pastel Blues', 0),
    (5, 'Nina Simone/Gone', 3, 'Gone', 0);
INSERT INTO artists (id, name, sort_name, name_norm, album_count, track_count, featured_count) VALUES
    (1, 'Miles Davis', 'miles davis', 'miles davis', 1, 2, 0),
    (2, 'Nina Simone', 'nina simone', 'nina simone', 1, 1, 0),
    (3, 'John Coltrane', 'john coltrane', 'john coltrane', 0, 0, 1);
INSERT INTO genres (id, name, name_norm) VALUES (1, 'Jazz', 'jazz'), (2, 'Soul', 'soul');
INSERT INTO albums (id, folder_id, title, sort_title, album_artist_id, year, genre_primary_id,
                    track_count, disc_count, duration_ms, total_size, format_summary, added_at)
    VALUES
    (1, 2, 'Kind of Blue', 'kind of blue', 1, 1959, 1, 2, 1, 900000, 3000, 'FLAC 24/96', 100),
    (2, 4, 'Pastel Blues', 'pastel blues', 2, 1965, 2, 1, 1, 600000, 500, 'MP3 320', 200),
    (3, 5, 'Gone', 'gone', 2, 1970, NULL, 0, 0, 0, 0, NULL, 300);
INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint, disc_no,
                    track_no, title, sort_title, duration_ms, bitrate, sample_rate, bit_depth, codec,
                    container, is_lossless, is_hires, added_at, missing_since) VALUES
    (1, 1, 2, 'Miles Davis/Kind of Blue/01 So What.flac', 2000, 0, 'fp1', 1, 1, 'So What',
     'so what', 540000, 2900, 96000, 24, 'flac', 'flac', 1, 1, 100, NULL),
    (2, 1, 2, 'Miles Davis/Kind of Blue/02 Blue in Green.flac', 1000, 0, 'fp2', 1, 2,
     'Blue in Green', 'blue in green', 360000, 2800, 96000, 24, 'flac', 'flac', 1, 1, 100, NULL),
    (3, 2, 4, 'Nina Simone/Pastel Blues/01 Sinnerman.mp3', 500, 0, 'fp3', 1, 1, 'Sinnerman',
     'sinnerman', 600000, 320, 44100, NULL, 'mp3', 'mp3', 0, 0, 200, NULL),
    (4, 3, 5, 'Nina Simone/Gone/01 Lost.mp3', 500, 0, 'fp4', 1, 1, 'Lost', 'lost', 100000, 320,
     44100, NULL, 'mp3', 'mp3', 0, 0, 300, 400);
INSERT INTO track_artists (track_id, artist_id, role, position) VALUES
    (1, 1, 'primary', 0), (1, 3, 'featured', 1), (2, 1, 'primary', 0), (3, 2, 'primary', 0),
    (4, 2, 'primary', 0);
INSERT INTO track_genres (track_id, genre_id, position) VALUES
    (1, 1, 0), (2, 1, 0), (3, 2, 0), (3, 1, 1);
INSERT INTO album_genres (album_id, genre_id, is_primary) VALUES (1, 1, 1), (2, 2, 1), (2, 1, 0);
UPDATE tracks SET file_tags = json_object('title', title) WHERE id <> 2;
";

/// Writes the files of the present tracks of [`LIBRARY`] in `music_dir`, with a cover.
pub fn write_files(music_dir: &std::path::Path) {
    let album = music_dir.join("Miles Davis/Kind of Blue");
    std::fs::create_dir_all(&album).unwrap();
    std::fs::write(album.join("01 So What.flac"), b"flac").unwrap();
    std::fs::write(album.join("02 Blue in Green.flac"), b"flac").unwrap();
    std::fs::write(album.join("cover.jpg"), b"jpeg!").unwrap();
    let album = music_dir.join("Nina Simone/Pastel Blues");
    std::fs::create_dir_all(&album).unwrap();
    std::fs::write(album.join("01 Sinnerman.mp3"), b"mp3").unwrap();
}

/// A PNG of 800 × 400 as the cover of "Kind of Blue" (album 1), after [`write_files`].
pub async fn cover(db: &Db, music_dir: &std::path::Path) {
    let image = image::RgbImage::from_pixel(800, 400, image::Rgb([30, 90, 160]));
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let png = png.into_inner();
    let reference = "Miles Davis/Kind of Blue/cover.png";
    std::fs::write(music_dir.join(reference), &png).unwrap();
    sqlx::query(
        "UPDATE albums SET cover_source = 'folder', cover_ref = ?, cover_hash = ? WHERE id = 1",
    )
    .bind(reference)
    .bind(melodico_scanner::covers::hash(&png))
    .execute(db.write())
    .await
    .unwrap();
}

/// Loads [`LIBRARY`].
pub async fn load(db: &Db) {
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
}

/// The `rating` of `user` for the `kind` (`track`, `album` or `artist`) `id`.
pub async fn rate(db: &Db, user: i64, kind: &str, id: i64, rating: i64) {
    sqlx::query("INSERT INTO ratings (user_id, kind, ref_id, rating) VALUES (?, ?, ?, ?)")
        .bind(user)
        .bind(kind)
        .bind(id)
        .bind(rating)
        .execute(db.write())
        .await
        .unwrap();
}

/// A favorite of `user`.
pub async fn favor(db: &Db, user: i64, kind: &str, id: i64) {
    sqlx::query("INSERT INTO favorites (user_id, kind, ref_id) VALUES (?, ?, ?)")
        .bind(user)
        .bind(kind)
        .bind(id)
        .execute(db.write())
        .await
        .unwrap();
}

/// A play of the track `track` by `user` at `at` (Unix seconds).
pub async fn play(db: &Db, user: i64, track: i64, at: i64) {
    sqlx::query(
        "INSERT INTO plays (user_id, track_id, played_at, listened_ms, source, client) \
         VALUES (?, ?, ?, 60000, 'web', 'melodico web')",
    )
    .bind(user)
    .bind(track)
    .bind(at)
    .execute(db.write())
    .await
    .unwrap();
}
