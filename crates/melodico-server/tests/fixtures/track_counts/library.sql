-- Synthetic 100k library with both track and fallback album years.
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 800)
INSERT INTO artists (id, name, sort_name, name_norm)
    SELECT i, 'Artist ' || i, 'artist ' || i, 'artist ' || i FROM n;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 8000)
INSERT INTO folders (id, path, name, mtime) SELECT i, 'Folder ' || i, 'Folder ' || i, 0 FROM n;
INSERT INTO albums (id, folder_id, title, sort_title, album_artist_id, year, added_at)
    SELECT id, id, 'Album ' || id, 'album ' || id, 1 + id % 800, 1960 + id % 66, id FROM folders;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 100000)
INSERT INTO tracks (id, album_id, folder_id, path, file_size, file_mtime, fingerprint, track_no,
                    title, sort_title, duration_ms, codec, container, is_lossless, is_hires, year, missing_since)
    SELECT i, 1 + (i - 1) % 8000, 1 + (i - 1) % 8000, 'track ' || i, 1000, 0, 'fp' || i,
           1 + (i - 1) / 8000, 'Track ' || i, 'track ' || i, 240000,
           CASE WHEN i % 2 THEN 'flac' ELSE 'mp3' END, CASE WHEN i % 2 THEN 'flac' ELSE 'mp3' END,
           i % 2, i % 16 = 1, CASE WHEN i % 3 THEN 1960 + i % 66 END,
           CASE WHEN i % 101 = 0 THEN 1 END FROM n;
INSERT INTO track_artists (track_id, artist_id, role, position)
    SELECT t.id, 1 + t.album_id % 800, 'primary', 0 FROM tracks AS t;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20)
INSERT INTO genres (id, name, name_norm)
    SELECT i, 'Genre ' || i, 'genre ' || i FROM n;
INSERT INTO track_genres (track_id, genre_id, position)
    SELECT id, 1 + (album_id - 1) % 20, 0 FROM tracks;
INSERT INTO track_genres (track_id, genre_id, position)
    SELECT id, 1 + album_id % 20, 1 FROM tracks WHERE id % 17 = 0;
INSERT INTO favorites (user_id, kind, ref_id)
    SELECT u.id, 'track', t.id FROM users u CROSS JOIN tracks t
    WHERE u.role <> 'listener' AND (t.id + u.id) % 11 = 0;
INSERT INTO ratings (user_id, kind, ref_id, rating)
    SELECT u.id, 'track', t.id, 1 + t.id % 5 FROM users u CROSS JOIN tracks t
    WHERE u.role <> 'listener' AND (t.id + u.id) % 7 = 0;
INSERT INTO disabled_tracks (user_id, track_id)
    SELECT u.id, t.id FROM users u CROSS JOIN tracks t WHERE (t.id + u.id) % 97 = 0;
INSERT INTO plays (user_id, track_id, played_at, listened_ms, source)
    SELECT u.id, t.id, t.id, 180000, 'web' FROM users u CROSS JOIN tracks t WHERE (t.id + u.id) % 10 = 0;
