# Database

melodico keeps library data, per-user data and the settings edited in the UI in one SQLite database,
`{data_dir}/melodico.db`. The code is in
`crates/melodico-core/src/db.rs` and `crates/melodico-core/src/db/`.

## Connections

- `db.write()`: one connection, kept open. Every write goes through it, so writes wait their turn, up to
  30 seconds, instead of failing at once with `SQLITE_BUSY`. Keep write transactions short: a write that
  waits longer fails with `PoolTimedOut`.
- `db.begin_write()`: a write transaction on that connection that takes the write lock of SQLite at once
  (`BEGIN IMMEDIATE`), waiting up to `busy_timeout` while another process, such as the `sqlite3` shell,
  writes. Open every write transaction with it: a deferred `BEGIN` reads first, and its first write fails
  with `SQLITE_BUSY_SNAPSHOT` ("database is locked") when another process wrote in between.
- `db.read()`: 4 read-only connections, whatever the number of CPU cores. In WAL mode the writer does not
  block them. Subsonic searches spanning multiple song batches read those batches and their credits
  in one transaction. At most two such transactions can run at once, leaving the other two connections
  for ordinary reads. A search waits for its turn before taking a connection and releases the reader
  before sending the response.

Every connection sets these pragmas:

| Pragma | Value |
| --- | --- |
| `journal_mode` | `WAL` |
| `synchronous` | `NORMAL`: with WAL, a power cut can lose the last commits but does not corrupt the file |
| `foreign_keys` | `ON` |
| `busy_timeout` | 5000 ms |
| `temp_store` | `MEMORY` |
| `mmap_size` | 0: no memory map (below) |
| `cache_size` | 8 MiB for the writer, 2 MiB for each read connection |

Without a memory map, reads copy pages from the page cache of the kernel into the cache of the
connection. With one, each connection maps the pages it reads, and the resident memory (RSS) of the
server counts them once per connection: with `perf100k`, a database of 91 MiB, the server held 320 MB
after 3,000 requests with a memory map and 66 MB without. The kernel
can drop these pages, but the memory tools show them as the server's.

Every 60 seconds, `melodico serve` checks for new writes. After a full period without a write,
it copies any outstanding WAL into the database file and truncates it (`PRAGMA wal_checkpoint(TRUNCATE)`). If a reader holds part of the WAL, it tries again after
the next idle period. While writes go on, SQLite checkpoints by itself every
1000 pages.

## Migrations

- Migrations are SQL files in `crates/melodico-core/migrations/`, named `NNNN_description.sql`; the number
  is the version. `sqlx::migrate!` builds them into the binary.
- Add one with `sqlx migrate add --source crates/melodico-core/migrations --sequential <description>`.
- Never edit a migration once it is on `main`: melodico refuses a database where an applied migration
  differs from the one in the binary. Write a new migration instead.
- Tables are `STRICT`. Times are `INTEGER` Unix seconds, UTC. JSON values are `TEXT` with
  `CHECK (json_valid(…))`.

At start, `melodico serve` applies the migrations the database lacks:

1. A new database gets every migration.
2. If a database already has migrations and some are missing, melodico first copies it with `VACUUM INTO`
   to `{data_dir}/backups/pre-migration-<last applied migration>-<UTC time>.db`, for example
   `pre-migration-1-20261207T120000Z.db`, and logs the path. Of the snapshots of one version, melodico keeps
   the first, taken before any attempt, and the latest: a migration that fails at every restart leaves two
   snapshots, not one per restart.
3. If the database has a migration the binary does not know, a newer melodico migrated it: the start stops
   with a message that names the migration.

To go back to an older melodico after a migration:

1. Stop melodico.
2. Delete `melodico.db-wal` and `melodico.db-shm`.
3. Replace `melodico.db` with the snapshot.
4. Start the older version.

Changes made after the snapshot are lost.

## Queries

