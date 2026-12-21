-- Scans continue to match credits by the original name.
ALTER TABLE audiobook_authors ADD COLUMN display_name TEXT;
ALTER TABLE audiobook_authors ADD COLUMN sort_name TEXT;
ALTER TABLE audiobook_authors ADD COLUMN bio TEXT;
