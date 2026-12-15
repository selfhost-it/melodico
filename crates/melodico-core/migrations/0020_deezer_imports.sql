-- The Deezer imports (LIR-278): what each import of an album chose, and the Deezer track each file of
-- the album took. "Restore from files" deletes them with the imported values. docs/deezer.md, "Import".

CREATE TABLE deezer_imports (
    album_id        INTEGER PRIMARY KEY REFERENCES albums (id) ON DELETE CASCADE,
    deezer_album_id INTEGER NOT NULL,
    mode            TEXT NOT NULL CHECK (mode IN ('replace', 'fill')),
    use_cover       INTEGER NOT NULL CHECK (use_cover IN (0, 1)),
    -- The user who imported; null once deleted.
    user_id         INTEGER REFERENCES users (id) ON DELETE SET NULL,
    imported_at     INTEGER NOT NULL,
    -- The choice of the user: [{"track_id": 1, "deezer_track_id": 302127 or null}, ...].
    mapping         TEXT NOT NULL CHECK (json_valid(mapping))
) STRICT;

CREATE TABLE track_matches (
    track_id        INTEGER PRIMARY KEY REFERENCES tracks (id) ON DELETE CASCADE,
    album_id        INTEGER NOT NULL REFERENCES albums (id) ON DELETE CASCADE,
    deezer_track_id INTEGER NOT NULL,
    -- A method of the matching engine (docs/deezer.md, "Matching"), or 'manual': the user chose.
    method          TEXT NOT NULL,
    -- From 0 to 1: how sure the match is.
    confidence      REAL NOT NULL CHECK (confidence BETWEEN 0 AND 1)
) STRICT;
CREATE INDEX track_matches_by_album ON track_matches (album_id);
