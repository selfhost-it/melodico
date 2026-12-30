-- Only a complete, recognized preference may enable LRCLIB or album writes.
-- Preserve the time of the user's choice. The old mirror stays a read source.
WITH previous AS (
    SELECT json_extract(value, '$.mode') AS mode,
           json_extract(value, '$.storage') AS storage,
           updated_at
      FROM settings
     WHERE key = 'lyrics'
       AND json_type(value) = 'object'
       AND (SELECT count(*) FROM json_each(settings.value)) = 2
       AND json_extract(value, '$.mode') IN ('off', 'on_demand', 'automatic')
       AND json_extract(value, '$.storage') IN ('data', 'album', 'external')
)
INSERT INTO settings (key, value, updated_at)
    SELECT 'lyrics.mode', json_quote(mode), updated_at FROM previous
    UNION ALL
    SELECT 'storage.music.lyrics', json_quote(CASE storage WHEN 'album' THEN 'album' ELSE 'data' END),
           updated_at FROM previous;

DELETE FROM settings WHERE key = 'lyrics';
