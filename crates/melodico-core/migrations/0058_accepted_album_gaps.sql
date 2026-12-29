-- An administrator acknowledges one specific set of missing positions.
CREATE TABLE accepted_album_gaps (
    album_id INTEGER PRIMARY KEY REFERENCES albums(id) ON DELETE CASCADE,
    signature TEXT NOT NULL
) STRICT;
