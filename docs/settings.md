# Settings

Settings opens on **Preferences** (`/settings` or `/settings/preferences`). Everyone can manage their
[account, preferences, sessions and app keys](auth.md#profile-and-preferences) here. The account menu's
Profile link and the old `/profile` address open this tab.

Admins see three more tabs in order:

- **Library management** (`/settings/library`), also opened by Settings in the account menu
- **Users** (`/settings/users`), also reached from the old `/users` address
- **AI and services** (`/settings/services`)

Other users see Preferences alone, even when following an admin link. The server status, public address
and version appear above the tabs for everyone. Only admins can expand **Server details** to see
HTTPS status, ffmpeg and its encoders, the data folder, space used and the metrics address. The app
requests the size of the data folder only when these details open.

The settings live in the `settings` table of the database. melodico never writes `melodico.toml`.
Values from the TOML file are read-only on the page. To change them, edit `melodico.toml` or set
the corresponding `MELODICO_*` environment variables, then restart melodico
([configuration.md](configuration.md)). The code is in
`crates/melodico-server/src/settings/`, `crates/melodico-server/src/info/` and `web/src/lib/settings/`.

## API

| Request | Who | What it does |
| --- | --- | --- |
| `GET /api/admin/settings` | Admins | Every setting, by section; the default of each one never set |
| `PUT /api/admin/settings` | Admins | Saves the sections in the body, then sends `settings.changed` |
| `GET /api/admin/connections` | Admins | Each service that needs a credential and the state of its connection, checked now ([Connections](#connections)) |
| `GET`, `PUT`, `DELETE /api/admin/ai/…` | Admins | The costs of the AI providers, their models and the model of each function ([AI](#ai)) |
| `POST /api/admin/restore` | Admins | Start a [restore](backup.md#restore) with `{"file":"melodico-20261218-0400.db"}`. Returns 202 with `job_id`, 422 for an invalid name, 404 for an unavailable backup or 409 while a restore or backup runs |
| `GET /api/server/info` | Everyone | What the sign-in page needs, the version included; once signed in the features on; for an admin, the server (below) |

A `PUT` saves each supplied section as a whole. The sections left out stay as they are. An unknown key,
a missing field or a value out of range is a 422 `invalid_request` whose message names the field, and
nothing is saved. After a successful save, every signed-in user receives `settings.changed` with
`{"sections": ["library", …]}`.

| Section | Field | Values | Default | Key in `settings` |
| --- | --- | --- | --- | --- |
| `library` | `scan_time` | `HH:MM`, 00:00 to 23:59 | `04:00` | `schedule.scan` |
| | `watch` | `true` or `false` | `true` | `scan.watch` |
| | `missing_days` | 0 to 3650 | 365 | `scan.missing_days` |
| `backup` | `time` | `HH:MM` | `03:30` | `schedule.backup` |
| | `keep` | 1 to 365 | 7 | `backup.keep` |
| `deezer` | `enabled` | `true` or `false` | `true` | `deezer.enabled` |
| `openlibrary` | `enabled` | `true` or `false` | `true` | `openlibrary.enabled` |
| `lyrics` | `mode`, `storage` | `off`, `on_demand` or `automatic` and `data`, `album` or `external` | `off`, `data` | `lyrics` |
| `radio` | `weekday`, `time` | `monday` … `sunday`, `HH:MM` | `sunday`, `05:00` | `schedule.radio` |
| `ai` | `user_text`, `user_images`, `server_text`, `server_images` | 0 to 100 000 calls a day | 50, 10, 500, 100 | `ai.limits` |

Before version 0.1.0-rc.17 the default of `missing_days` was 30. The page saves the **Library** section
whole, so an installation where an admin saved it before then, even for another field, keeps 30 until an
admin changes it.

When a change applies:

- the times: at the next check of the scheduler, within 30 seconds, without a restart
  ([architecture.md](architecture.md#jobs));
- `keep` at the next backup, `missing_days` at the next full scan, `deezer.enabled` at the next request
  to Deezer ([deezer.md](deezer.md));
- `openlibrary.enabled` at the next [Open Library](openlibrary.md) action,
- `watch` at the next start of melodico: the file watcher reads it once ([scan.md](scan.md)). The page
  shows what the watcher does now next to the switch.

`GET` reads each value with the code that uses it, so it shows what applies: a value written by hand
that is not valid shows as the default the server uses.

## AI

Under AI and services, **Artificial intelligence** explains who pays for API calls and how to cap
spending. **AI providers** lists each configured provider with its capabilities, switch and cost
confirmation. Keys stay on the server ([ai.md](ai.md#settings)). Turning a provider on requires
checking the confirmation and choosing **Turn on**. Cancel or Escape discards the confirmation.
Turning it off withdraws consent immediately and removes the provider from the menus. The server
keeps the assigned models for when the provider is turned on again.

**AI features** lets an admin pick an active provider and a model for each part of a generated cover.
The text model receives the playlist name, description and up to three main genres. The image
model receives the final prompt. Only OpenAI and Google Gemini appear in the image menu.
The playlist cover dialog uses `CoverCost` to show who pays and today's image usage.
An admin accepts provider costs and assigns models to functions through `/api/admin/ai`.
Only providers whose costs the admin has accepted are available for model selection.
The daily limits of the calls are the section `ai` of `/api/admin/settings`:
`user_text` (50), `user_images` (10), `server_text` (500) and `server_images` (100), from 0 to 100 000
([ai.md](ai.md#calls-and-limits)).

## The page

In Library management, Library and Backup each have a **Save settings** button. It saves only that section
and stays disabled while the request runs. If the browser finds an invalid value, it keeps your
edits, focuses the first invalid field and shows the allowed range. If the request fails, the form
returns to the values from the server.

- **Library** shows both folder paths and their state. **Scan now** starts a full scan. The card shows the
  current progress alongside the time and result of the last full scan, including the reason a scan
  stopped to protect a folder. A partial scan leaves that result in place, even after a restart. Set the
  nightly scan time, whether to watch for changes after restart and the number of days (0–3650)
  before deleting missing tracks. The current watcher state appears below the switch.
- **Backup** shows the last successful backup. Set the backup time and number of copies to keep (1–365).
  Run now starts a backup. Export data (JSON) creates an [export](export.md) and the download link
  appears when it finishes. **Restore** shows the newest [server backup](backup.md#restore) and
  the number of copies on disk. Confirm the snapshot time to start a restore. The page checks
  `restored_from` once the process identifier changes and refreshes the data when it matches the chosen file.
- **Folders** lists the configured library roots that the admin can access. File count, size and
  duration cover music only. Open a directory from the tree or table and use the breadcrumbs or
  Up to go back. On small screens the tree is hidden. Music folders support playback, queueing,
  rescanning and album metadata lookup. Audiobook folders include file sizes and modification
  dates, including for non-audio files. See the [folder API](library-api.md#folders).

Folder links start with `/settings/library/music/` or `/settings/library/audiobooks/` followed by
the relative path. Old `/folders/…` links redirect to Music, or to Audiobooks with
`?library=audiobooks`. Other users land on Preferences.

AI and services includes [AI](#ai) and the following controls:

- **[Song lyrics](lyrics.md)** sets when to look up missing lyrics and where to save new imports.
  External storage requires a configured `lyrics_dir`.
- **Monitoring** shows the local settings for Deezer and Open Library alongside the
  [connections](#connections) to Authentik and the AI providers. Checking the connections never
  contacts either metadata provider.
- **Metadata providers** saves each switch immediately and updates Monitoring. Deezer supplies
  music metadata and covers. [Open Library](openlibrary.md) supplies audiobook metadata and author
  photos. Both work without a key. melodico is independent of both services.

### When a scan stops to protect a folder

The warning for admins lists the number of missing tracks or audiobook files and the previous total.
Check the drive and mount first. If the folder cannot be read, the warning gives the number of items
that could not be checked. Restore access and choose **Scan now** to try again.

If you removed the files yourself, choose **I removed them** for that folder. The dialog shows the
affected count. **Cancel** has focus and Escape also closes the dialog. **Confirm and scan** starts
one full scan and approves the removal only for that folder and that scan. If another full scan has
already replaced the warning, review the new result before trying again.

Restore missing tracks and scan again within the [recovery period](scan.md#missing-tracks) shown in
the dialog to keep their data. With zero days, the scan can delete missing track records immediately.
The warning for audiobooks counts files. Books with no remaining files disappear from lists and can
return on a later scan without a time limit.

## Server information

`GET /api/server/info` gives everyone, the sign-in page included:

- `version`, which the sign-in page shows;
- `needs_setup` ([auth.md](auth.md#first-start));
- `oidc` (the provider, or null) and `transcoding` (ffmpeg and its encoders found at start);
- `secure_context` (`public_url` is `https://`) and `public_url`.

A signed-in user also gets, null before sign-in so that a stranger cannot tell which features are on:

- `features`: `audiobooks` (an audiobook directory is configured, independent of user access),
  `lyrics_auto` (look up lyrics on playback), `deezer` and `openlibrary` (the settings), `radio` (the catalog has stations), `ai` (a provider is
  configured and its costs are accepted), `ai_cover` (`cover_image` has such a provider).

An admin also gets `admin` (null for everyone else), including the optional `lyrics_dir`.

| Field | What it is |
| --- | --- |
| `music_dir`, `audiobooks_dir`, `data_dir` | `{"path", "state"}`, the state `readable`, `empty`, `not_found` or `unreadable`; null when not configured |
| `data_used` | The bytes of the files in `data_dir`: database, caches, backups, exports. Only with `?data_used=true`, else null: it walks every file of the caches, so the settings page asks for it and the app shell, which reads this endpoint on every page, does not |
| `watcher` | What the file watcher does now: `starting` (adding the watches), `running`, `waiting` (the folder is missing or empty, as when its disk is not mounted), `off` (the setting `scan.watch`) or `failed` (it could not watch the folder, or went past `fs.inotify.max_user_watches`: the log says why); null without `music_dir` |
| `ffmpeg_path`, `encoders` | ffmpeg of the configuration and the encoders the transcodes use, empty when transcoding is off |
| `metrics` | The address of the metrics, null when they are off |
| `oidc` | `issuer_url` and `client_id` from the configuration, even before discovery, or null without OIDC. The client secret stays on the server. |
| `backups` | The number of completed snapshots on disk (`count`) and `latest` with its `file` name and UTC time `at` (Unix seconds from the name), or null when none are available. Partial files and copies before migrations are excluded. |
| `boot_id` | Opaque process identifier. A reconnect to the same process leaves a pending restore in progress. |
| `restored_from` | The name of the snapshot applied when this process started, or null on an ordinary start or failed replacement |
| `restore_job` | With `?restore_job_id=<id>`, the matching restore's ID, state and error. Omitted for other jobs and unknown IDs. This lets a reconnecting page recover a failure even if it missed the completion event. |
| `last_backup`, `last_export` | When the last backup and the last export ended well, in seconds since 1970, or null |

## Connections

The server reads credentials from environment variables or files. They stay out of the web app
([configuration.md](configuration.md#secrets)).
`GET /api/admin/connections`, for admins only (401 without a session, 403 `forbidden` for other users), checks each service when
it is asked and answers a list:

```json
[
  {
    "name": "oidc",
    "variables": ["MELODICO_PUBLIC_URL", "MELODICO_OIDC__ISSUER_URL", "MELODICO_OIDC__CLIENT_ID", "MELODICO_OIDC__CLIENT_SECRET"],
    "optional_variables": [],
    "state": "error",
    "message": "cannot reach auth.example.org:443: …"
  }
]
```

- `variables`: the variables to set; `optional_variables`: those a setup may add, for Ollama the
  `TOKEN`, or `USERNAME` and `PASSWORD`, of a proxy in front of it.
- `state`: `not_configured` (the credential is not set), `ok` or `error`, with the reason in `message`
  (null otherwise). The answer never holds the value of a secret.
- `oidc`: `not_configured` without OIDC settings. Otherwise melodico reads the discovery document of
  `oidc.issuer_url` again: `ok` when Authentik answers and the application exists. The usual errors are
  `cannot reach <host>:<port>: …` and `application not found: … (HTTP 404)` when the slug of the issuer
  names no application. The client secret is not checked: a wrong one shows at the first sign-in
  ([deployment/authentik.md](deployment/authentik.md#when-it-does-not-work)).
- `openai`, `google`, `anthropic`, `xai`, `moonshot`, `ollama`: the AI providers, `not_configured`
  without their key (Ollama: its URL). Otherwise melodico lists the models of the provider, free and
  without data: `ok`, or `error` with the reason of the provider, such as `the API key is not valid or
  may not use this model`. The checks run at once.

When an admin opens Settings, melodico checks connections once and flags errors on the AI and services
tab. **Check again** repeats the check. Each card shows the result in words, the reason for an error
and the counts of required and optional variables. An active connection means the provider responded.
Permission to spend money is a separate switch under AI providers.

## Configuration guide

In Monitoring, open **How to configure** on an unconfigured service or **Guide** on a configured
one. The panel opens on that service. Use the arrow keys to switch services, or Escape to close
the panel and return to the original button.

Choose Docker Compose, Linux (systemd) or NixOS to see the environment file and restart command. Copy the example
into that file and replace the placeholders there. Variable names come from the server. Optional
proxy credentials for Ollama start commented out. For Authentik, register the redirect URI shown
in the guide. It uses `public_url` or, if absent, the address currently open in the browser.

On NixOS, run `sudo systemctl restart melodico` after editing the environment file so systemd
reads it again. Run `sudo nixos-rebuild switch` first only if you also changed the NixOS configuration.

After restarting, choose **Check again**. The report lists each required variable as set, set
(hidden) or missing, followed by the connection result when configured. It checks the public
address separately. The examples and the report never contain secret values.
