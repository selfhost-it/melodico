-- Keep progress independent of job attempts so a restart or cancellation can resume.
CREATE TABLE collection_transfer (
    singleton INTEGER PRIMARY KEY CHECK (singleton=1),
    job_id INTEGER NOT NULL REFERENCES jobs(id),
    categories TEXT NOT NULL CHECK (json_valid(categories)),
    total INTEGER NOT NULL,
    written INTEGER NOT NULL DEFAULT 0,
    kept INTEGER NOT NULL DEFAULT 0,
    failed INTEGER NOT NULL DEFAULT 0,
    full INTEGER NOT NULL DEFAULT 0
) STRICT;

-- Compact private identifiers. No file bodies or absolute paths in this queue.
CREATE TABLE collection_plan (
    singleton INTEGER PRIMARY KEY CHECK (singleton=1),
    items TEXT NOT NULL CHECK (json_valid(items))
) STRICT;

-- Files with no ordinary pending save, e.g. a missing local archive.
CREATE TABLE collection_failures (
    album_id INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    item_id INTEGER NOT NULL,
    reason TEXT NOT NULL,
    revision TEXT NOT NULL,
    conflict INTEGER NOT NULL,
    categories TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(categories)),
    PRIMARY KEY (album_id, kind, item_id)
) STRICT;

-- A successful export records file units for the administrator's save counters.
CREATE TABLE collection_copies (
    album_id INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    item_id INTEGER NOT NULL,
    PRIMARY KEY (album_id, kind, item_id)
) STRICT;

-- Compare each queued file with its own result. Publishing one transcript can
-- queue a new metadata document without reducing the total outstanding count.
CREATE VIEW collection_save_status(slot,done,pending,conflict) AS
WITH docs AS (
   SELECT d.album_id,
    json_extract(state,'$.baseline_hash') IS NOT NULL AS saved,
    coalesce(json_extract(state,'$.pending'),0) AS pending,
    coalesce(json_array_length(state,'$.conflicts'),0)>0 OR json_extract(state,'$.issue') IS NOT NULL AS conflict,
    json_extract(state,'$.cover.managed') IS NOT NULL AS cover,
    coalesce(json_extract(state,'$.cover.pending'),0) AS cover_pending,
    coalesce(json_extract(state,'$.cover.conflict'),0) AS cover_conflict
    FROM album_documents d JOIN albums a ON a.id=d.album_id WHERE a.track_count>0
)
    SELECT 'metadata:'||album_id AS slot, saved AND NOT pending AND NOT conflict AS done,
     pending AND NOT conflict AS pending, conflict FROM docs
    UNION ALL
    SELECT 'cover:'||album_id,cover AND NOT cover_pending AND NOT cover_conflict,cover_pending AND NOT cover_conflict,cover_conflict FROM docs
    UNION ALL
    SELECT 'lyrics:'||t.id,0,l.pending AND l.issue IS NOT 'lyrics_changed',l.issue IS 'lyrics_changed'
     FROM track_lyrics l JOIN tracks t ON t.id=l.track_id AND t.fingerprint=l.fingerprint WHERE t.missing_since IS NULL
    UNION ALL
    SELECT CASE kind WHEN 'portrait' THEN kind||':'||album_id ELSE kind||':'||item_id END,0,NOT conflict, conflict FROM collection_failures
    UNION ALL
    SELECT CASE kind WHEN 'portrait' THEN kind||':'||album_id ELSE kind||':'||item_id END,1,0,0 FROM collection_copies c
     WHERE NOT EXISTS (SELECT 1 FROM collection_failures x WHERE x.album_id=c.album_id AND x.kind=c.kind AND x.item_id=c.item_id)
       AND (c.kind<>'lyrics' OR EXISTS (
         SELECT 1 FROM tracks t JOIN track_lyrics l ON l.track_id=t.id AND l.fingerprint=t.fingerprint
         WHERE t.id=c.item_id AND t.album_id=c.album_id AND t.missing_since IS NULL AND NOT l.pending))
       AND NOT (c.kind='cover' AND EXISTS (SELECT 1 FROM docs WHERE album_id=c.album_id AND cover));
