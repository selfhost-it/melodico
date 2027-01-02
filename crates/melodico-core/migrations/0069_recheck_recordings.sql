-- Revisit disputed associations once, even when the document stamp is unchanged.
-- Keep NULL for interrupted audio refreshes requiring sample verification.
UPDATE album_documents SET stamp = 'check'
WHERE stamp IS NOT NULL AND json_extract(state, '$.issue') = 'ambiguous';
