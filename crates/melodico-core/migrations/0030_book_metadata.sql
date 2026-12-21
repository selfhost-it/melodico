-- Bibliographic metadata from an external provider (Open Library), apart from what the files say.
-- Works, editions and authors are kept once per provider id; an audiobook records the work it took
-- its values from, and the values themselves go to audiobooks.override_values.

CREATE TABLE book_works (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    provider           TEXT NOT NULL,
    provider_id        TEXT NOT NULL,
    title              TEXT NOT NULL,
    subtitle           TEXT,
    description        TEXT,
    first_publish_year INTEGER,
    subjects           TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(subjects)),
    cover_ids          TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(cover_ids)),
    rating_average     REAL,
    rating_count       INTEGER,
    edition_count      INTEGER,
    links              TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(links)),
    fetched_at         INTEGER NOT NULL,
    UNIQUE (provider, provider_id)
) STRICT;

CREATE TABLE book_editions (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    work_id         INTEGER NOT NULL REFERENCES book_works (id) ON DELETE CASCADE,
    provider        TEXT NOT NULL,
    provider_id     TEXT NOT NULL,
    title           TEXT NOT NULL,
    subtitle        TEXT,
    isbn_10         TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(isbn_10)),
    isbn_13         TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(isbn_13)),
    languages       TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(languages)),
    publishers      TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(publishers)),
    publish_date    TEXT,
    pages           INTEGER,
    physical_format TEXT,
    cover_ids       TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(cover_ids)),
    external_ids    TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(external_ids)),
    fetched_at      INTEGER NOT NULL,
    UNIQUE (provider, provider_id)
) STRICT;
CREATE INDEX book_editions_by_work ON book_editions (work_id);

CREATE TABLE book_authors (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    provider        TEXT NOT NULL,
    provider_id     TEXT NOT NULL,
    name            TEXT NOT NULL,
    alternate_names TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(alternate_names)),
    bio             TEXT,
    birth_date      TEXT,
    death_date      TEXT,
    -- The photo in the archive (openlibrary/photos/<photo_ref>.jpg) and its SHA-256.
    photo_ref       TEXT,
    photo_hash      TEXT,
    links           TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(links)),
    external_ids    TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(external_ids)),
    -- The first page of the bibliography: [{"id", "title", "cover_id"}], and how many works in all.
    works           TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(works)),
    works_total     INTEGER,
    fetched_at      INTEGER NOT NULL,
    UNIQUE (provider, provider_id)
) STRICT;

CREATE TABLE book_work_authors (
    work_id   INTEGER NOT NULL REFERENCES book_works (id) ON DELETE CASCADE,
    author_id INTEGER NOT NULL REFERENCES book_authors (id) ON DELETE CASCADE,
    position  INTEGER NOT NULL CHECK (position >= 0),
    PRIMARY KEY (work_id, author_id)
) STRICT;
CREATE INDEX book_work_authors_by_author ON book_work_authors (author_id);

-- The import of each audiobook: one, replaced whole by the next.
CREATE TABLE audiobook_imports (
    book_id     INTEGER PRIMARY KEY REFERENCES audiobooks (id) ON DELETE CASCADE,
    work_id     INTEGER NOT NULL REFERENCES book_works (id),
    edition_id  INTEGER REFERENCES book_editions (id),
    mode        TEXT NOT NULL CHECK (mode IN ('replace', 'fill')),
    use_cover   INTEGER NOT NULL CHECK (use_cover IN (0, 1)),
    user_id     INTEGER REFERENCES users (id) ON DELETE SET NULL,
    imported_at INTEGER NOT NULL
) STRICT;
CREATE INDEX audiobook_imports_by_work ON audiobook_imports (work_id);


ALTER TABLE audiobooks ADD COLUMN file_values TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(file_values));
ALTER TABLE audiobooks ADD COLUMN override_values TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(override_values));
UPDATE audiobooks
   SET file_values = json_object('authors', json(authors), 'year', year, 'description', description);
