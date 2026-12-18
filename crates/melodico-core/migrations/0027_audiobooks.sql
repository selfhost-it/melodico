CREATE TABLE audiobooks (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    folder_path     TEXT NOT NULL,
    title           TEXT NOT NULL,
    authors         TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(authors)),
    narrators       TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(narrators)),
    series          TEXT,
    series_index    REAL,
    year            INTEGER,
    genre           TEXT,
    description     TEXT,
    cover_source    TEXT NOT NULL DEFAULT 'none' CHECK (cover_source IN ('none', 'folder', 'embedded')),
    cover_ref       TEXT,
    cover_hash      TEXT,
    duration_ms     INTEGER NOT NULL CHECK (duration_ms >= 0),
    format_summary  TEXT,
    kind            TEXT NOT NULL CHECK (kind IN ('m4b', 'files')),
    added_at        INTEGER NOT NULL DEFAULT (unixepoch()),
    missing_since   INTEGER
) STRICT;

CREATE UNIQUE INDEX audiobooks_active_path ON audiobooks (folder_path) WHERE missing_since IS NULL;

CREATE TABLE audiobook_files (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id         INTEGER NOT NULL REFERENCES audiobooks (id) ON DELETE CASCADE,
    path            TEXT NOT NULL,
    fingerprint     TEXT NOT NULL,
    codec           TEXT,
    duration_ms     INTEGER NOT NULL CHECK (duration_ms >= 0),
    ord             INTEGER NOT NULL CHECK (ord >= 0),
    UNIQUE (book_id, ord),
    UNIQUE (book_id, path),
    UNIQUE (book_id, id)
) STRICT;

CREATE INDEX audiobook_files_by_fingerprint ON audiobook_files (fingerprint);

CREATE TABLE audiobook_chapters (
    book_id         INTEGER NOT NULL REFERENCES audiobooks (id) ON DELETE CASCADE,
    idx             INTEGER NOT NULL CHECK (idx >= 0),
    title           TEXT NOT NULL,
    start_ms        INTEGER NOT NULL CHECK (start_ms >= 0),
    end_ms          INTEGER NOT NULL CHECK (end_ms >= start_ms),
    file_id         INTEGER NOT NULL,
    file_offset_ms  INTEGER NOT NULL CHECK (file_offset_ms >= 0),
    PRIMARY KEY (book_id, idx),
    FOREIGN KEY (book_id, file_id) REFERENCES audiobook_files (book_id, id) ON DELETE CASCADE
) STRICT;

CREATE INDEX audiobook_chapters_by_file ON audiobook_chapters (book_id, file_id, idx);
