CREATE TABLE audiobook_bookmarks (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id     INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    book_id     INTEGER NOT NULL REFERENCES audiobooks (id) ON DELETE CASCADE,
    position_ms INTEGER NOT NULL CHECK (position_ms >= 0),
    chapter_idx INTEGER NOT NULL CHECK (chapter_idx >= 0),
    note        TEXT,
    created_at  INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;

CREATE INDEX audiobook_bookmarks_by_listener
    ON audiobook_bookmarks (user_id, book_id, position_ms, id);
CREATE INDEX audiobook_bookmarks_by_book ON audiobook_bookmarks (book_id);
