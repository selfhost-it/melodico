-- Per-user data (LIR-111): ratings, favorites, disabled tracks and listens. docs/database.md, "Per-user
-- data". Every row refers to a stable library id, never to a path, and goes with its user.

-- kind and ref_id: a row of tracks, albums or artists. The triggers at the end delete the rows of a
-- deleted item, so no row points to an item that is gone.
CREATE TABLE ratings (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind       TEXT NOT NULL CHECK (kind IN ('track', 'album', 'artist')),
    ref_id     INTEGER NOT NULL,
    rating     INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 5),
    updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (user_id, kind, ref_id)
) STRICT;
CREATE INDEX ratings_by_ref ON ratings (kind, ref_id);

CREATE TABLE favorites (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind       TEXT NOT NULL CHECK (kind IN ('track', 'album', 'artist')),
    ref_id     INTEGER NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (user_id, kind, ref_id)
) STRICT;
CREATE INDEX favorites_by_ref ON favorites (kind, ref_id);

-- "Disattiva" on the Tracks and Album boards: the track is not played for this user.
CREATE TABLE disabled_tracks (
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    track_id   INTEGER NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (user_id, track_id)
) STRICT;
CREATE INDEX disabled_tracks_by_track ON disabled_tracks (track_id);

CREATE TABLE plays (
    id          INTEGER PRIMARY KEY,
    user_id     INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    track_id    INTEGER NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    played_at   INTEGER NOT NULL,
    listened_ms INTEGER NOT NULL DEFAULT 0 CHECK (listened_ms >= 0),
    source      TEXT NOT NULL CHECK (source IN ('web', 'subsonic')),
    -- The client, for example "Lirico web" or the Subsonic app name.
    client      TEXT
) STRICT;
CREATE INDEX plays_by_user ON plays (user_id, played_at);
CREATE INDEX plays_by_track ON plays (track_id, user_id, played_at);

-- One row per user and track played: kept by the triggers below in the transaction that writes plays.
CREATE TABLE play_stats (
    user_id        INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    track_id       INTEGER NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
    play_count     INTEGER NOT NULL CHECK (play_count > 0),
    last_played_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, track_id)
) STRICT;
CREATE INDEX play_stats_by_track ON play_stats (track_id);

CREATE TRIGGER plays_count AFTER INSERT ON plays BEGIN
    INSERT INTO play_stats (user_id, track_id, play_count, last_played_at)
    VALUES (NEW.user_id, NEW.track_id, 1, NEW.played_at)
    ON CONFLICT (user_id, track_id) DO UPDATE
    SET play_count = play_count + 1, last_played_at = max(last_played_at, excluded.last_played_at);
END;

CREATE TRIGGER plays_uncount AFTER DELETE ON plays BEGIN
    DELETE FROM play_stats
    WHERE user_id = OLD.user_id AND track_id = OLD.track_id AND play_count <= 1;
    UPDATE play_stats
    SET play_count = play_count - 1,
        last_played_at = (SELECT max(played_at) FROM plays
                          WHERE user_id = OLD.user_id AND track_id = OLD.track_id)
    WHERE user_id = OLD.user_id AND track_id = OLD.track_id;
END;

-- A deleted track, album or artist takes its ratings and favorites with it.
CREATE TRIGGER tracks_user_data AFTER DELETE ON tracks BEGIN
    DELETE FROM ratings WHERE kind = 'track' AND ref_id = OLD.id;
    DELETE FROM favorites WHERE kind = 'track' AND ref_id = OLD.id;
END;

CREATE TRIGGER albums_user_data AFTER DELETE ON albums BEGIN
    DELETE FROM ratings WHERE kind = 'album' AND ref_id = OLD.id;
    DELETE FROM favorites WHERE kind = 'album' AND ref_id = OLD.id;
END;

CREATE TRIGGER artists_user_data AFTER DELETE ON artists BEGIN
    DELETE FROM ratings WHERE kind = 'artist' AND ref_id = OLD.id;
    DELETE FROM favorites WHERE kind = 'artist' AND ref_id = OLD.id;
END;
