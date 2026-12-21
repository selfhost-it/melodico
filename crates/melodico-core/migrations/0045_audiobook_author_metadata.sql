ALTER TABLE audiobook_authors ADD COLUMN book_author_id INTEGER REFERENCES book_authors(id) ON DELETE SET NULL;
ALTER TABLE audiobook_authors ADD COLUMN linked_at INTEGER;
CREATE INDEX audiobook_authors_by_book_author ON audiobook_authors(book_author_id);
