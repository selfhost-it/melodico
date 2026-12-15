-- The album of each present track, by track id (LIR-142). docs/database.md, "Library".
-- The albums list sums the plays and the ratings of a user per album, so each play and rating needs the
-- album of its track. This index is a small part of the size of `tracks`: its pages stay in the page
-- cache of each connection, where reading the rows of `tracks` would copy most of the table again.
CREATE INDEX tracks_present_album ON tracks (id, album_id) WHERE missing_since IS NULL;