- Values reach SQL only as bind parameters (`?`), never inside the SQL text. The smart playlist
  query builder adds identifiers from a closed list. The lists of the library API
  (`melodico_core::library`) build their SQL with `sqlx::QueryBuilder` from
  constant fragments of the code, one per sort and filter, and bind every value of the request
  (`push_bind`); no text of the request becomes SQL. sqlx takes SQL text
  only as `&'static str`; text built at run time must be wrapped in `sqlx::AssertSqlSafe`. Review
  enforces the rule: `AssertSqlSafe` appears only in tests.
- Queries use the macros `sqlx::query!`, `query_as!` and `query_scalar!`: the build checks the SQL, the
  parameters and the column types against the schema of the migrations. `sqlx::query` is for the
  statements the macros cannot check, such as pragmas and `VACUUM INTO`.
- Builds are offline (`SQLX_OFFLINE=true` in `.cargo/config.toml`): the macros read the query cache in
  `.sqlx/`, which is committed with the code.
- After changing a query or a migration, run `tools/sqlx-prepare` and commit `.sqlx/`.
  `tools/sqlx-prepare --check` fails when a query is missing from `.sqlx/` or differs from it,
  and when a file in `.sqlx/` belongs to no query.

## Library

Migration `0003_library` holds the music library:

| Table | Contents |
| --- | --- |
| `folders` | Folders of `music_dir`: `path` relative to it (unique), `parent_id`, `mtime` |
| `albums` | One per folder (`folder_id` unique): titles, main artist, dates, genre, track aggregates, cover |
| `artists` | The normalized lookup key is unique. Portable identities distinguish namesakes. The scan updates counts and removes orphan artists. `image_ref` holds a Deezer artist ID, `local-<sha256>` for a local picture or null |
| `tracks` | One per file: `path` (unique), size, `fingerprint`, tags, audio format, `missing_since` |
| `track_artists` | Artists of a track: `role` `primary` or `featured`, `position`, `name` as the track spells it |
| `genres` | One per normalized name (`name_norm` unique) |
| `track_genres` | Genres of a track, `position` 0 the main one, `name` the spelling of the track |
| `album_genres` | Derived by the scan from `track_genres`: `is_primary` marks the album genre |

