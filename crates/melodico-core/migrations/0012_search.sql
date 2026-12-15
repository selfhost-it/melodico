-- Search (LIR-133). docs/search.md.
-- One row per album, artist, track and playlist: the name shown (`text`) and the same name folded by
-- lirico_core::search::fold (`norm`: lower case, no diacritics). Triggers on the library tables keep
-- `kind`, `ref_id` and `text`; `norm` is NULL until lirico_core::search::sync folds it.
CREATE TABLE search_items (
    id     INTEGER PRIMARY KEY,
    kind   TEXT NOT NULL CHECK (kind IN ('album', 'artist', 'track', 'playlist')),
    ref_id INTEGER NOT NULL,
    text   TEXT NOT NULL,
    norm   TEXT,
    UNIQUE (kind, ref_id)
) STRICT;
-- Queries of 1 or 2 characters: a prefix of `norm`.
CREATE INDEX search_items_by_norm ON search_items (kind, norm);
-- What search::sync has to fold.
CREATE INDEX search_items_unfolded ON search_items (id) WHERE norm IS NULL;

-- Queries of 3 characters or more: a substring of `norm`, the query folded the same way. Until
-- `norm` is folded the index holds `text`, which the tokenizer folds for case and accents. The rowid
-- is the id of the row of `search_items`; the table keeps no copy of the names.
CREATE VIRTUAL TABLE search_fts USING fts5 (
    kind,
    ref_id UNINDEXED,
    text,
    content = '',
    contentless_delete = 1,
    tokenize = 'trigram remove_diacritics 1'
);

CREATE TRIGGER search_items_insert AFTER INSERT ON search_items BEGIN
    INSERT INTO search_fts (rowid, kind, ref_id, text)
    VALUES (NEW.id, NEW.kind, NEW.ref_id, coalesce(NEW.norm, NEW.text));
END;
CREATE TRIGGER search_items_delete AFTER DELETE ON search_items BEGIN
    DELETE FROM search_fts WHERE rowid = OLD.id;
END;
-- Folding a name that differs from `norm` only in ASCII case changes nothing the tokenizer sees: the
-- usual case of the scan, which inserts a row and folds it in the same transaction.
CREATE TRIGGER search_items_update AFTER UPDATE OF kind, ref_id, text, norm ON search_items
WHEN NOT (NEW.kind IS OLD.kind AND NEW.ref_id IS OLD.ref_id AND NEW.text IS OLD.text
          AND OLD.norm IS NULL AND NEW.norm IS lower(NEW.text))
BEGIN
    DELETE FROM search_fts WHERE rowid = OLD.id;
    INSERT INTO search_fts (rowid, kind, ref_id, text)
    VALUES (NEW.id, NEW.kind, NEW.ref_id, coalesce(NEW.norm, NEW.text));
END;

CREATE TRIGGER albums_search_insert AFTER INSERT ON albums BEGIN
    INSERT INTO search_items (kind, ref_id, text) VALUES ('album', NEW.id, NEW.title);
END;
CREATE TRIGGER albums_search_update AFTER UPDATE OF title ON albums WHEN NEW.title IS NOT OLD.title
BEGIN
    UPDATE search_items SET text = NEW.title, norm = NULL WHERE kind = 'album' AND ref_id = NEW.id;
END;
CREATE TRIGGER albums_search_delete AFTER DELETE ON albums BEGIN
    DELETE FROM search_items WHERE kind = 'album' AND ref_id = OLD.id;
END;

CREATE TRIGGER artists_search_insert AFTER INSERT ON artists BEGIN
    INSERT INTO search_items (kind, ref_id, text) VALUES ('artist', NEW.id, NEW.name);
END;
CREATE TRIGGER artists_search_update AFTER UPDATE OF name ON artists WHEN NEW.name IS NOT OLD.name
BEGIN
    UPDATE search_items SET text = NEW.name, norm = NULL WHERE kind = 'artist' AND ref_id = NEW.id;
END;
CREATE TRIGGER artists_search_delete AFTER DELETE ON artists BEGIN
    DELETE FROM search_items WHERE kind = 'artist' AND ref_id = OLD.id;
END;

CREATE TRIGGER tracks_search_insert AFTER INSERT ON tracks BEGIN
    INSERT INTO search_items (kind, ref_id, text) VALUES ('track', NEW.id, NEW.title);
END;
CREATE TRIGGER tracks_search_update AFTER UPDATE OF title ON tracks WHEN NEW.title IS NOT OLD.title
BEGIN
    UPDATE search_items SET text = NEW.title, norm = NULL WHERE kind = 'track' AND ref_id = NEW.id;
END;
CREATE TRIGGER tracks_search_delete AFTER DELETE ON tracks BEGIN
    DELETE FROM search_items WHERE kind = 'track' AND ref_id = OLD.id;
END;

-- The library already scanned: the next scan folds it.
INSERT INTO search_items (kind, ref_id, text) SELECT 'album', id, title FROM albums;
INSERT INTO search_items (kind, ref_id, text) SELECT 'artist', id, name FROM artists;
INSERT INTO search_items (kind, ref_id, text) SELECT 'track', id, title FROM tracks;
