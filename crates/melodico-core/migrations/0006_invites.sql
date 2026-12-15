-- Invitations (LIR-96): a link that creates a user with the rights the admin chose. The link holds a
-- random token; the database only its hash.
CREATE TABLE invites (
    id             INTEGER PRIMARY KEY,
    -- Hex SHA-256 of the token. A new link replaces it, so the old one stops working.
    token_hash     TEXT NOT NULL UNIQUE,
    created_by     INTEGER REFERENCES users (id) ON DELETE SET NULL,
    role           TEXT NOT NULL CHECK (role IN ('admin', 'user', 'listener')),
    perm_overrides TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(perm_overrides)),
    lib_music      INTEGER NOT NULL DEFAULT 1 CHECK (lib_music IN (0, 1)),
    lib_audiobooks INTEGER NOT NULL DEFAULT 1 CHECK (lib_audiobooks IN (0, 1)),
    lib_radio      INTEGER NOT NULL DEFAULT 1 CHECK (lib_radio IN (0, 1)),
    max_quality    TEXT NOT NULL DEFAULT 'original' CHECK (max_quality IN ('original', '320', '128')),
    -- An email or a name, to recognize the invitation.
    label          TEXT,
    created_at     INTEGER NOT NULL,
    expires_at     INTEGER NOT NULL,
    used_at        INTEGER,
    revoked_at     INTEGER
) STRICT;
