-- Per-album provenance, the last accepted document and unresolved local changes.
-- Never exported as part of the portable document.
CREATE TABLE album_documents (
    album_id INTEGER PRIMARY KEY REFERENCES albums (id) ON DELETE CASCADE,
    state TEXT NOT NULL CHECK (json_valid(state)),
    stamp TEXT
) STRICT;
