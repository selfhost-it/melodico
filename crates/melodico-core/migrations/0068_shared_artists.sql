-- A shared document belongs to a portable artist identity, never to an album path.
-- A recorded content hash is the precondition for replacing an existing file.
CREATE TABLE shared_profiles (
    artist_id INTEGER PRIMARY KEY REFERENCES artists(id) ON DELETE CASCADE,
    uuid TEXT NOT NULL,
    hash TEXT,
    stamp TEXT,
    observed TEXT,
    pending INTEGER NOT NULL DEFAULT 0,
    conflict INTEGER NOT NULL DEFAULT 0,
    failure TEXT
) STRICT;
CREATE TABLE shared_portraits (
    artist_id INTEGER PRIMARY KEY REFERENCES artists(id) ON DELETE CASCADE,
    uuid TEXT NOT NULL,
    hash TEXT,
    stamp TEXT,
    observed TEXT,
    managed TEXT,
    pending INTEGER NOT NULL DEFAULT 0,
    conflict INTEGER NOT NULL DEFAULT 0,
    failure TEXT
) STRICT;

-- Re-evaluate old disagreements once, including copies skipped on incremental scans.
INSERT OR IGNORE INTO artist_refresh SELECT artist_id FROM artist_copies WHERE profile_conflict;
-- Pending changes are retained in the catalog. Only a new choice authorizes
-- publication in the hidden library directory.
DELETE FROM artist_updates;
DELETE FROM collection_failures WHERE kind='portrait';
DROP VIEW music_save_status;
CREATE VIEW music_save_status(slot,done,pending,conflict) AS
WITH slots(slot,done,pending,conflict) AS (
    SELECT slot,done,pending,conflict FROM collection_save_status
    UNION ALL
    SELECT 'artist_metadata:'||artist_id,hash IS NOT NULL,pending,conflict FROM shared_profiles
    UNION ALL
    SELECT 'artist_photos:'||artist_id,coalesce(managed=hash,0),pending,conflict FROM shared_portraits
    UNION ALL
    SELECT 'legacy-profile:'||c.artist_id,0,0,1 FROM artist_copies c
    JOIN albums a ON a.id=c.album_id AND a.album_artist_id=c.artist_id
    WHERE c.profile_conflict AND a.track_count>0
    UNION ALL
    SELECT 'metadata:'||u.album_id,0,1,0 FROM artist_updates u
    JOIN albums a ON a.id=u.album_id AND a.album_artist_id=u.artist_id
    WHERE u.metadata AND a.track_count>0
    UNION ALL
    SELECT 'portrait:'||c.album_id,coalesce(c.managed=c.photo_hash,0),0,c.photo_conflict
    FROM artist_copies c JOIN albums a ON a.id=c.album_id AND a.album_artist_id=c.artist_id
    WHERE (c.managed IS NOT NULL OR c.photo_conflict) AND a.track_count>0
    UNION ALL
    SELECT 'portrait:'||u.album_id,0,NOT u.conflict,u.conflict FROM artist_updates u
    JOIN albums a ON a.id=u.album_id AND a.album_artist_id=u.artist_id
    WHERE u.portrait AND a.track_count>0
)
SELECT slot,max(done) AND NOT max(pending OR conflict),
       max(pending) AND NOT max(conflict),max(conflict)
FROM slots GROUP BY slot;

CREATE TRIGGER shared_artist_rebound AFTER UPDATE OF uuid ON artist_profiles
WHEN OLD.uuid<>NEW.uuid BEGIN
    DELETE FROM shared_profiles WHERE artist_id=NEW.artist_id AND uuid<>NEW.uuid;
    DELETE FROM shared_portraits WHERE artist_id=NEW.artist_id AND uuid<>NEW.uuid;
END;
