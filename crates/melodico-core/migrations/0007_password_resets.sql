-- Links to choose a new password (LIR-97), created by an admin. The link holds a random token; the
-- database only its hash. A user has one link at most: a new one deletes the others.
CREATE TABLE password_resets (
    -- Hex SHA-256 of the token.
    token_hash TEXT PRIMARY KEY NOT NULL,
    user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    used_at    INTEGER
) STRICT;

CREATE INDEX password_resets_user ON password_resets (user_id);
