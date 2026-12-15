-- Keys of the Subsonic apps (LIR-99), one per device. Old apps send the key as a password or as
-- md5(key + salt), so the server must read it back: it is encrypted, not hashed.
CREATE TABLE app_keys (
    id             INTEGER PRIMARY KEY,
    user_id        INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- The device, as "Substreamer · telefono".
    name           TEXT NOT NULL,
    -- AES-256-GCM under the master key (LIR-50), bound to this row.
    key_ciphertext TEXT NOT NULL,
    -- Hex HMAC-SHA256 of the key under a key derived from the master key: finds an `apiKey`.
    key_lookup     TEXT NOT NULL UNIQUE,
    created_at     INTEGER NOT NULL,
    last_used_at   INTEGER,
    last_ip        TEXT,
    -- The parameter `c` of the app.
    last_client    TEXT,
    revoked_at     INTEGER
) STRICT;

CREATE INDEX app_keys_user ON app_keys (user_id);
