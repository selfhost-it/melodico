-- Choose again at the next full scan the covers that a file the system could not read may have cost an
-- album: it has none, or the picture of its first track although its folder has an image.
UPDATE albums SET file_values = json_remove(file_values, '$.cover_stamp')
WHERE json_extract(file_values, '$.cover_source') = 'none'
   OR (json_extract(file_values, '$.cover_source') = 'embedded'
       AND json_extract(file_values, '$.cover_stamp') <> 'none');
