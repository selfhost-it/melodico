CREATE TABLE audiobook_favorites (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    book_id    INTEGER NOT NULL REFERENCES audiobooks (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (user_id, book_id)
) STRICT;

CREATE INDEX audiobook_favorites_by_book ON audiobook_favorites (book_id);
