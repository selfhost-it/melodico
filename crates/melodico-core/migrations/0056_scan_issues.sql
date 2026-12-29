-- Current music diagnostics, replaced only on successful scans. No job history or raw errors.
CREATE TABLE scan_issues (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL,
    phase TEXT NOT NULL,
    category TEXT NOT NULL,
    observed_at INTEGER NOT NULL
);
CREATE TABLE scan_issue_scope (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    checked_at INTEGER NOT NULL,
    folders TEXT CHECK (folders IS NULL OR json_valid(folders)),
    folder_count INTEGER NOT NULL,
    found INTEGER NOT NULL,
    truncated INTEGER NOT NULL
);
