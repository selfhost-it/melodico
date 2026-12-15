-- The stations each user listened to (LIR-288), for "Ultima radio" and the stations never heard
-- (LIR-290). `station` is the uuid of the station: radio_stations is replaced whole at each
-- update of the catalog, so no foreign key can point to it.
CREATE TABLE radio_listens (
    user_id          INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    station          TEXT NOT NULL,
    listen_count     INTEGER NOT NULL CHECK (listen_count > 0),
    last_listened_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, station)
) STRICT;
CREATE INDEX radio_listens_recent ON radio_listens (user_id, last_listened_at);
