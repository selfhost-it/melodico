-- Only the latest explicitly confirmed selection is resumable. An id stays in
-- its original position even when a scan removes or replaces the recording.
CREATE TABLE lyrics_batch (
    singleton INTEGER PRIMARY KEY CHECK (singleton=1),
    job_id INTEGER NOT NULL REFERENCES jobs(id) ON DELETE CASCADE,
    retry_at INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE lyrics_batch_tracks (
    track_id INTEGER PRIMARY KEY,
    signature TEXT NOT NULL,
    outcome TEXT CHECK (outcome IN ('synced','plain','instrumental','missing','unusable','kept','skipped'))
) STRICT;
CREATE INDEX lyrics_batch_remaining ON lyrics_batch_tracks(track_id) WHERE outcome IS NULL;

-- Pre-upgrade scans did not index embedded lyrics. Make the next scan read
-- each old track once, including files with an epoch timestamp.
UPDATE tracks SET file_mtime = -9223372036854775808;
