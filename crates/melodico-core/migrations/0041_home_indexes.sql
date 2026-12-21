-- Read listening time and track ids from the same user and date range as the plays.
DROP INDEX plays_by_user;
CREATE INDEX plays_by_user ON plays (user_id, played_at, track_id, listened_ms);

-- Keep the library totals scan independent of file tags and other track metadata.
CREATE INDEX tracks_home_totals ON tracks (duration_ms, is_lossless) WHERE missing_since IS NULL;
