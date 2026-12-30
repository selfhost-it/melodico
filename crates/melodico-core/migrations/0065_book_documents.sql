-- Book-level snapshots and queued writes. No account, progress or bookmarks.
CREATE TABLE book_documents (
    book_id INTEGER PRIMARY KEY REFERENCES audiobooks(id) ON DELETE CASCADE,
    state TEXT NOT NULL CHECK (json_valid(state))
) STRICT;

CREATE INDEX sync_books ON book_documents(book_id) WHERE
    json_extract(state,'$.issue') IS NOT NULL OR json_extract(state,'$.conflicts') <> '{}'
    OR json_extract(state,'$.pending') OR json_extract(state,'$.cover.pending')
    OR json_extract(state,'$.cover.conflict') OR json_extract(state,'$.failure') IS NOT NULL;

-- Retiring queued categories must not change who may inspect the original totals.
ALTER TABLE collection_transfer ADD COLUMN scope TEXT CHECK (scope IS NULL OR json_valid(scope));
UPDATE collection_transfer SET scope=categories;

-- Match each retried document and cover to its own outcome, independently of music.
CREATE VIEW book_save_status(slot,done,pending,conflict) AS
WITH docs AS (
    SELECT book_id,
        json_extract(state,'$.baseline') IS NOT NULL AS saved,
        json_extract(state,'$.pending') AS pending,
        json_extract(state,'$.conflicts') <> '{}' OR json_extract(state,'$.issue') IS NOT NULL AS conflict,
        json_extract(state,'$.cover.managed') IS NOT NULL AS cover,
        json_extract(state,'$.cover.pending') AS cover_pending,
        json_extract(state,'$.cover.conflict') AS cover_conflict
    FROM book_documents d JOIN audiobooks b ON b.id=d.book_id WHERE b.missing_since IS NULL
)
    SELECT 'metadata:'||book_id, saved AND NOT pending AND NOT conflict,
        pending AND NOT conflict, conflict FROM docs
    UNION ALL
    SELECT 'cover:'||book_id, cover AND NOT cover_pending AND NOT cover_conflict,
        cover_pending AND NOT cover_conflict, cover_conflict FROM docs;
