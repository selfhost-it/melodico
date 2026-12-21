-- Last start of a playlist in the web player, private to each listener.
CREATE TABLE playlist_plays (
    user_id     INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    playlist_id INTEGER NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    played_at   INTEGER NOT NULL,
    PRIMARY KEY (user_id, playlist_id)
) STRICT;
