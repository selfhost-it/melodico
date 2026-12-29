-- Remember only the display text of a recording that leaves the catalog.
-- Existing orphans have no reliable name to recover.
ALTER TABLE playlist_tracks ADD COLUMN last_title TEXT;
ALTER TABLE playlist_tracks ADD COLUMN last_artist TEXT;
CREATE INDEX playlist_tracks_by_track ON playlist_tracks(track_id);

CREATE TRIGGER playlist_remember_track BEFORE DELETE ON tracks
WHEN EXISTS (SELECT 1 FROM playlist_tracks WHERE track_id = OLD.id)
BEGIN
    UPDATE playlist_tracks
    SET last_title = OLD.title,
        last_artist = (
            SELECT group_concat(a.name, ', ' ORDER BY ta.position, a.id)
            FROM track_artists ta JOIN artists a ON a.id = ta.artist_id
            WHERE ta.track_id = OLD.id
        )
    WHERE track_id = OLD.id;
END;
