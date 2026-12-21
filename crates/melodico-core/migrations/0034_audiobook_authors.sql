CREATE TABLE audiobook_authors (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (trim(name) <> ''),
    image_ref   TEXT,
    image_hash  TEXT,
    CHECK ((image_ref IS NULL) = (image_hash IS NULL))
) STRICT;

INSERT OR IGNORE INTO audiobook_authors (name)
    SELECT j.value FROM audiobooks AS b, json_each(b.authors) AS j
    WHERE trim(j.value) <> '' ORDER BY b.id, j.key;

-- An outer upsert can override INSERT OR IGNORE in a trigger. Handle name conflicts explicitly.
CREATE TRIGGER audiobook_authors_after_insert AFTER INSERT ON audiobooks BEGIN
    INSERT INTO audiobook_authors (name)
        SELECT value FROM json_each(NEW.authors) WHERE trim(value) <> ''
        ON CONFLICT(name) DO NOTHING;
END;

CREATE TRIGGER audiobook_authors_after_update AFTER UPDATE OF authors ON audiobooks BEGIN
    INSERT INTO audiobook_authors (name)
        SELECT value FROM json_each(NEW.authors) WHERE trim(value) <> ''
        ON CONFLICT(name) DO NOTHING;
END;
