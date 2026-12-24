-- Optional, versioned analysis from the most recent successful scan.
-- Existing files are read once before their analysis can be reused.
ALTER TABLE audiobook_files ADD COLUMN analysis TEXT;
