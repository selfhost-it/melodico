-- The music library (LIR-110): folders, albums, artists, tracks and genres. docs/database.md, "Library".
-- Album = folder (ADR 0003). Columns such as title and year hold the effective values: the values read
-- from the files (file_values, file_tags) with override_values on top. Artists, albums and tracks use
-- AUTOINCREMENT, so the id of a deleted row is never given to a new one (ids are stable).

CREATE TABLE folders (
    id        INTEGER PRIMARY KEY,
    -- Relative to music_dir.
    path      TEXT NOT NULL UNIQUE,
    parent_id INTEGER REFERENCES folders (id),
    name      TEXT NOT NULL,
    mtime     INTEGER NOT NULL
) STRICT;
CREATE INDEX folders_by_parent ON folders (parent_id);

CREATE TABLE artists (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    name             TEXT NOT NULL,
    sort_name        TEXT NOT NULL,
    name_norm        TEXT NOT NULL UNIQUE,
    deezer_artist_id INTEGER,
    image_ref        TEXT,
    mbid             TEXT,
    created_at       INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
CREATE INDEX artists_by_sort_name ON artists (sort_name);

CREATE TABLE genres (
    id        INTEGER PRIMARY KEY,
    name      TEXT NOT NULL,
    name_norm TEXT NOT NULL UNIQUE
) STRICT;

CREATE TABLE albums (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    folder_id        INTEGER NOT NULL UNIQUE REFERENCES folders (id),
    title            TEXT NOT NULL,
    sort_title       TEXT NOT NULL,
    album_artist_id  INTEGER REFERENCES artists (id),
    is_compilation   INTEGER NOT NULL DEFAULT 0 CHECK (is_compilation IN (0, 1)),
    year             INTEGER,
    -- ISO 8601 date, as precise as known: 2024, 2024-05 or 2024-05-17.
    release_date     TEXT,
    label            TEXT,
    genre_primary_id INTEGER REFERENCES genres (id),
    -- Aggregates of the tracks.
    track_count      INTEGER NOT NULL DEFAULT 0,
    disc_count       INTEGER NOT NULL DEFAULT 0,
    duration_ms      INTEGER NOT NULL DEFAULT 0,
    total_size       INTEGER NOT NULL DEFAULT 0,
    -- For example "FLAC 24/96", or "Misto" when the tracks differ.
    format_summary   TEXT,
    cover_source     TEXT NOT NULL DEFAULT 'none'
                     CHECK (cover_source IN ('deezer', 'folder', 'embedded', 'none')),
    cover_ref        TEXT,
    cover_hash       TEXT,
    -- #rrggbb
    dominant_color   TEXT,
    deezer_album_id  INTEGER,
    file_values      TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(file_values)),
    override_values  TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(override_values)),
    added_at         INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at       INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
CREATE INDEX albums_by_artist ON albums (album_artist_id, sort_title);
CREATE INDEX albums_by_title ON albums (sort_title);
CREATE INDEX albums_by_added_at ON albums (added_at);
CREATE INDEX albums_by_genre ON albums (genre_primary_id);

CREATE TABLE tracks (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    album_id           INTEGER NOT NULL REFERENCES albums (id),
    folder_id          INTEGER NOT NULL REFERENCES folders (id),
    -- Relative to music_dir.
    path               TEXT NOT NULL UNIQUE,
    file_size          INTEGER NOT NULL,
    file_mtime         INTEGER NOT NULL,
    -- File identity (ADR 0003): a new path with the fingerprint of a missing track is a move.
    fingerprint        TEXT NOT NULL,
    disc_no            INTEGER,
    track_no           INTEGER,
    title              TEXT NOT NULL,
    sort_title         TEXT NOT NULL,
    duration_ms        INTEGER NOT NULL DEFAULT 0,
    bitrate            INTEGER,
    sample_rate        INTEGER,
    bit_depth          INTEGER,
    channels           INTEGER,
    codec              TEXT NOT NULL,
    container          TEXT NOT NULL,
    is_lossless        INTEGER NOT NULL CHECK (is_lossless IN (0, 1)),
    is_hires           INTEGER NOT NULL CHECK (is_hires IN (0, 1)),
    year               INTEGER,
    has_embedded_cover INTEGER NOT NULL DEFAULT 0 CHECK (has_embedded_cover IN (0, 1)),
    file_tags          TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(file_tags)),
    override_values    TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(override_values)),
    deezer_track_id    INTEGER,
    added_at           INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at         INTEGER NOT NULL DEFAULT (unixepoch()),
    -- Set while the file is missing: the track is hidden, and deleted after 30 days.
    missing_since      INTEGER
) STRICT;
CREATE INDEX tracks_by_album ON tracks (album_id, disc_no, track_no);
CREATE INDEX tracks_by_folder ON tracks (folder_id);
CREATE INDEX tracks_by_fingerprint ON tracks (fingerprint);
CREATE INDEX tracks_by_added_at ON tracks (added_at);
CREATE INDEX tracks_missing ON tracks (missing_since) WHERE missing_since IS NOT NULL;

CREATE TABLE track_artists (
    track_id  INTEGER NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    artist_id INTEGER NOT NULL REFERENCES artists (id) ON DELETE CASCADE,
    role      TEXT NOT NULL CHECK (role IN ('primary', 'featured')),
    position  INTEGER NOT NULL,
    PRIMARY KEY (track_id, artist_id, role)
) STRICT;
CREATE INDEX track_artists_by_artist ON track_artists (artist_id, role);

CREATE TABLE track_genres (
    track_id INTEGER NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    genre_id INTEGER NOT NULL REFERENCES genres (id) ON DELETE CASCADE,
    -- 0 = main genre.
    position INTEGER NOT NULL,
    PRIMARY KEY (track_id, genre_id)
) STRICT;
CREATE INDEX track_genres_by_genre ON track_genres (genre_id);

-- Derived from track_genres by the scan: every genre of the album's tracks; the primary one is the most
-- frequent main genre.
CREATE TABLE album_genres (
    album_id   INTEGER NOT NULL REFERENCES albums (id) ON DELETE CASCADE,
    genre_id   INTEGER NOT NULL REFERENCES genres (id) ON DELETE CASCADE,
    is_primary INTEGER NOT NULL CHECK (is_primary IN (0, 1)),
    PRIMARY KEY (album_id, genre_id)
) STRICT;
CREATE INDEX album_genres_by_genre ON album_genres (genre_id);
