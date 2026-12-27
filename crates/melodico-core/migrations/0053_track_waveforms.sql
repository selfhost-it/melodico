-- Amplitudes normalized to 0..100, one byte for each part of the track.
CREATE TABLE track_waveforms (
    track_id    INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    fingerprint TEXT NOT NULL,
    bars        BLOB NOT NULL CHECK (length(bars) = 56)
) STRICT;
