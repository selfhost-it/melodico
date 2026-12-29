-- Guard results belong to the scan that observed them. Keep them out of public job progress.
ALTER TABLE jobs ADD COLUMN scan_refusals TEXT CHECK (scan_refusals IS NULL OR json_valid(scan_refusals));

-- Look up outstanding warnings without walking the history of successful watcher jobs.
CREATE INDEX jobs_scan_refusals ON jobs(id) WHERE scan_refusals IS NOT NULL;
