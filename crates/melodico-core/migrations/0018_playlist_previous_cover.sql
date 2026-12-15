-- The cover a playlist had before the last change of its owner (LIR-315): "Copertina precedente"
-- swaps it with the cover. Null until the owner changes the cover. docs/playlists.md, "Covers".
ALTER TABLE playlists ADD COLUMN prev_cover_kind TEXT
    CHECK (prev_cover_kind IS NULL OR prev_cover_kind IN ('collage', 'upload', 'ai'));
ALTER TABLE playlists ADD COLUMN prev_cover_ref TEXT;
ALTER TABLE playlists ADD COLUMN prev_cover_hash TEXT;