Migration `0060_album_documents` adds one private row per album with a portable document,
a local edit or an unresolved read error. The row contains the original validated document,
current tag values, database fallbacks, newer local corrections and the effective document.
The scanner records the exact input digest, local track associations, field conflicts and
read errors here so they survive a restart. Only the effective document is portable.
Deleting an album removes its row. [Album scanning](scan.md#portable-album-metadata)
rebuilds the ordinary library and search indexes from the resolved fields.

Migration `0011_library_rules` adds what the library rules of the scan need
([scan.md](scan.md)): the spelling of each artist and genre link (`track_artists.name`, `track_genres.name`), and the
counts of each artist (`artists.album_count`, `track_count`, `featured_count`).

Migration `0049_replay_gain_rescan` resets `tracks.file_mtime` to zero so the scan reads the
ReplayGain tags of existing files once. The values go in `tracks.file_tags` under `replay_gain`.
Migration `0051_cover_rescan` removes `cover_stamp` from the `albums.file_values` of the albums that may
have lost their cover to a read error, so the next full scan chooses it again
([scan.md](scan.md#covers)).

- Values read from the files and values imported or edited stay apart, so "Undo Deezer import" always
  works. `albums.file_values` and `tracks.file_tags` hold what the files say, `override_values` what
  Deezer or an edit set. Columns such as `title`, `year` or `label` hold the effective value, the one
  shown: the file value unless `override_values` has the key, that is
  `json_patch(file_values, override_values)`. Restoring from files empties `override_values` and
  writes the file values back to the columns.
- Ids are stable: per-user data, playlists and Deezer data refer to `tracks.id`, never to a path. A
  moved file keeps its id (same fingerprint), and a missing track keeps it until cleanup (365 days by default)
  ([scan.md](scan.md#missing-tracks)). Tracks, albums and artists use `AUTOINCREMENT`: the id of a
  deleted row is never given to a new one.
- The scan removes empty albums before empty folders, then checks for orphan artists and genres.
  It keeps artists that users have rated or saved as favorites. A folder that still has an album,
  or an album that still has tracks, cannot be deleted. Deleting a track, an artist or a genre
  deletes its links. The rules of smart playlists hold ids of artists and genres, which the scan therefore
  keeps: `genres` has no `AUTOINCREMENT`, so a new genre would take the id of the last one deleted.
- Indexes serve the pages: albums by artist, title, date added and genre; tracks by album, date added,
  genre, artist, fingerprint, and missing tracks. A test checks the plan of each query
  (`db/tests/library.rs`). Migration `0013_present_tracks_album` adds the album of each present
  track by track id: the albums list sums the plays and ratings of a user per album through it, without
  reading the rows of `tracks`.

Migration `0020_deezer_imports` keeps the Deezer imports ([deezer.md](deezer.md#import)):
`deezer_imports`, one per imported album (`deezer_album_id`, `mode`, `use_cover`, the `mapping` the user
sent, `user_id`, `imported_at`), and `track_matches`, one per file that took a Deezer track
(`deezer_track_id`, `method`, `confidence` from 0 to 1). Both go with their album or track
(`ON DELETE CASCADE`). The values imported are in `override_values`: on an album the keys `title`,
`sort_title`, `release_date`, `year`, `label`, `album_artist_id`, `genre_primary_id`, `genres` (the
genre ids, the main one first) and the cover columns; on a track `title`, `sort_title`, `disc_no`,
`track_no` and `artists` (the names, the main artists first).

For audiobooks, migration `0043_audiobook_colors` adds `audiobooks.dominant_color`. The scanner
stores the file cover's color as `#rrggbb` or null. An imported cover stores its own `dominant_color`
beside `cover_hash` in `override_values`. The API derives the darker background color from the
active cover on read. Dropping the override restores the most recently scanned file color.

## Per-user data

Migration `0004_user_data` holds what each user does with the library. Every row belongs to a user
(`ON DELETE CASCADE` on `users`) and refers to a stable library id, never to a path, so it survives
moves and renames.

| Table | Contents |
| --- | --- |
| `ratings` | 1 to 5 stars on a track, an album or an artist: `kind` and `ref_id`, `updated_at` |
| `favorites` | Favorite tracks, albums and artists: `kind` and `ref_id`, `created_at` |
| `audiobook_favorites` | Favorite audiobooks by user and book id, with creation time. Deleting either removes the favorite. |
| `audiobook_ratings` | One rating (1 to 5 stars) per user and book, with the time of the last change. Deleting either removes the rating. |
| `disabled_tracks` | Tracks the user turned off ("Disable" on the Tracks and Album pages): not played for them |
| `plays` | One row per listen: `played_at`, `listened_ms`, `source` `web` or `subsonic`, `client` |
| `play_stats` | Per user and track: `play_count` and `last_played_at` |

- Migration `0041_home_indexes` extends `plays_by_user` with `track_id` and `listened_ms` so
  the Home statistics can read the entire time range from the index. The partial index
  `tracks_home_totals` covers duration and lossless status for present tracks only.
- `play_stats` follows `plays` through triggers, in the transaction that inserts or deletes the play:
  write only to `plays`. A test checks that the two agree (`db/tests/user_data.rs`).
- `ratings` and `favorites` point to a track, an album or an artist through `kind` and `ref_id`, so
  SQLite cannot check the reference: triggers delete them with the item, so no row points to an item
  that is gone. Deleting a track deletes its plays, stats and disabled rows through the foreign keys.
- Indexes serve the pages: recent plays of a user (`user_id`, `played_at`), plays and stats of a track,
  ratings and favorites of an item.

Migration `0010_radio_personal` adds what each user keeps of the radio
([radio.md](radio.md#personal-stations-favorites-and-history)): `radio_custom_stations` (personal
stations, `owner_id` with `ON DELETE CASCADE`), `radio_favorites` (with `position`) and
`radio_history` (one row per start). Favorites and history name a station by its id (`station`):
the radio-browser `uuid` or the id of a personal station, with no foreign key, since the catalog is
replaced whole; a trigger deletes them with a personal station. `radio_history` replaces
`radio_listens` of migration `0009_radio_listens` (per user and station, a count and the last
start), whose rows it takes over.

## Playlists

Migration `0039_playlist_covers` keeps uploaded and generated playlist covers in `playlist_covers`.
The active image is referenced by `playlists.cover_id`.

Migration `0014_playlists` holds the playlists of each user (`playlists`, `owner_id` with
`ON DELETE CASCADE`) and their tracks by position (`playlist_tracks`). A track of a playlist has no
foreign key, so a track that leaves the library stays as unavailable ([playlists.md](playlists.md)).

Migration `0057_playlist_unavailable` indexes `playlist_tracks.track_id`. Before a track
is deleted, a trigger stores its title and ordered artist names on each affected playlist
row. Rows that were already orphaned keep null names.

Migration `0047_playlist_plays` stores the last web play in Unix seconds in `playlist_plays`.
Its primary key is `(user_id, playlist_id)`. Deleting the user or playlist removes the row.
Clear history removes all `playlist_plays` rows for the signed-in user in the same transaction
as their music plays and per-track totals.

## Track waveforms

Migration `0053_track_waveforms` stores each calculated waveform in `track_waveforms`.
The primary key `track_id` references `tracks(id)` with cascading deletion. A row is usable
while its `fingerprint` matches the current track. The 56 bytes of the `bars` blob are the
normalized RMS levels from the original audio, in playback order. Backups include the
cache. User data exports omit it.

## Track lyrics

Migration `0054_track_lyrics` stores one [LRCLIB result](lyrics.md) per track. The fingerprint
must match the current recording. A JSON body contains lines. With a null body, `retry_at`
is the expiry time of a miss in Unix seconds or null for an instrumental recording.
Deleting a track cascades to its entry.

Migration `0061_lyrics_storage` lets the scanner save a copy of local lyrics alongside
their source, UTC update time, original track duration and relative audio path. Reads
still check local tags and files. A recording change can retain lyrics for the same
song and flag a timing mismatch. Instrumental markers and misses stay tied to the
recording. The pending flag and failure details survive a restart. A confirmed edit
can store the original file digest to detect later local changes. Unconfirmed previews
stay in memory and are excluded from backups.

The `lyrics_references` index stores album-relative paths and recording IDs from the
current album document. It contains no lyrics or listener data. A document update
refreshes this index in the same transaction. The `lyrics_ambiguous` view checks it
along with local selections and audio filenames before a scan, read or write can
associate a transcript by filename. The `exclusive_lyrics` view checks explicit
references separately so a track with a reserved name can still read its own text.

Migration `0067_collection_scan_indexes` adds a partial index of album IDs for documents
that mention lyrics. This includes instrumental recordings without a text file.
A watcher event selects the affected albums through the folder index. A full
scan can enumerate these IDs and compare file stamps without reading each
document body. Separate partial indexes locate music and audiobook folder
errors for explicit access checks.

When melodico creates the database, it sets playback lookup and database storage for
lyrics. A database with migrations already applied keeps its previous behavior even
before the first account is created. A missing setting on an upgraded server continues
to mean local-only lookup.

## Play queue

Migration `0015_play_queue` keeps the play queue of each user (`play_queue`, one row per user, `user_id`
with `ON DELETE CASCADE`): `track_ids` a JSON array in play order, `current_index` from 0,
`position_ms`, `updated_at` and `changed_by` (the client that saved it). The tracks have no foreign key:
reading the queue leaves out a track gone from the library ([streaming.md](streaming.md#queue)).
Migration `0052_queue_client` adds `queue_save_order`, the last sequence of up to eight recently used
pages per user. Replacing a row gives it the newest rowid. Only that page can save automatically.
Existing queues and clients without a page identifier use a placeholder. Deleting the queue deletes
these rows too. The request numbers stay out of user data exports.

## AI

Migration `0016_ai` holds the AI settings ([ai.md](ai.md#settings)): `ai_cost_acks`, one row per
provider whose costs an admin accepted (`user_id` with `ON DELETE SET NULL`, so the acceptance stays when
its admin is deleted, and `at`), and `ai_functions`, the provider and model of each function. The keys of
the providers are never in the database. Migration `0017_ai_usage` counts the AI calls of each user per
function and day (`ai_usage`, `user_id` with `ON DELETE CASCADE`), for the daily limits.

## Search

Migration `0012_search` creates `search_items` and `search_fts`. Triggers maintain one search item per
album, artist and track. Migration `0014_playlists` adds playlist triggers. FTS5 indexes the folded
names with the trigram tokenizer ([search.md](search.md)).

## Tables replaced whole

`radio_stations` is filled in a new table and swapped in by each update of the radio catalog
([radio.md](radio.md#tables)). Its statements use `sqlx::query`, since the macros cannot check the
new table, and no other table may reference it with a foreign key. The same transaction fills
`radio_places` again, the coordinates of the places on the map.

## Secrets

Secrets that melodico must read back, such as Subsonic keys, are stored encrypted
with AES-256-GCM under the master key ([configuration.md](configuration.md#master_key_file)), in a `TEXT`
column:

```rust
let aad = Aad::new("app_keys", "key_ciphertext", id);
let stored = master_key.encrypt(secret.as_bytes(), &aad); // v1:<key id>:<nonce>:<ciphertext>
let secret = master_key.decrypt(&stored, &aad)?; // Zeroizing<Vec<u8>>, zeroed when dropped
```

- The AAD binds the value to its table, column and row: copied to another row, it does not decrypt. The
  row is the primary key, never an implicit `rowid`, which `VACUUM` may change.
- Each value has a random 96-bit nonce and records the id of the key that encrypted it.
- `DecryptError::OtherKey`: another master key encrypted the value. Show the secret as "to be entered
  again"; the start goes on. `DecryptError::Invalid`: the value is malformed or was changed.
- Stored keys never appear in logs. The browser receives a new app key once, when it is created.
- AI provider keys are not stored in the database: the server reads them from its environment or files.
- `MasterKey::lookup(value)` is the HMAC-SHA256 of a secret, in hex, under a key derived from the master
  key: a column of it, `UNIQUE`, finds a row by its secret without decrypting every row.

## Users and sessions

- `users` (`melodico_core::users`): the username is unique whatever the case of its ASCII letters;
  `password_hash` is an Argon2id PHC string, or null for a user of OIDC only; `role` is `admin`,
  `user` or `listener`; `perm_overrides`, `lib_*` and `max_quality` are described in
  [permissions.md](permissions.md); `oidc_issuer` and `oidc_subject` together name one user.
  `oidc_linked_at` records the link time in Unix seconds, null for older links and unlinked accounts.
  `prefs` holds the preferences of the interface ([auth.md](auth.md), "Profile and preferences"). `id` uses
  `AUTOINCREMENT`, so the id of a deleted user is never given to a new one. The guarantee covers users
  deleted after migration 21. An id deleted before the upgrade was never recorded and can be given once
  more. Migration `0021_users_autoincrement` rebuilds the table with foreign keys off, so its rows and
  those that refer to them stay.
- `sessions` (`melodico_core::sessions`): the cookie of the web app holds a random token, and `id` is
  its SHA-256 in hex, so the database never holds a token. Deleting a user deletes its sessions; a new
  sign-in deletes the expired sessions of its user.
- `password_resets` (`melodico_core::password_resets`): `token_hash` is the SHA-256 of the token of a
  link to choose a new password; a new link of a user deletes the others, and deleting the user deletes
  them.
- `app_keys` (`melodico_core::app_keys`): the keys of the Subsonic apps, one per device
  ([auth.md](auth.md), "Keys for the apps"). `key_ciphertext` is the key encrypted for its row,
  `key_lookup` its lookup value; `last_used_at`, `last_ip` and `last_client` record the last use, and
  `revoked_at` the revocation, after which the key is refused. Deleting a user deletes its keys.

## Audiobook authors

Migration 0034 creates `audiobook_authors`. Each tag name gets a stable integer `id`.
The unique `name` uses SQLite `NOCASE` (ASCII case folding) and keeps the first spelling seen.
The migration reads existing credits in book ID and tag order. Triggers on insert and on updates
of `audiobooks.authors` register new nonblank names, including on a scan that updates an existing book.

A book keeps its original JSON array of names. Matching those names to `audiobook_authors.name`
in array order gives the API's `author_ids`. An author row survives retagging and removal of the last
book, so its ID and portrait are available again when a credit returns. The portrait file reference
(`image_ref`) and its SHA-256 (`image_hash`) are either both present or both null.

Migration 0044 adds three nullable text columns. `display_name` overrides the tag name on author
pages, `sort_name` overrides the automatic surname key, and `bio` stores a plain-text biography.
Scans still match credits by `name` and leave these values intact.

Migration 0045 links the library author to the catalog through the nullable, indexed
`book_author_id`. `linked_at` records the time of the link in Unix seconds. Catalog merges
move these references to the canonical record. Removing that record clears the foreign key.

## Tests

`melodico_core::db::testing::temp_db()` returns a new database with every migration in a temporary
`data_dir`, together with the `TempDir` that deletes it when dropped:

```rust
let (_dir, db) = temp_db().await; // `_dir`, not `_`: the directory lives as long as the binding
```

The tests of `melodico-core` always have it. Other crates turn on the `test-util` feature:

```toml
[dev-dependencies]
melodico-core = { path = "../melodico-core", features = ["test-util"] }
```

## Audiobook metadata (0030)

`book_works`, `book_editions` and `book_authors` store the bibliographic catalog.
`book_work_authors` orders the credits and `audiobook_imports` links each audiobook to one work
and an optional edition. The migration copies existing authors, year and description into
`audiobooks.file_values`. Each scan updates that JSON. The columns hold the effective values,
with keys in `override_values` taking precedence. A chosen cover adds `cover_ref` (numeric id as
text), `cover_hash` (SHA-256) and `dominant_color` to the overrides. An import without an available
replacement preserves those values unless the user opts out. The file cover columns remain unchanged.

Each catalog row is unique by `(provider, provider_id)`. Its `fetched_at` records when the provider
data was retrieved. Import time and importing user belong to the audiobook link. A redirect renames
an old row, or moves its imports, editions and work credits to an existing canonical row before
removing the duplicate. Author rows preserve previous photos and the first bibliography page when a
book import supplies neither. All these writes share a transaction with the audiobook update.

### Artist profiles and their copies

`artist_profiles` pairs each artist with a portable UUID. A shared profile stores
only the public fields of the main artist. The image reference and revision
belong to the portrait separately. `artist_updates` records work queued by a
confirmed change in the transaction that chose it. Only albums with this artist
as their main credit participate. `artist_copies` keeps per-album observations
and the hash of a picture this server actually wrote. Moving an album keeps
this history as long as the scanner recognizes the album.

Each changed observation queues its artist in `artist_refresh` in the same
transaction as the file stamp. The scanner compares the profile and portrait
copies after both passes and removes the request in the transaction that
records the result. If the process stops between those steps, the next scan
can complete the comparison even when every file is unchanged.
