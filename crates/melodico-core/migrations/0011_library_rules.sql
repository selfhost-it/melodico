-- Library rules (LIR-118). docs/database.md, "Library".
-- The spelling each track gives its artists and genres: the name shown is the most frequent one
-- (LIR-119, LIR-122).
ALTER TABLE track_artists ADD COLUMN name TEXT NOT NULL DEFAULT '';
ALTER TABLE track_genres ADD COLUMN name TEXT NOT NULL DEFAULT '';
-- What a scan counts for each artist, from present tracks (LIR-123): albums it is the artist of,
-- tracks it is the main artist of, tracks it is a guest on.
ALTER TABLE artists ADD COLUMN album_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE artists ADD COLUMN track_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE artists ADD COLUMN featured_count INTEGER NOT NULL DEFAULT 0;
