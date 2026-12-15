//! Temporary migrated databases for tests: always in this crate's tests, behind the `test-util`
//! feature for other crates.

use tempfile::TempDir;

use super::Db;

/// A new database with every migration in a temporary `data_dir`. Dropping the `TempDir` deletes
/// it: keep the `TempDir` as long as the database.
pub async fn temp_db() -> (TempDir, Db) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let db = Db::open(dir.path()).await.expect("a new database opens");
    (dir, db)
}

/// A small library: the album `Artist/Album` with two tracks, a guest on the first, two genres. Load
/// it with `sqlx::raw_sql(LIBRARY).execute(db.write())`.
pub const LIBRARY: &str = r#"
INSERT INTO folders (id, path, parent_id, name, mtime) VALUES
    (1, 'Artist', NULL, 'Artist', 0),
    (2, 'Artist/Album', 1, 'Album', 0);
INSERT INTO artists (id, name, sort_name, name_norm) VALUES
    (1, 'Artist', 'Artist', 'artist'),
    (2, 'Guest', 'Guest', 'guest');
INSERT INTO genres (id, name, name_norm) VALUES (1, 'Jazz', 'jazz'), (2, 'Soul', 'soul');
INSERT INTO albums (id, folder_id, title, sort_title, album_artist_id, genre_primary_id, file_values)
    VALUES (1, 2, 'Album', 'Album', 1, 1, '{"title":"Album"}');
INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint, track_no, title,
                    sort_title, codec, container, is_lossless, is_hires) VALUES
    (1, 1, 2, 'Artist/Album/01.flac', 1000, 0, 'fp1', 1, 'One', 'One', 'flac', 'flac', 1, 0),
    (2, 1, 2, 'Artist/Album/02.flac', 2000, 0, 'fp2', 2, 'Two', 'Two', 'flac', 'flac', 1, 0);
INSERT INTO track_artists (track_id, artist_id, role, position) VALUES
    (1, 1, 'primary', 0),
    (1, 2, 'featured', 1),
    (2, 1, 'primary', 0);
INSERT INTO track_genres (track_id, genre_id, position) VALUES (1, 1, 0), (1, 2, 1), (2, 1, 0);
INSERT INTO album_genres (album_id, genre_id, is_primary) VALUES (1, 1, 1), (1, 2, 0);
"#;

/// Two users with ratings, favorites, a disabled track and plays on `LIBRARY`, loaded after it.
pub const USER_DATA: &str = r"
INSERT INTO users (id, username, display_name) VALUES (1, 'anna', 'Anna'), (2, 'bruno', 'Bruno');
INSERT INTO ratings (user_id, kind, ref_id, rating) VALUES
    (1, 'track', 1, 5),
    (1, 'album', 1, 4),
    (1, 'artist', 2, 3),
    (2, 'track', 1, 2);
INSERT INTO favorites (user_id, kind, ref_id) VALUES (1, 'track', 2), (1, 'album', 1), (2, 'artist', 1);
INSERT INTO disabled_tracks (user_id, track_id) VALUES (1, 2);
INSERT INTO plays (user_id, track_id, played_at, listened_ms, source, client) VALUES
    (1, 1, 100, 200000, 'web', 'melodico web'),
    (1, 1, 300, 180000, 'web', 'melodico web'),
    (1, 1, 200, 30000, 'subsonic', 'Symfonium'),
    (1, 2, 150, 240000, 'subsonic', 'Symfonium'),
    (2, 1, 400, 200000, 'web', NULL);
";
