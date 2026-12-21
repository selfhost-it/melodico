CREATE TABLE playlist_covers (
    id            INTEGER PRIMARY KEY,
    playlist_id   INTEGER NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    user_id       INTEGER REFERENCES users (id) ON DELETE SET NULL,   -- who made it
    source        TEXT NOT NULL CHECK (source IN ('upload', 'ai')),
    file          TEXT NOT NULL,   -- <sha256>.jpg in data_dir/playlists/covers
    hash          TEXT NOT NULL,
    description   TEXT,            -- ai: the text the user left (null for covers made before)
    prompt        TEXT,            -- ai: the prompt sent, with COVER_RULES
    provider      TEXT,
    model         TEXT,
    original_name TEXT,            -- upload: the name of the file
    created_at    INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
CREATE INDEX playlist_covers_playlist ON playlist_covers (playlist_id, created_at);
ALTER TABLE playlists ADD COLUMN cover_id INTEGER REFERENCES playlist_covers (id);

-- Keep distinct previous images first so the active one sorts first on a tie.
INSERT INTO playlist_covers (playlist_id, user_id, source, file, hash)
SELECT id, owner_id, prev_cover_kind, prev_cover_ref, prev_cover_hash
FROM playlists
WHERE prev_cover_kind IN ('upload', 'ai') AND prev_cover_ref IS NOT NULL
  AND prev_cover_hash IS NOT NULL AND prev_cover_ref IS NOT cover_ref;

INSERT INTO playlist_covers (playlist_id, user_id, source, file, hash)
SELECT id, owner_id, cover_kind, cover_ref, cover_hash
FROM playlists WHERE cover_kind IN ('upload', 'ai');

UPDATE playlists SET cover_id = (
    SELECT max(c.id) FROM playlist_covers AS c
    WHERE c.playlist_id = playlists.id AND c.file = playlists.cover_ref
) WHERE cover_kind IN ('upload', 'ai');

ALTER TABLE playlists DROP COLUMN prev_cover_kind;
ALTER TABLE playlists DROP COLUMN prev_cover_ref;
ALTER TABLE playlists DROP COLUMN prev_cover_hash;
