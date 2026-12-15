-- The tracks of an artist are those of which it is a main artist and those of its albums, as on a
-- compilation of "Various Artists" (LIR-484); the scan counted only the first.
UPDATE artists SET track_count = (
    SELECT COUNT(*) FROM tracks AS t
    WHERE t.missing_since IS NULL
      AND (EXISTS (SELECT 1 FROM track_artists AS ta
                   WHERE ta.track_id = t.id AND ta.artist_id = artists.id AND ta.role = 'primary')
           OR t.album_id IN (SELECT id FROM albums WHERE album_artist_id = artists.id)));
