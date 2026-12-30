-- Portable IDs are random UUIDs, independent of the order in which artists were indexed.
CREATE TABLE artist_profiles (
    artist_id INTEGER PRIMARY KEY REFERENCES artists(id) ON DELETE CASCADE,
    uuid TEXT NOT NULL UNIQUE DEFAULT (
        lower(hex(randomblob(4)) || '-' || hex(randomblob(2)) || '-4' ||
              substr(hex(randomblob(2)),2) || '-' || substr('89ab',1+(random() & 3),1) ||
              substr(hex(randomblob(2)),2) || '-' || hex(randomblob(6)))
    ),
    profile TEXT CHECK (json_valid(profile)),
    local INTEGER NOT NULL DEFAULT 0,
    bound INTEGER NOT NULL DEFAULT 0,
    photo_ref TEXT,
    photo_hash TEXT,
    photo_updated TEXT
) STRICT;

CREATE INDEX artist_by_musicbrainz ON artists(mbid);
CREATE INDEX artist_by_deezer ON artists(deezer_artist_id);
INSERT INTO artist_profiles(artist_id) SELECT id FROM artists;
CREATE TRIGGER artist_profile_create AFTER INSERT ON artists BEGIN
    INSERT INTO artist_profiles(artist_id) VALUES(NEW.id);
END;

-- Enqueue the affected albums in the same transaction as the confirmed change.
CREATE TABLE artist_updates (
    album_id INTEGER PRIMARY KEY REFERENCES albums(id) ON DELETE CASCADE,
    artist_id INTEGER NOT NULL REFERENCES artists(id) ON DELETE CASCADE,
    metadata INTEGER NOT NULL DEFAULT 0,
    portrait INTEGER NOT NULL DEFAULT 0,
    failure TEXT,
    conflict INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX artist_updates_by_artist ON artist_updates(artist_id);

-- Only an actual publication by this server establishes ownership of a portrait.
CREATE TABLE artist_copies (
    album_id INTEGER PRIMARY KEY REFERENCES albums(id) ON DELETE CASCADE,
    artist_id INTEGER NOT NULL REFERENCES artists(id) ON DELETE CASCADE,
    profile TEXT CHECK (json_valid(profile)),
    profile_conflict INTEGER NOT NULL DEFAULT 0,
    managed TEXT,
    photo_hash TEXT,
    photo_updated TEXT,
    declared_date TEXT,
    photo_conflict INTEGER NOT NULL DEFAULT 0,
    stamp TEXT
) STRICT;
CREATE INDEX artist_copies_by_artist ON artist_copies(artist_id);

-- Profile edits share the album document. Ordinary and historical portrait
-- writes also share one target. Count each filename once across all queues.
CREATE VIEW music_save_status(slot,done,pending,conflict) AS
WITH slots(slot,done,pending,conflict) AS (
    SELECT slot,done,pending,conflict FROM collection_save_status
    UNION ALL
    SELECT 'metadata:'||c.album_id,0,0,1 FROM artist_copies c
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

-- An unchanged surviving file can become the newest remaining version.
-- Persist this invalidation through interrupted scans and retention cleanup.
CREATE TABLE artist_refresh (
    artist_id INTEGER PRIMARY KEY REFERENCES artists(id) ON DELETE CASCADE
) STRICT;
CREATE TRIGGER artist_refresh_membership AFTER UPDATE OF album_artist_id,track_count ON albums
WHEN OLD.album_artist_id IS NOT NEW.album_artist_id OR (OLD.track_count>0)<>(NEW.track_count>0)
BEGIN
    INSERT OR IGNORE INTO artist_refresh SELECT artist_id FROM artist_copies WHERE album_id=NEW.id;
END;
CREATE TRIGGER artist_refresh_removal BEFORE DELETE ON albums BEGIN
    INSERT OR IGNORE INTO artist_refresh SELECT artist_id FROM artist_copies WHERE album_id=OLD.id;
END;

-- A change of credit never relabels a picture left by the former artist.
-- Remember ownership separately so only a previously managed JPEG is replaceable.
CREATE TABLE previous_portraits (
    album_id INTEGER PRIMARY KEY REFERENCES albums(id) ON DELETE CASCADE,
    uuid TEXT NOT NULL,
    hash TEXT NOT NULL,
    managed TEXT
) STRICT;
CREATE TRIGGER artist_change_photo BEFORE UPDATE OF album_artist_id ON albums
WHEN OLD.album_artist_id IS NOT NEW.album_artist_id
BEGIN
    INSERT OR REPLACE INTO previous_portraits(album_id,uuid,hash,managed)
    SELECT OLD.id,p.uuid,c.photo_hash,c.managed FROM artist_copies c
    JOIN artist_profiles p ON p.artist_id=c.artist_id WHERE c.album_id=OLD.id
        AND c.artist_id=OLD.album_artist_id AND c.photo_hash IS NOT NULL;
    DELETE FROM previous_portraits WHERE album_id=NEW.id
        AND uuid=(SELECT uuid FROM artist_profiles WHERE artist_id=NEW.album_artist_id);
END;

-- Preserve the existing library ID and all personal references if every
-- album of the old artist points to the same external identity. A credit
-- overridden by an import need not describe the artist in the tags.
WITH tagged AS (
    SELECT a.album_artist_id AS id,a.id AS album,
        CASE WHEN json_extract(a.override_values,'$.album_artist_id') IS NULL
          THEN nullif(json_extract(t.file_tags,'$.musicbrainz.album_artists[0]'),'') END AS mb
    FROM albums a LEFT JOIN tracks t ON t.album_id=a.id AND t.missing_since IS NULL
    WHERE a.album_artist_id IS NOT NULL
), credits AS (
    SELECT id,CASE WHEN count(DISTINCT mb)=1 THEN min(mb) END AS mb
    FROM tagged GROUP BY id,album
), known AS (
    SELECT id,min(mb) AS mb FROM credits GROUP BY id
    HAVING count(DISTINCT mb)=1 AND count(*)=count(mb)
)
UPDATE artists AS r SET mbid=k.mb,name_norm=r.name_norm||char(10)||'legacy-'||r.id
FROM known k WHERE r.id=k.id AND r.mbid IS NULL AND r.name_norm<>'various artists';

-- Revisit pre-existing album artist tags without reading unchanged audio.
-- A newly discovered namesake can make a previously unique external ID ambiguous.
CREATE TABLE artist_rebind (
    album_id INTEGER PRIMARY KEY REFERENCES albums(id) ON DELETE CASCADE
) STRICT;
INSERT OR IGNORE INTO artist_rebind
    SELECT album_id FROM tracks WHERE json_extract(file_tags,'$.musicbrainz.album_artists[0]') IS NOT NULL;
CREATE TRIGGER artist_rebind_namesakes AFTER UPDATE OF mbid,deezer_artist_id ON artists
WHEN NEW.mbid IS NOT OLD.mbid OR NEW.deezer_artist_id IS NOT OLD.deezer_artist_id
BEGIN
    INSERT OR IGNORE INTO artist_rebind
    SELECT a.id FROM artists r JOIN albums a ON r.id=a.album_artist_id
    LEFT JOIN album_documents d ON d.album_id=a.id
    WHERE (r.mbid=NEW.mbid OR r.deezer_artist_id=NEW.deezer_artist_id)
        AND r.id<>NEW.id AND json_extract(d.state,'$.visible.artist.id') IS NULL;
END;
