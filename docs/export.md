# Export of user data

An admin can export the data of every user to one file: a copy to keep, or to move to another server.
It holds no secrets. The code is in `crates/melodico-core/src/export.rs`.

## Run and download

- `POST /api/admin/export` starts the job `export`: 202 with `{"job_id": …}`, or 409 `job_running` while
  an export runs. The message of the job names the file.
- The job writes `{data_dir}/exports/melodico-export-YYYYMMDD-HHMMSS.json.gz`; the time in the name is UTC.
  The file gets its name only once complete, so an export that fails leaves nothing that looks good.
- `GET /api/admin/export` downloads the newest complete export (`application/gzip`, as an attachment),
  or answers 404 `not_found` before the first. The download has no time limit.
- Only admins: 401 without a user, 403 `forbidden` for other users.
- melodico does not delete old exports.

## Format

A gzip file with one JSON object:

```json
{
  "schema_version": 1,
  "melodico_version": "0.1.0",
  "exported_at": "2026-12-07T16:20:00.123Z",
  "sections": {
    "<section>": [{ "...": "one object per row" }]
  }
}
```

- `schema_version` goes up when a field changes meaning or goes away. New sections and new fields keep
  it.
- `exported_at` is RFC 3339, UTC.
- All sections come from one read transaction, so they agree with each other.
- Rows go from SQLite to the gzip stream one at a time: memory stays flat however much data there is.

## Sections

Each kind of user data has its section, with the tables it covers:

| Section | Contents |
| --- | --- |
| users | users, without password hashes, sessions or keys |
| `ratings`, `favorites`, `disabled_tracks`, `plays`, `play_stats` | per user; each row names its track, album folder or artist by id and by path or name |
| `queue` | per user: `user_id`, `tracks` in order (`track_id`, `path`, null for a track gone from the library), `current_index`, `position_ms`, `updated_at`, `changed_by` |
| `playlist_plays` | Last web play per listener and playlist, with `user_id`, `playlist_id` and `played_at` in Unix seconds |
| `playlists` | every playlist with its columns (`rules` as JSON, `cover_id` for the chosen image), `covers` (all saved image fields, oldest first) and `tracks` in order: `track_id`, `path` (null for a track gone from the library), `added_at` |
| `deezer_imports` | one object per imported album: `album_id`, `deezer_album_id`, `mode` (`replace` or `fill`), `use_cover` (1 or 0), `user_id`, `imported_at`, `mapping` (the choice of the user: `track_id`, `deezer_track_id` or null) and `matches` (`track_id`, `deezer_track_id`, `method`, `confidence` from 0 to 1) |
| `radio_stations` | personal stations: `id`, `owner_id`, `name`, `url`, `homepage`, `logo`, `published`, `created_at` |
| `radio_favorites` | per user: `station` (radio-browser `uuid` or the id of a personal station), `position`, `created_at` |
| `radio_history` | one row per start of a station: `user_id`, `station`, `started_at` |
| `audiobook_progress` | per user and book, including title, zero-based chapter, absolute position in milliseconds, start and update times (Unix seconds), and finished (1 or 0). The position is the one saved: past the end of a book with missing files |
| `audiobook_bookmarks` | bookmark id, user and book ids, title, zero-based chapter, absolute position in milliseconds, optional note and creation time (Unix seconds). The position is the one saved, as in `audiobook_progress` |
| `audiobook_imports` | one object per imported book with `book_id`, local `title`, `provider`, provider ids `work_id` and optional `edition_id`, `mode`, `use_cover` (1 or 0), `user_id` and `imported_at` (Unix seconds). Shared catalog records and artwork stay out of the export |
| `audiobook_favorites` | user and book ids, title and creation time (Unix seconds) |
| `audiobook_ratings` | user and book ids, title, rating (1 to 5) and last update (Unix seconds) |

Smart playlist rules store genre and artist ids, individually or in arrays. The export omits the
corresponding names. An id from one library can refer to a different artist or genre on another server.

The section `users` holds one object per user with `id`, `username`, `display_name`, `email`,
`role`, `perm_overrides` and `prefs` (JSON objects), `lib_music`, `lib_audiobooks` and `lib_radio` (1 or
0), `max_quality`, `oidc_issuer`, `oidc_subject`, `oidc_linked_at`, `disabled` (1 or 0), `created_at`,
`last_login_at` and `last_seen_at`. Timestamps use Unix seconds (UTC). The link date
`oidc_linked_at` is null for unlinked accounts and links made before dates were recorded.
The password hash is never included.

Never in the export: password hashes, sessions, API keys and tokens, Subsonic passwords, the master key.
The tables `settings` (server settings, encrypted keys), `ai_cost_acks` and `ai_functions` (AI settings), `ai_usage` (counters of the AI calls), `jobs` (job history), `sessions` (sign-in
sessions: only secrets), `password_resets` (links to a new password: tokens), `_sqlx_migrations` and the library tables (folders, albums, artists, tracks,
genres and their links), which a scan rebuilds, hold no user data and stay out.

## Adding a section

Add a `Section` to `SECTIONS` in `export.rs`:

- `name`: the key in `sections`;
- `tables`: the tables it covers;
- `rows`: a `sqlx::query_scalar!` that builds each row with `json_object(...) AS "row!: String"`, run on
  the connection it gets.

A test fails while a table is neither in a section nor in its list of tables without user data, so a
new table cannot be forgotten. Leave out every secret column, and document the section here.
