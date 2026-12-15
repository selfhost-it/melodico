-- Personal stations, favorites and history of the radio (LIR-291). A station is named by one id:
-- the uuid of radio-browser for the catalog, a random uuid for a personal station. radio_stations
-- is replaced whole at each update of the catalog, so no foreign key can point to it.

-- Stations added by hand: visible to their owner only until an admin publishes them.
CREATE TABLE radio_custom_stations (
    id         TEXT PRIMARY KEY NOT NULL,
    owner_id   INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    url        TEXT NOT NULL,
    homepage   TEXT NOT NULL DEFAULT '',
    -- The URL of the logo; empty for none.
    logo       TEXT NOT NULL DEFAULT '',
    published  INTEGER NOT NULL DEFAULT 0 CHECK (published IN (0, 1)),
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
CREATE INDEX radio_custom_stations_owner ON radio_custom_stations (owner_id);
CREATE INDEX radio_custom_stations_published ON radio_custom_stations (published);

-- The favorite stations of each user, in the order the user gives them.
CREATE TABLE radio_favorites (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    station    TEXT NOT NULL,
    position   INTEGER NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (user_id, station)
) STRICT;

-- One row each time a user starts a station: "Ultima radio" and the stations never heard.
CREATE TABLE radio_history (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    station    TEXT NOT NULL,
    started_at INTEGER NOT NULL
) STRICT;
CREATE INDEX radio_history_recent ON radio_history (user_id, started_at);
CREATE INDEX radio_history_station ON radio_history (user_id, station);

-- radio_history replaces radio_listens (LIR-288): the last start of each station is kept.
INSERT INTO radio_history (user_id, station, started_at)
    SELECT user_id, station, last_listened_at FROM radio_listens;
DROP TABLE radio_listens;

-- A personal station that goes, with its owner too, leaves no favorite or history behind.
CREATE TRIGGER radio_custom_stations_delete AFTER DELETE ON radio_custom_stations
BEGIN
    DELETE FROM radio_favorites WHERE station = OLD.id;
    DELETE FROM radio_history WHERE station = OLD.id;
END;
