-- The play queue of each user (LIR-192): found again on another browser, and by the Subsonic apps
-- (getPlayQueue, savePlayQueue). docs/streaming.md, "Queue".

-- track_ids: a JSON array of track ids in the order they play, a track maybe twice; no foreign key,
-- so a track gone from the library stays in the list and the reading leaves it out.
-- current_index: the current track in track_ids, from 0. changed_by: the client that saved it.
CREATE TABLE play_queue (
    user_id       INTEGER PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    track_ids     TEXT NOT NULL CHECK (json_valid(track_ids) AND json_type(track_ids) = 'array'),
    current_index INTEGER NOT NULL CHECK (current_index >= 0),
    position_ms   INTEGER NOT NULL CHECK (position_ms >= 0),
    updated_at    INTEGER NOT NULL,
    changed_by    TEXT NOT NULL
) STRICT;
