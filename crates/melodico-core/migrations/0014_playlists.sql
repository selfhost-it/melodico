-- Playlists (LIR-216). docs/playlists.md.
-- A playlist belongs to its owner, who alone changes it; `shared` shows it, read-only, to every user
-- with the music library. A smart playlist (LIR-226) keeps its rules here and has no tracks of its own.
CREATE TABLE playlists (
    id          INTEGER PRIMARY KEY,
    owner_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    kind        TEXT NOT NULL DEFAULT 'manual' CHECK (kind IN ('manual', 'smart')),
    shared      INTEGER NOT NULL DEFAULT 0 CHECK (shared IN (0, 1)),
    -- The cover (LIR-223): a collage of the tracks, an uploaded image or one made by the AI.
    cover_kind  TEXT NOT NULL DEFAULT 'collage' CHECK (cover_kind IN ('collage', 'upload', 'ai')),
    cover_ref   TEXT,
    cover_hash  TEXT,
    -- The rules, sort and limit of a smart playlist (LIR-226).
    rules       TEXT CHECK (rules IS NULL OR json_valid(rules)),
    sort        TEXT,
    limit_n     INTEGER CHECK (limit_n IS NULL OR limit_n > 0),
    created_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at  INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
CREATE INDEX playlists_owner ON playlists (owner_id);
CREATE INDEX playlists_shared ON playlists (shared) WHERE shared = 1;

-- The tracks of a manual playlist, at positions 0 to n - 1; a track may come more than once. No
-- foreign key to tracks: a track that leaves the library stays in its playlists, as unavailable.
CREATE TABLE playlist_tracks (
    id          INTEGER PRIMARY KEY,
    playlist_id INTEGER NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    position    INTEGER NOT NULL CHECK (position >= 0),
    track_id    INTEGER NOT NULL,
    added_at    INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
CREATE INDEX playlist_tracks_position ON playlist_tracks (playlist_id, position);

-- Search (docs/search.md): the names of the playlists, like those of the library. A new table: no
-- rows to index yet.
CREATE TRIGGER playlists_search_insert AFTER INSERT ON playlists BEGIN
    INSERT INTO search_items (kind, ref_id, text) VALUES ('playlist', NEW.id, NEW.name);
END;
CREATE TRIGGER playlists_search_update AFTER UPDATE OF name ON playlists WHEN NEW.name IS NOT OLD.name
BEGIN
    UPDATE search_items SET text = NEW.name, norm = NULL WHERE kind = 'playlist' AND ref_id = NEW.id;
END;
CREATE TRIGGER playlists_search_delete AFTER DELETE ON playlists BEGIN
    DELETE FROM search_items WHERE kind = 'playlist' AND ref_id = OLD.id;
END;
