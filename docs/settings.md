# Settings

Settings opens on **Preferences** (`/settings` or `/settings/preferences`). Everyone can manage their
[account, preferences, sessions and app keys](auth.md#profile-and-preferences) here. The account menu's
Profile link and the old `/profile` address open this tab.

Admins see four more tabs in order.

- **Library management** (`/settings/library`), also opened by Settings in the account menu
- **Configuration** (`/settings/configuration`)
- **AI and services** (`/settings/services`)
- **Users** (`/settings/users`), also reached from the old `/users` address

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
| `GET /api/admin/library/access` | Admins | Preliminary root permissions, most recent explicit write check and access problems for each enabled library |
| `POST /api/admin/library/access/{library}` | Admins with access to that library | Explicit [write check](#library-folder-access) for `music` or `audiobooks` |
| `GET /api/admin/connections` | Admins | Each service that needs a credential and the state of its connection, checked now ([Connections](#connections)) |
| `GET`, `PUT`, `DELETE /api/admin/ai/…` | Admins | The costs of the AI providers, their models and the model of each function ([AI](#ai)) |
| `POST /api/admin/restore` | Admins | Start a [restore](backup.md#restore) with `{"file":"melodico-20261218-0400.db"}`. Returns 202 with `job_id`, 422 for an invalid name, 404 for an unavailable backup or 409 while a restore or backup runs |
| `GET /api/server/info` | Everyone | What the sign-in page needs, the version included; once signed in the features on; for an admin, the server (below) |

A `PUT` saves each supplied section as a whole except for `storage`, which only updates the named categories.
The sections left out stay as they are. An unknown key,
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
| `lyrics` | `mode` | `off`, `on_demand` or `automatic` | `automatic` on new servers | `lyrics.mode` |
| `storage.music` | `metadata`, `covers`, `lyrics`, `artist_metadata`, `artist_photos` | `data` or `album` | `data` for each category | `storage.music.<category>` |
| `storage.audiobooks` | `metadata`, `covers` | `data` or `album` | `data` for each category | `storage.audiobooks.<category>` |
| `radio` | `weekday`, `time` | `monday` … `sunday`, `HH:MM` | `sunday`, `05:00` | `schedule.radio` |
| `ai` | `user_text`, `user_images`, `server_text`, `server_images` | 0 to 100 000 calls a day | 50, 10, 500, 100 | `ai.limits` |

The `data` destination keeps new data in the server. The `album` destination selects the album
or audiobook folder, or the shared artist folder for artist profiles and photos. Changing a
destination leaves existing files in place. A later write can
fail even in a configured library, for example if a network share disappears. Changing the
setting itself does not test write access or transfer older files.

For example, to change only the destination for new lyrics, send
`{"storage":{"music":{"lyrics":"album"}}}`. To switch online lookup off, send
`{"lyrics":{"mode":"off"}}`. The requests can also be combined in one transaction. Each supplied
library must be configured and include at least one valid category. A request using the former
`lyrics.storage` field or the `external` destination fails with 422. On upgrade, existing
`external` choices become `data` and the lookup mode stays unchanged.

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

## Data storage

Administrators can open **Settings → Configuration → Data storage** (`/settings/configuration#storage`).
Each configured library they can access has a separate block. A temporarily unavailable library
keeps its settings. Each menu controls one category.

| Library | Category | What the folder choice saves |
| --- | --- | --- |
| Music | Metadata | Titles, artists, dates and genres in `melodico.json` |
| Music | Covers | Album artwork |
| Music | Lyrics | Timed `.lrc` or plain `.txt` files beside the track |
| Music | Artist profiles | One `artist.json` per main artist in `.melodico/artists/<uuid>/` |
| Music | Artist photos | One `artist.jpg` per main artist in `.melodico/artists/<uuid>/` |
| Audiobooks | Metadata | Titles, authors and chapters in `melodico.json` |
| Audiobooks | Covers | Book cover images |

**Database** keeps new edits on the server. Select **Music folder** or **Audiobooks folder**
to save [files alongside the media](collection/README.md). Audio files remain unchanged.
Each book has its own folder. The metadata choice includes the edition, ordered files and
chapters. The cover choice controls a separate `cover.jpg`. The two timestamps are
independent. Listening positions, bookmarks, completion and favorites stay on the server.

1. Choose a destination for each category. Choosing a folder immediately tests write access for
   that library. The old destination remains in effect until you save.
2. Select **Save settings** at the bottom of Data storage. This saves only the changes you made,
   across both libraries. If a category moving to a folder has local data, review the counts
   and extra disk space. Cancel or press Escape to keep editing.
3. Leave **New data only** selected to keep existing data in the database, or select
   **Export existing data too** and **Save and export**. To enable the second option on a
   read-only folder, cancel first, grant write access and choose **Check again**.
4. You can close the page during the export. Return to this section for progress and the last
   result. **Stop** keeps every completed copy. **Resume** continues, including after a restart
   or after clearing space on a full disk. **Show details** opens the problems in Library management.
5. Switching back to **Database** leaves existing files in place. melodico continues reading
   those files and keeps new edits on the server. No confirmation is needed when every change
   is in this direction.

Albums by the same main artist share a folder under `.melodico/artists` at the music root.
The two artist choices start on **Database** even on upgrades with Metadata or Covers set to
**Music folder**. melodico still reads older profiles and photos in individual albums.
To transfer existing profiles or photos, select **Music folder** for the artist categories
you want and for **Metadata**. Choose **Export existing data too**. Album metadata links
each album to the shared artist by a stable identifier.

Before copying, check for `artist.id` in each album’s `melodico.json`. Export skips destinations
that already use the folder and preserves existing documents. If an older document lacks the
identifier, confirm a new metadata save for that album with **Metadata** set to **Music folder**.
Verify the link, then copy the hidden `.melodico/artists` directory along with the albums and
their `melodico.json` files. Keep the same layout under the new music root. Scan the new library
to recover them.

To export older entries later, switch just that category back to **Database**,
save, then select the folder and save again. The estimate covers the categories
moving to a folder. Exporting works offline. [Looking up missing lyrics](lyrics.md#search-the-library)
uses a separate confirmation and sends metadata to LRCLIB.

A failed write leaves the edit in the database and preserves both the library file and your
folder choice. Read-only access is sufficient for a library using **Database** throughout.

**Saves to the folder** lists completed saves, waiting saves and conflicts. Choose **Check again**
after repairing access. Review what was saved and what still needs attention. A successful write
test alone cannot resolve a conflict or confirm a pending save. Checking Audiobooks probes
that root and its known failed subfolders, then retries only audiobook saves. Checking
Music leaves audiobook files, pending saves and the time of their last check unchanged.
Neither check discards unsaved choices in the other section.

In **Library management → Sync problems**, check the named folder and file for a shared
artist alert. Keep all versions, verify the artist identity and folder permissions, then
scan again. For an album or audiobook conflict, choose values from the database or
`melodico.json` for each differing field. You can select one whole column, then adjust individual
fields. **Apply and sync** saves the decisions to both copies. With Metadata set to Database,
**Apply to the catalog** leaves the file alone. Cancel keeps both versions.

If a known document disappears, its metadata stays in the catalog. Recreate it when Metadata
uses the folder, keep the metadata in the database, or restore the original audio tags.
Keeping it in the database leaves the global destinations unchanged. Your next explicit
metadata edit follows the configured destination again.

To read data from a collection, follow [Recover a collection](collection/guide.md#recover-a-collection).

## Transfer local files

Send the proposed storage patch to `POST /api/admin/library/transfer/preview`, for example
`{"music":{"metadata":"album"},"audiobooks":{"metadata":"album","covers":"album"}}`. Only newly enabled categories contribute
to the [file and space estimate](collection/guide.md#estimate-the-extra-space). Reading the
estimate never starts a job. The response has separate rows for music and audiobook
categories. The music rows `artist_metadata` and `artist_photos` count a shared file
only once across the artist’s albums. Administrators need access to each library they change. Only administrators
with access to the libraries of a transfer can view its totals or stop or resume it.
While it runs, losing access interrupts the job before the next copy from that library.

To copy existing data, send `"export_existing":true` alongside the `storage` patch in the
settings request. The server registers one job and commits the choices together. Omitting
the flag changes destinations for new saves only. The copy reads local data and preserves
files already present. A category switched back to Database drops out of the remaining work,
even if it is later enabled again.

`GET /api/admin/library/transfer` returns the last attempt and its file counters. Send
`{"action":"stop","job_id":15}` or `{"action":"resume","job_id":15}` to
`POST /api/admin/library/transfer` with the current attempt ID. A stale ID gets 409.
After a restart or full disk, resume continues at the last recorded position. Successful
copies stay in place. Check again and scheduled scans retry failed saves independently
of this queue. They never start a fresh export.

## Library folder access

Opening Settings checks permissions without writing. **Last write test** shows the last actual
test for each library, including the time, result and any failed step. Opening a menu, restoring
a saved choice or choosing **Database** does not start a test. **Check again** tests the root
and known problem folders in that library. It preserves unsaved choices.

Partial write access means the root is writable and at least one known subfolder has a problem.
The count covers albums or audiobooks with known errors. **Show details** opens **Library
management → Sync problems** (`/settings/library#sync-problems`). A successful root check alone
does not clear problems in subfolders.

**How to grant access** explains the steps for [Docker](deployment/docker.md#write-access),
[Linux with systemd](deployment/linux.md#write-access) and [NixOS](deployment/nixos.md#write-access).
The mount, service configuration and process permissions must all allow writes. After a file
permission change alone, choose **Check again**. Apply any mount or service changes first.

`GET /api/admin/library/access` returns one report per library available to the administrator.
It checks each configured root with the server process's effective permissions. It never writes
a test file or enumerates album and book folders. Each report separates the following results.

- `preliminary` identifies the root, time of the check in Unix seconds, access and optional reason.
  Access can be `unconfigured`, `unreachable`, `unreadable`, `read_only`, `appears_writable` or
  `inconclusive`. Checks run concurrently. A root that takes over three seconds gets an
  `inconclusive` result with reason `timed_out`. The other library still returns its own result.
  A volume may still run out of space or reject an actual write.
- `last_probe` is null until the first explicit test of that root since startup. It includes the
  time of that test, whether the root was writable, any failed stage and reason, and the number
  of additional folders checked. Reading the report preserves the previous test.
- `partial` indicates known access problems below a writable root. `affected_works` counts each
  album or audiobook once. `problems` lists their IDs, relative folders, reasons and the failed
  probe stage. A `remove` failure means cleanup failed. The stage is null for a save error.

Send `{"action":"select"}` to `POST /api/admin/library/access/{library}` when explicitly choosing a
folder destination. Send `{"action":"recheck"}` to test the root and revisit only known failures
in that library. The request accepts no folder paths. Each test writes a few bytes to an anonymous
temporary file that disappears when closed. On volumes without anonymous files, the test
uses a private temporary directory. If another account could replace that directory (for example
on a group-writable share with mode `0775`) or the volume cannot keep its contents private,
the test skips the write and reports `probe_unsupported` at stage `create`. The result is
inconclusive. In this case `writable: false` means the probe could not confirm write access.
The preliminary check may still report `appears_writable`.

An unconfigured library has no folder to test. No test changes storage preferences. A successful test demonstrates
access at that moment and makes no claim that pending changes have reached the collection.

## Sync problems

An administrator sees a dot next to their name when at least one alert needs attention.
In the collapsed sidebar the dot appears on the avatar. On a phone, open the navigation
drawer to see it. The account menu shows the count under **Server settings**. Select
that item to open **Library management → Sync problems**. The connection light still
shows whether the server is online. Opening the menu or reading the list does not run
a write test, copy data or dismiss an alert.

- **To check** lists outstanding issues in libraries you can administer. If the root
  folder is unavailable, the library has one row with the number of waiting saves.
  After repairing access, select **Check again**. A problem in one album leaves other
  albums free to sync.
- **Ignore** moves just that alert to **Ignored** for all administrators. The choice
  survives a restart. Checks and retries continue as usual. A new problem, a change to
  the problem or a recurrence after it cleared brings the alert back.
- **Ignored** still offers the actions needed to resolve each issue. Ignoring an alert
  never authorizes a file replacement or reuse of metadata from an earlier edition.
- **Resolved** shows when each issue cleared. After 30 days, the next full scan or
  refresh of that library's alerts removes the resolved entry. Open and ignored
  issues never expire. Data deliberately kept in the database does not appear here
  as a failed save.

For an invalid document, check the field and value type, correct the file, then choose
**Check again**. If the document uses a newer format, update the server to read it.
Keep that document intact. For a possible change of edition, compare the track and disc
counts and the duration before selecting **Reuse the saved data**. Cancel leaves the
decision open.

`GET /api/admin/library/issues?state=open&offset=0&limit=20` returns the page and the
counts for `open`, `ignored` and `resolved`. Use `limit=0` for counts alone. Each issue
has a server-issued ID. Send `ignore`, `refresh` or `edition` as the `action` in
`POST /api/admin/library/issues/{id}`. An outdated decision returns 409. Reload the
list and review the current problem before deciding again.

The [Deezer dialog](deezer.md#when-an-album-needs-a-decision) opens a filtered view of
**Sync problems**. `GET /api/admin/library/issues?album_id={id}` replaces the state filter
and scopes both the rows and the counts to that album's open and ignored decisions that
block metadata changes. It returns an empty list and zero counts without Music access.
Choose **All sync problems** to return to the full list.

## Recovering an album edit

The same steps apply to audiobook metadata. An administrator with Audiobooks access uses
`GET` and `POST /api/admin/library/audiobooks/{id}/comparison`. The field paths start
with `/audiobook/`, for example `/audiobook/year` and `/audiobook/narrators`. If you
choose the file value for a disputed field, the other local edits remain in place.
Resolve these issues in Library management, including when only Audiobooks is configured.

When folder storage is active, a failed publication leaves the local correction and its
original file digest in SQLite. An explicit recheck and a successful scheduled scan retry
pending changes. A scheduled scan does not run extra permission probes. Changing the
destination to Database retires the pending write and preserves the correction.

Administrators with Music access can request
`GET /api/admin/library/albums/{id}/comparison`. The response contains a revision, the
destination, the current issue and only the fields whose values disagree. Each field has
a JSON pointer and the two values. Closing the comparison sends no request.

Send the same revision to `POST /api/admin/library/albums/{id}/comparison` with the selected
action. For example, to keep the catalog year and use the genres from the document, supply
the two differing fields as follows.

```json
{
  "revision": "revision-from-the-comparison",
  "action": "fields",
  "fields": {"/album/year": "database", "/album/genres": "file"}
}
```

Use `database` or `file` as the action to apply a single choice to every difference. A 409
requires a fresh comparison or a retry. The catalog keeps the disputed values until the
decision succeeds. With Database selected the external document stays untouched.

For a missing document choose `recreate` (requires folder storage), `keep_database` or
`restore_tags`. The last option discards the metadata edits for this album. None of the
three actions changes embedded tags or deletes images or lyrics. A file that reappears
invalidates a pending decision.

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

In **Configuration**, **Library** and **Backup and restore** each have a **Save settings** button.
It saves only that section and stays disabled while the request runs. If the browser finds an
invalid value, it keeps your edits, focuses the first invalid field and shows the allowed range.
If the request fails, the form returns to the values from the server.

- **Library** shows both folder paths and their state. Set the nightly scan time, whether to watch
  for changes after restart and the number of days (0–3650) before deleting missing tracks.
  The current watcher state appears below the switch.
- **Backup and restore** shows the last successful backup. Set the backup time and number of copies to keep (1–365).
  Run now starts a backup. Export data (JSON) creates an [export](export.md) and the download link
  appears when it finishes. **Restore** shows the newest [server backup](backup.md#restore) and
  the number of copies on disk. Confirm the snapshot time to start a restore. The page checks
  `restored_from` once the process identifier changes and refreshes the data when it matches the chosen file.
- **[Data storage](#data-storage)** has its own save button. If a save fails, you can retry it
  without re-entering your choices.

**Library management** shows the state of your libraries.

- **Library health** shows progress alongside the time and result of the last full scan, including
  the reason a scan stopped to protect a folder. A partial scan leaves that result in place, even
  after a restart. **Scan now** starts a full scan.
- **[Missing lyrics](lyrics.md#search-the-library)** in Library health shows local counts for
  music. **Look up missing lyrics** checks the selection and shows the privacy notice and saved
  destination. Only **Start the search** sends requests to LRCLIB. Use **Stop** and **Resume**
  to control the job. A scan or export never starts the search. If LRCLIB is off, enable it
  under **AI and services → Song lyrics** first.
- **Sync problems** lists known [folder access problems](#library-folder-access) when present.
- **Folders** lists the configured library roots that the admin can access. File count, size and
  duration cover music only. Open a directory from the tree or table and use the breadcrumbs or
  Up to go back. On small screens the tree is hidden. Music folders support playback, queueing,
  rescanning and album metadata lookup. Audiobook folders include file sizes and modification
  dates, including for non-audio files. See the [folder API](library-api.md#folders).

Folder links start with `/settings/library/music/` or `/settings/library/audiobooks/` followed by
the relative path. Old `/folders/…` links redirect to Music, or to Audiobooks with
`?library=audiobooks`. Other users land on Preferences.

AI and services includes [AI](#ai) and the following controls:

- **[Song lyrics](lyrics.md)** sets when to look up missing lyrics. It shows the saved destination
  and links to **Configuration** to change it independently of lookup.
  New servers look up missing lyrics at playback. Upgrades preserve the existing behavior.
  A missing or invalid saved value keeps lookup off. A legacy `lyrics_dir` stays available for reading only.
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
