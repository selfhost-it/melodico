-- A dismissal belongs to one occurrence, never to the work or the user.
-- Persist only display data and revision digests, no document or lyric bodies.
CREATE TABLE sync_issues (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    library TEXT NOT NULL,
    slot TEXT NOT NULL,
    revision TEXT NOT NULL,
    summary TEXT NOT NULL CHECK (json_valid(summary)),
    detected_at INTEGER NOT NULL DEFAULT (unixepoch()),
    ignored_at INTEGER,
    resolved_at INTEGER
) STRICT;
CREATE UNIQUE INDEX sync_current ON sync_issues(library,slot) WHERE resolved_at IS NULL;
CREATE INDEX sync_history ON sync_issues(library,resolved_at,ignored_at);

-- Most documents have no warnings. Never parse every album to display a badge.
CREATE INDEX sync_documents ON album_documents(album_id) WHERE
    json_extract(state,'$.issue') IS NOT NULL OR json_array_length(state,'$.conflicts') > 0
    OR json_extract(state,'$.pending') OR json_extract(state,'$.cover.pending')
    OR json_extract(state,'$.cover.conflict') OR json_extract(state,'$.failure') IS NOT NULL;

-- A successful repair can be followed by a recurrence before anyone opens
-- Settings. End the affected occurrence as part of the repair transaction.
CREATE TRIGGER sync_document_update AFTER UPDATE OF state ON album_documents
WHEN NEW.state IS NOT OLD.state BEGIN
    UPDATE sync_issues SET resolved_at=unixepoch()
    WHERE library='music' AND resolved_at IS NULL AND slot='document:'||NEW.album_id
        AND json_extract(OLD.state,'$.issue') IS NOT json_extract(NEW.state,'$.issue');
    UPDATE sync_issues SET resolved_at=unixepoch()
    WHERE library='music' AND resolved_at IS NULL AND slot='conflict:'||NEW.album_id
        AND NOT json_array_length(NEW.state,'$.conflicts');
    UPDATE sync_issues SET resolved_at=unixepoch()
    WHERE library='music' AND resolved_at IS NULL AND slot='metadata:'||NEW.album_id
        AND NOT json_extract(NEW.state,'$.pending') AND json_extract(NEW.state,'$.failure') IS NULL;
    UPDATE sync_issues SET resolved_at=unixepoch()
    WHERE library='music' AND resolved_at IS NULL AND slot='cover:'||NEW.album_id
        AND NOT json_extract(NEW.state,'$.cover.pending') AND NOT json_extract(NEW.state,'$.cover.conflict');
END;
CREATE TRIGGER sync_document_delete AFTER DELETE ON album_documents BEGIN
    UPDATE sync_issues SET resolved_at=unixepoch()
    WHERE library='music' AND resolved_at IS NULL AND slot IN
        ('document:'||OLD.album_id,'conflict:'||OLD.album_id,'metadata:'||OLD.album_id,'cover:'||OLD.album_id);
END;
CREATE TRIGGER sync_lyrics_update AFTER UPDATE ON track_lyrics
WHEN (OLD.pending OR OLD.issue IS NOT NULL) AND NOT NEW.pending AND NEW.issue IS NULL BEGIN
    UPDATE sync_issues SET resolved_at=unixepoch()
    WHERE library='music' AND resolved_at IS NULL AND slot='lyrics:'||NEW.track_id;
END;
CREATE TRIGGER sync_lyrics_delete AFTER DELETE ON track_lyrics BEGIN
    UPDATE sync_issues SET resolved_at=unixepoch()
    WHERE library='music' AND resolved_at IS NULL AND slot='lyrics:'||OLD.track_id;
END;
CREATE TRIGGER sync_transfer_delete AFTER DELETE ON collection_failures BEGIN
    UPDATE sync_issues SET resolved_at=unixepoch()
    WHERE library='music' AND resolved_at IS NULL
        AND slot='transfer:'||OLD.album_id||':'||OLD.kind||':'||OLD.item_id;
END;
