-- Settings edited from the UI (LIR-260) and schedules (LIR-56): one JSON value per key.
CREATE TABLE settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL CHECK (json_valid(value)),
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;

-- Background jobs (LIR-55).
CREATE TABLE jobs (
    id           INTEGER PRIMARY KEY,
    kind         TEXT NOT NULL,
    state        TEXT NOT NULL DEFAULT 'queued'
                 CHECK (state IN ('queued', 'running', 'done', 'failed', 'cancelled')),
    progress     INTEGER NOT NULL DEFAULT 0 CHECK (progress BETWEEN 0 AND 100),
    message      TEXT,
    counters     TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(counters)),
    started_at   INTEGER,
    finished_at  INTEGER,
    error        TEXT,
    -- A user or a schedule.
    triggered_by TEXT NOT NULL
) STRICT;
