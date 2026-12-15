-- no-transaction
-- The id of a deleted user is never given again (LIR-493): logs, exports and an open admin page name
-- users by id. SQLite gives that guarantee only to a table created with AUTOINCREMENT, so users is
-- rebuilt as the SQLite documentation says (https://sqlite.org/lang_altertable.html#otheralter).
-- Foreign keys go off first, outside a transaction, so that dropping the old table deletes nothing
-- in the tables that reference it. Run again after a crash, it rebuilds the table again.
PRAGMA foreign_keys = OFF;

BEGIN IMMEDIATE;

CREATE TABLE users_new (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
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

INSERT INTO users_new (id, username, display_name, email, password_hash, role, perm_overrides,
                       lib_music, lib_audiobooks, lib_radio, max_quality, oidc_issuer, oidc_subject,
                       prefs, disabled, created_at, last_login_at, last_seen_at)
SELECT id, username, display_name, email, password_hash, role, perm_overrides,
       lib_music, lib_audiobooks, lib_radio, max_quality, oidc_issuer, oidc_subject,
       prefs, disabled, created_at, last_login_at, last_seen_at
FROM users;

DROP TABLE users;
ALTER TABLE users_new RENAME TO users;

COMMIT;

PRAGMA foreign_keys = ON;
