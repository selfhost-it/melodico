-- A successful lookup is durable before publication. Keep the original duration
-- independently of later scans, and the exact file reviewed for replacement.
ALTER TABLE track_lyrics ADD COLUMN origin TEXT NOT NULL DEFAULT 'lrclib';
ALTER TABLE track_lyrics ADD COLUMN updated_at TEXT;
ALTER TABLE track_lyrics ADD COLUMN duration_ms INTEGER;
ALTER TABLE track_lyrics ADD COLUMN audio_path TEXT;
-- Optional relative path of the selected transcript, independent of write permissions.
ALTER TABLE track_lyrics ADD COLUMN preferred_path TEXT;
ALTER TABLE track_lyrics ADD COLUMN baseline TEXT;
-- A digest can identify the unchanged source after approval to write has expired.
ALTER TABLE track_lyrics ADD COLUMN replace_confirmed INTEGER NOT NULL DEFAULT 0;
ALTER TABLE track_lyrics ADD COLUMN pending INTEGER NOT NULL DEFAULT 0;
ALTER TABLE track_lyrics ADD COLUMN issue TEXT;
ALTER TABLE track_lyrics ADD COLUMN failure TEXT;

UPDATE track_lyrics SET (duration_ms, audio_path) =
    (SELECT duration_ms, path FROM tracks t
     WHERE t.id = track_lyrics.track_id AND t.fingerprint = track_lyrics.fingerprint);
CREATE INDEX lyrics_pending ON track_lyrics(track_id) WHERE pending = 1;

-- Every supported audio extension is alphanumeric. Trim only that suffix,
-- retaining the final dot so names like "01.a.flac" and "01.flac" stay distinct.
-- Collisions depend on the current audio inventory, even without any lyrics.
CREATE INDEX tracks_by_lyrics_name
    ON tracks (rtrim(path,'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789'))
    WHERE missing_since IS NULL;

-- When only the audio is renamed, the original filename can still belong to
-- that recording. Reserve both the local selection and portable references.
-- The latter apply on the very first scan, before any transcript is cached.
CREATE INDEX lyrics_by_selection ON track_lyrics(preferred_path) WHERE preferred_path IS NOT NULL;

-- Keep album-relative paths so moving an album needs no index rewrite. Parse
-- each changed document once, rather than once per track on every scan or read.
CREATE TABLE lyrics_references (
    album_id INTEGER NOT NULL REFERENCES album_documents(album_id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    track_id INTEGER NOT NULL,
    PRIMARY KEY (album_id, path, track_id)
) STRICT, WITHOUT ROWID;

CREATE VIEW document_lyrics AS
SELECT d.album_id, ref.value AS path, json_extract(d.state,'$.ids[' || entry.key || ']') AS track_id
FROM album_documents d CROSS JOIN json_each(d.state,'$.visible.tracks') entry
CROSS JOIN json_each(entry.value,'$.lyrics') ref
WHERE instr(d.state,'"lyrics":')>0 AND ref.key IN ('synced','plain') AND ref.type='text';

INSERT OR IGNORE INTO lyrics_references SELECT * FROM document_lyrics;
CREATE TRIGGER lyrics_references_insert AFTER INSERT ON album_documents BEGIN
    INSERT OR IGNORE INTO lyrics_references SELECT * FROM document_lyrics WHERE album_id=NEW.album_id;
END;
CREATE TRIGGER lyrics_references_update AFTER UPDATE OF state ON album_documents
WHEN NEW.state IS NOT OLD.state BEGIN
    DELETE FROM lyrics_references WHERE album_id=NEW.album_id;
    INSERT OR IGNORE INTO lyrics_references SELECT * FROM document_lyrics WHERE album_id=NEW.album_id;
END;

-- A collision at the audio basename only rules out implicit reads and writes.
-- An explicit reference remains readable when no other recording claims it.
CREATE INDEX lyrics_references_by_track ON lyrics_references(track_id);
CREATE VIEW exclusive_lyrics AS
WITH choices AS (
    SELECT t.album_id, t.id AS track_id, l.preferred_path AS path
    FROM tracks t JOIN track_lyrics l ON l.track_id=t.id AND l.fingerprint=t.fingerprint
    WHERE l.preferred_path IS NOT NULL
    UNION ALL
    SELECT r.album_id, r.track_id, (CASE WHEN f.path='' THEN '' ELSE f.path || '/' END) || r.path
    FROM lyrics_references r JOIN albums a ON a.id=r.album_id JOIN folders f ON f.id=a.folder_id
)
SELECT c.album_id, c.track_id, c.path
FROM choices c JOIN albums a ON a.id=c.album_id JOIN folders f ON f.id=a.folder_id
WHERE NOT EXISTS (
    SELECT 1 FROM track_lyrics l JOIN tracks owner ON owner.id=l.track_id
    WHERE l.preferred_path=c.path AND l.track_id<>c.track_id AND l.fingerprint=owner.fingerprint
) AND NOT EXISTS (
    SELECT 1 FROM lyrics_references r WHERE r.album_id=c.album_id AND r.track_id<>c.track_id
      AND r.path=substr(c.path, length(f.path) + 1 + (f.path <> ''))
);

CREATE VIEW lyrics_ambiguous AS
WITH active AS (
    SELECT id, album_id, rtrim(path,'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789') AS stem
    FROM tracks WHERE missing_since IS NULL
)
SELECT t.id FROM active t WHERE EXISTS (
    SELECT 1 FROM tracks other WHERE other.missing_since IS NULL AND other.id <> t.id
      AND rtrim(other.path,'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789') = t.stem
) OR EXISTS (
    SELECT 1 FROM track_lyrics l JOIN tracks owner ON owner.id=l.track_id
    WHERE l.preferred_path IN (t.stem || 'lrc', t.stem || 'txt')
      AND l.track_id <> t.id AND l.fingerprint = owner.fingerprint
) OR EXISTS (
    SELECT 1 FROM albums a JOIN folders f ON f.id=a.folder_id
    JOIN lyrics_references r ON r.album_id=a.id
    WHERE a.id=t.album_id AND r.track_id <> t.id
      AND r.path IN (
        substr(t.stem, length(f.path) + 1 + (f.path <> '')) || 'lrc',
        substr(t.stem, length(f.path) + 1 + (f.path <> '')) || 'txt'
      )
);
