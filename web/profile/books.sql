-- Keep the three playable titles first in added order. Add one author per four extra titles,
-- including coauthors. Give a few other authors the same genre as the playable ones.
BEGIN;
UPDATE audiobooks SET genre='History', added_at=1700000000;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i < @books - 3)
INSERT INTO audiobooks (folder_path, title, authors, genre, description, kind, duration_ms, added_at)
SELECT 'Profile ' || i, 'Volume ' || i,
       CASE WHEN i % 5 = 0 THEN json_array('Writer ' || ((i-1)/4), 'Coauthor')
            ELSE json_array('Writer ' || ((i-1)/4)) END,
       CASE WHEN i <= 20 THEN 'History' ELSE 'Drama' END,
       replace(hex(zeroblob(128)), '00', 'text '), 'files', 9000000, 1700000000 - i
FROM n;

INSERT INTO audiobook_progress(user_id, book_id, chapter_idx, position_ms, started_at, updated_at, finished)
SELECT 1, id, 0, CASE WHEN id%2 THEN 9000000 ELSE 9000 END, 1700000000-id, 1700000000-id, id%2
FROM audiobooks WHERE folder_path LIKE 'Profile %' ORDER BY id LIMIT 14;
COMMIT;
