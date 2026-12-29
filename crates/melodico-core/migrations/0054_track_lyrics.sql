-- Optional online results belong to a specific scan of a track. A null body is
-- either an instrumental recording or a timed negative cache entry.
CREATE TABLE track_lyrics (
    track_id    INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    fingerprint TEXT NOT NULL,
    body        TEXT CHECK (body IS NULL OR json_valid(body)),
    retry_at    INTEGER CHECK (retry_at IS NULL OR body IS NULL)
) STRICT;
