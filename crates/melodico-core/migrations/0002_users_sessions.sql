-- Users (LIR-83). A user signs in with a password (Argon2id, LIR-84) or through OIDC only, and then
-- has no password hash.
CREATE TABLE users (
    id             INTEGER PRIMARY KEY,
    -- shortcut: NOCASE folds ASCII letters only, so "Élise" and "élise" are two users; use a
    -- normalized column if usernames outside ASCII must collide.
    username       TEXT NOT NULL COLLATE NOCASE UNIQUE,
    display_name   TEXT NOT NULL,
    email          TEXT,
    password_hash  TEXT,
    role           TEXT NOT NULL DEFAULT 'user' CHECK (role IN ('admin', 'user', 'listener')),
    -- Permissions that differ from those of the role (LIR-91).
    perm_overrides TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(perm_overrides)),
    lib_music      INTEGER NOT NULL DEFAULT 1 CHECK (lib_music IN (0, 1)),
    lib_audiobooks INTEGER NOT NULL DEFAULT 1 CHECK (lib_audiobooks IN (0, 1)),
    lib_radio      INTEGER NOT NULL DEFAULT 1 CHECK (lib_radio IN (0, 1)),
    max_quality    TEXT NOT NULL DEFAULT 'original' CHECK (max_quality IN ('original', '320', '128')),
    oidc_issuer    TEXT,
    oidc_subject   TEXT,
    -- Preferences of the interface (LIR-101).
    prefs          TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(prefs)),
    disabled       INTEGER NOT NULL DEFAULT 0 CHECK (disabled IN (0, 1)),
    created_at     INTEGER NOT NULL DEFAULT (unixepoch()),
    last_login_at  INTEGER,
    last_seen_at   INTEGER,
    UNIQUE (oidc_issuer, oidc_subject)
) STRICT;

-- Sessions of the web app (LIR-85): the cookie holds a random token, the database only its hash.
CREATE TABLE sessions (
    -- Hex SHA-256 of the token.
    id           TEXT PRIMARY KEY NOT NULL,
    user_id      INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at   INTEGER NOT NULL,
    last_seen_at INTEGER NOT NULL,
    expires_at   INTEGER NOT NULL,
    remember     INTEGER NOT NULL CHECK (remember IN (0, 1)),
    ip           TEXT,
    user_agent   TEXT,
    client_label TEXT,
    auth_method  TEXT NOT NULL CHECK (auth_method IN ('password', 'oidc'))
) STRICT;

CREATE INDEX sessions_user ON sessions (user_id);
