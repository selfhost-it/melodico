-- The format of an album whose tracks differ is the code "mixed", which the web app translates
-- (LIR-475); the scan wrote the Italian word before.
UPDATE albums SET format_summary = 'mixed' WHERE format_summary = 'Misto';
