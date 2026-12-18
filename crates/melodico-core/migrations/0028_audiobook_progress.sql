CREATE TABLE audiobook_progress (
    user_id     INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    book_id     INTEGER NOT NULL REFERENCES audiobooks (id) ON DELETE CASCADE,
    chapter_idx INTEGER NOT NULL CHECK (chapter_idx >= 0),
    position_ms INTEGER NOT NULL CHECK (position_ms >= 0),
    started_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    finished    INTEGER NOT NULL CHECK (finished IN (0, 1)),
    PRIMARY KEY (user_id, book_id)
) STRICT;

CREATE INDEX audiobook_progress_by_book ON audiobook_progress (book_id);

-- A closing page can deliver a keepalive PUT ahead of an older save, even across a reload.
-- Retain the last sequence of up to eight recently active pages per listener and title.
CREATE TABLE audiobook_save_order (
    user_id   INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    book_id   INTEGER NOT NULL REFERENCES audiobooks (id) ON DELETE CASCADE,
    client_id INTEGER NOT NULL,
    sequence  INTEGER NOT NULL,
    PRIMARY KEY (user_id, book_id, client_id)
) STRICT;
