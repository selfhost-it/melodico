-- Include instrumental declarations without a text file. The path index
-- alone cannot find them. Avoid reading every document on each watcher event.
CREATE INDEX albums_with_lyrics ON album_documents(album_id)
    WHERE instr(state,'"lyrics":')>0;

-- The stamp follows a potentially large JSON value in the row. Read it
-- directly from a covering index before opening a changed document.
CREATE INDEX album_stamps ON album_documents(album_id, stamp);

-- Folder checks need the work IDs of known access failures only.
CREATE INDEX album_access_failures ON album_documents(album_id) WHERE
    json_extract(state,'$.failure') IS NOT NULL
    OR (json_extract(state,'$.cover.pending') AND json_extract(state,'$.cover.failure') IS NOT NULL);
CREATE INDEX book_access_failures ON book_documents(book_id) WHERE
    json_extract(state,'$.failure') IS NOT NULL OR json_extract(state,'$.cover.failure') IS NOT NULL;
