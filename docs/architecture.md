# Architecture

melodico is a lightweight, self-hosted music server written in Rust. A single binary (`melodico`) serves a
web app and two APIs: REST (`/api`) for the web app and Subsonic/OpenSubsonic (`/rest`) for third-party
apps (Substreamer, Symfonium, Feishin).
## Components

The Cargo workspace has five application crates and a tool for synthetic libraries.
`melodico-server` builds the final binary.

| Crate | Responsibility |
| --- | --- |
| `melodico-core` | Configuration, errors, database (SQLite, migrations), domain model, encryption of stored secrets, background jobs and events |
| `melodico-scanner` | Scanning of the music and audiobook folders, tag reading (lofty, symphonia), file identity |
| `melodico-media` | Streaming of original files, ffmpeg transcoding, image handling, radio stream proxy |
| `melodico-providers` | Clients for external services: Deezer, LRCLIB, Open Library, radio-browser, AI providers |
| `melodico-server` | The `melodico` binary: HTTP server (axum + tokio), REST API, Subsonic API, command line, embedded SPA |

`web/` holds the web app: Svelte 5 with SvelteKit in static SPA mode, TypeScript. It is built with pnpm and
embedded in the binary. There is no Node.js in production. Over HTTPS it installs as an app ([pwa.md](pwa.md)).

Other top-level directories: `tools/` (development scripts), `deploy/` (Docker and example
configuration), `nix/` (Nix package and NixOS module), `assets/`.

### The `melodico` binary

Subcommands: `serve` (default), `healthcheck`, `version`, `config check`, `openapi`. The server:

- mounts `/api` (REST), `/rest` (Subsonic), `/healthz` and a static fallback for the SPA;
- serves the embedded SPA (`crates/melodico-server/src/spa.rs`): its files under `/_app/immutable/` with
  `Cache-Control: public, max-age=31536000, immutable`, other files with `no-cache`, and `index.html`
  (`no-cache`) for every other path outside `/api`, `/rest`, `/healthz` and `/metrics`. A missing file under `/_app/`
  is a 404; a method other than `GET` and `HEAD` on a page is a 405;
- exposes `GET /api/openapi.json`; the typed TypeScript client of the SPA is generated from this schema;
- pushes real-time events to the SPA over SSE (`GET /api/events`);
- with `metrics.enabled`, serves Prometheus metrics on `metrics.listen`, an address of its own
  ([metrics.md](metrics.md));
- shuts down cleanly on SIGTERM/SIGINT.

Every route shares one middleware stack (`crates/melodico-server/src/layers.rs`):

- the client (`melodico_server::client`): its IP address on the trace span as `client_ip` and for the
  `ClientIp` extractor. From a peer in `trusted_proxies` it is the rightmost address of
  `X-Forwarded-For` that is not a trusted proxy; from any other peer that header is ignored. IPv4
  addresses mapped in IPv6 count as IPv4;
- an `x-request-id`, on the trace span of the request and on the response: the client's when it has 1 to
  64 characters of `[A-Za-z0-9._-]`, else a new UUID; the span logs the path, never the query, where
  Subsonic clients send credentials;
- the metrics: each request counted and timed by its route template, never by its path;
- gzip only for JSON, HTML, JavaScript and CSS, never for audio or images;
- a panic in a handler becomes a 500 response and the server goes on;
- request bodies up to 1 MiB and API requests up to 30 s; routes that need more (uploads, streams, waveforms and image generation) are
  added after those layers, in `melodico_server::router`, with limits of their own.

Errors of `/api` are JSON: `{ "error": { "code": "...", "message": "..." } }`. The UI keys on `code`, which
never changes; `message` is for people. Handlers return `ApiError`. An error response that is not JSON
(a router 404, the body limit, an extractor rejection) is rewritten in that shape, with the code of its
status: `not_found`, `method_not_allowed`, `timeout` (408, and 504 for an API request over 30 s),
`payload_too_large`, `unsupported_media_type`, `invalid_request` (422), `bad_request` (other 4xx),
`internal` (other 5xx). The text of a 5xx goes to the logs, not to the client. Handlers also choose
`unauthorized` (401), `forbidden` (403, a user who is not an admin), `cross_origin` (403, see HTTP
hardening), `job_running` (409, a job of that kind is running), `transcode_busy` (503 with
`Retry-After`, every transcode slot is taken) and `transcode_unavailable` (503, the user's maximum quality
needs a transcode and the server has no ffmpeg). `/rest` answers its errors in the
Subsonic format, XML or JSON, and its XML errors are not rewritten ([subsonic.md](subsonic.md)).

## Data flow

```
music_dir / audiobooks_dir          (read-only by default, optional collection files)
        |
        v
  melodico-scanner  --- tags, file fingerprint, folder rules --->  SQLite (melodico.db)
                                                                    |
   Deezer import (user action) ---- metadata, covers -------------->|
   Open Library import (user action) ---- books, covers, photos ---->|
                                                                    v
                                                      melodico-server: /api  and  /rest
                                                         |                       |
                                                         v                       v
                                                  Svelte SPA (browser)    Subsonic apps
                                                         |                       |
                                                         +---- melodico-media ------+
                                                          (original file or ffmpeg stream)
```

1. **Scan.** A scan is a background job: manual ("Scan now"), nightly (04:00 by default, configurable) or
   triggered by a file watcher on local disks. The scanner walks the folders, reads tags and computes a
   fingerprint for each file. Rules applied while building the library:
   - an album is a folder; disc subfolders (`CD1`, `Disc 2`, `Disco 1`...) merge into the parent folder;
   - an album has one main artist: `ALBUMARTIST`, else the most frequent main artist if it covers at least
     half of the tracks, else "Various Artists" ("Artisti vari"); guests never create another album;
   - genres are tags: the first is the main one; search, filters and rules consider all of them;
   - a matched move or rename preserves ratings, plays, playlists and Deezer data. Missing tracks
     are kept for 365 days by default, then eligible for cleanup on a full scan ([scan.md](scan.md)).
   - the scan guard warns the admin when the music folder is missing or empty, or more than 25% of
     known tracks would disappear. An admin can confirm a deliberate removal for one full scan of a readable folder.
2. **Database.** Values read from files are kept separate from values imported from Deezer, so
   "Undo Deezer import" ("Annulla importazione Deezer") can always undo an import.
3. **API.** REST and Subsonic read the same database and apply the same authorization (role,
   permissions, enabled libraries, maximum quality of the user).
4. **Playback.** A track is streamed in its original format or transcoded by ffmpeg, depending on the
   user's maximum quality and the format the client asks for. "320" means MP3 320; "128" means Opus 128
   (MP3 128 if the client does not support Opus). Seeking on transcoded streams uses an offset.
   Originals are sent with `Range` support ([streaming.md](streaming.md)). Users with the permission
   download the originals, an album as a ZIP written while it is sent
   ([streaming.md](streaming.md#downloads)). The music panel requests a [waveform](streaming.md#track-waveforms)
   calculated from the original audio. On a network interruption, the web player waits and retries
   from the saved position.
5. **Clients.** The SPA uses the typed REST client and SSE. Subsonic apps use `/rest` with per-device keys.

Scans, radio catalog updates, backups, restores, exports and searches for missing lyrics run
as observable, cancellable jobs. Only one job of each kind runs at a time.

### Jobs

Background work runs as jobs (`melodico_core::jobs`), registered by kind at start:

- one job of each kind runs at a time: starting another while one runs is refused with the id of the
  running one;
- each job is a row of `jobs`: its state (`running`, then `done`, `failed` or `cancelled`), its
  progress (percent, message, counters; saved at most 4 times a second, the latest always), who started it
  (`user:<id>`, `schedule` or `watcher`), its parameters if any (`Jobs::start_with`, kept in memory
  only, such as the folders of a partial scan) and its error;
- cancelling a job cancels its `CancellationToken`: the work stops where it next checks it;
- a panic of the work, even while it starts, fails the job instead of leaving it running;
- every signed-in user receives the progress message and the error of a job (`job.progress`,
  `job.finished`): the work writes them for people, with no paths or secrets;
- the jobs start once the server listens; at shutdown, after the requests, the running jobs are stopped
  and get 1 second to end: they end `failed` with "interrupted by a restart", like any still running
  at the next start;
- at start, jobs that a stop of the server left `queued` or `running` become `failed` with the error
  "interrupted by a restart".

A confirmed [search for missing lyrics](lyrics.md#search-the-library) starts a `lyrics_batch`
job. Before contacting LRCLIB the worker persists the approved track IDs and recording
signatures in SQLite. It checkpoints each outcome in the same transaction as the result.
A new user-triggered job can resume the remaining work, honoring any provider delay. The
worker shares the player's lookup lock and rate limit. General events carry aggregate counts
and generic errors only. There is no schedule or automatic restart for this job.

Some jobs run on a schedule (`melodico_core::jobs::schedule`), in the server's local time (the `TZ`
variable):

| Job | Default | Setting |
| --- | --- | --- |
| Scan | Every day at 04:00 | `schedule.scan` |
| Backup | Every day at 03:30 | `schedule.backup` |
| Radio catalog | Every Sunday at 05:00 | `schedule.radio` |

- a setting holds `{"time": "04:00"}` (every day) or `{"weekday": "sunday", "time": "05:00"}` (every
  week); an invalid one is logged and the default applies;
- the settings are read again at every check, every 30 seconds, so a new time applies without a restart;
- a job runs once at the first check after its time, even when several of its times went by (the server
  was suspended); a job already running is not started again;
- at start, a backup runs if none ever ended well, or if the last one that did is older than 24 hours
  and a time of its schedule went by since (the server was off then); a full scan runs if none ever
  ended well, or if the last one that did is older than 24 hours, whatever its schedule (the partial
  scans of the file watcher do not count); the radio catalog waits for its next time;
- a clock that steps back up to an hour runs no job twice; one that steps back further was wrong, and
  the schedules go on from the new time (with a warning); on a daylight saving change, a time that does not exist
  runs an hour later, and a time that comes twice runs once.

### Events

`GET /api/events` sends the SPA what changes, as Server-Sent Events (`melodico_core::events`, then the
server's `events` module):

| Event | Data | Who receives it |
| --- | --- | --- |
| `job.progress` | `id`, `kind`, `percent`, `message`, `counters`; at most 4 a second per job | Everyone |
| `job.finished` | `id`, `kind`, `state`, `error` | Everyone |
| `library.changed` | What changed, including `{"audiobook_authors": [id]}` for author edits | Everyone |
| `settings.changed` | `sections`: the sections of the settings saved ([settings.md](settings.md)) | Everyone |
| `playlist.changed` | `id` of the playlist ([playlists.md](playlists.md)) | Its owner; everyone while it is shared |
| `nowplaying.changed` | `entries`: who plays what now, each with `user_id`, `track_id`, `state` (`playing`, `paused`), `position_ms`, `client`, `updated_at` ([library-api.md](library-api.md#now-playing)) | Admins |
| `library.unmounted` | A scan stopped: `reason` (`missing`, `empty`, `too_many_missing`), `missing`, `known` ([scan.md](scan.md)) | Admins |
| `library.mounted` | `{}`: a scan of the whole music folder ended well, so the warning of `library.unmounted` is over | Admins |
| `audiobooks.unmounted` | An audiobook scan stopped with the same reason and counts as the music guard ([scan.md](scan.md)) | Admins |
| `radio.title` | The title on air | The listeners of that station |
| `userdata.changed` | A change to the user's data carries `kind`, `id` and either `rating` or `favorite` (both include `kind` = `audiobook`), or `disabled` for tracks ([library-api.md](library-api.md)) | That user |
| `rights.changed` | `{}`: an admin changed the role, permissions, libraries or maximum quality of the user; the SPA reloads all its data | That user, on each open stream |

- the stream needs a signed-in user (401 `unauthorized` without one);
- a comment line opens the stream, so browsers that wait for the first bytes (Firefox) see it open at
  once, and one every 25 seconds keeps proxies from closing a quiet stream;
- events go through one broadcast channel of 256, and no client waits for another: a client that falls
  further behind has lost events, so its stream ends; the data of an event is serialized once for all
  clients;
- the SPA reloads its data when it connects again, so the events it missed do not matter;
- the response carries `X-Accel-Buffering: no`, so nginx does not hold events back;
- the stream ends when the shutdown starts, so open streams do not hold it up.

## Storage

The [portable collection format](collection/README.md) defines the optional files that can
travel with an album or audiobook. SQLite supplies the query index, private data and local
corrections. The following table describes the default installation.

Three kinds of storage, each with one purpose.

| Where | What | Who writes |
| --- | --- | --- |
| `melodico.toml` | Startup settings: `listen`, `public_url`, directories, `trusted_proxies`, `home_networks`, `master_key_file`, ffmpeg paths, `transcode.*`, `images.*`, `subsonic.*`, `jobs.*`, provider settings, `oidc.*`, `initial_admin.*`, `metrics.*`, `log.*`. Never a secret | The operator only. melodico never rewrites it (NixOS mounts it read-only) |
| `MELODICO_*` env vars | Override any key of the TOML (nesting with `__`), and give the secrets, usually from an environment file | The operator |
| SQLite (`{data_dir}/melodico.db`) | Library, users, sessions, per-user data, playlists, jobs, and the settings editable from the UI (`settings` table, [settings.md](settings.md)) | melodico |
| Files in `data_dir` | Deezer and Open Library data, radio catalog, image cache ([images.md](images.md)), playlist covers, author portraits, backups, exports, `secrets/` | melodico |
| `music_dir`, `audiobooks_dir` | Your files | Read-only by default. [Collection files](collection/README.md) require opt-in. Replacing a [lyrics file](lyrics.md#review-a-replacement) also requires administrator confirmation |
| `lyrics_dir` | Legacy separate lyrics folder | Read-only |

Precedence of startup settings: defaults, then `melodico.toml`, then `MELODICO_*` (every key:
[configuration.md](configuration.md)). Secrets (OIDC client secret, initial admin password, master key, AI
provider keys) come from `MELODICO_*` variables or from files (`*_file`), never from `melodico.toml`.
Docker reads the environment file with `env_file:`,
systemd with `EnvironmentFile=`, the NixOS module with `environmentFile`.

Layout of `data_dir` (Docker: `/data`; `/music` and `/audiobooks` are mounted read-only):

```
melodico.db   secrets/ (0700)   cache/images/   deezer/   openlibrary/   radio/
playlists/covers/   audiobooks/authors/   backups/   exports/
```

SQLite is accessed through sqlx with WAL, `synchronous=NORMAL`, foreign keys on, one writer connection and a
pool of read-only connections. Full-text search uses FTS5 with the trigram tokenizer ([search.md](search.md)). Migrations run at
startup; before migrating an existing database melodico saves a snapshot in `backups/`, and a database newer
than the binary stops the startup with a clear message. Details: [database.md](database.md).

Backups: a consistent snapshot of the database every night (the last 7 are kept) and a JSON export of user
data on request. The export contains no secrets. The master key file must be included in your own backups.
Snapshots and restore: [backup.md](backup.md); format of the export: [export.md](export.md).

## Security model

melodico must be safe when exposed to the Internet, even if a deployment is only reachable from a
tailnet.

- **Passwords.** Argon2id (OWASP parameters, stored in the PHC string; length 10 to 128). The same error and
  timing are returned for an unknown user and a wrong password.
- **Sessions.** 32 random bytes in the `melodico_session` cookie; only the hash is stored. "Remember this
  device" gives a sliding 90-day expiry; otherwise the session ends with the browser or after 24 hours of
  inactivity. Sessions are listed per device and can be revoked. Details: [auth.md](auth.md).
- **Brute-force limits.** Per username (progressive delay) and per IP (429 with `Retry-After`), for web
  login, setup, links to a new password and Subsonic authentication.
- **First start.** The first admin is created with a one-time setup code printed in the log, or preset from a
  file (`initial_admin.*`).
- **OIDC (Authentik).** Authorization code flow with PKCE, state and nonce. No account is created at
  login: the first login with a verified email links the one account that an admin created with that
  email; the role is set in melodico only.
  There is no built-in 2FA: use Authentik for that. Details: [auth.md](auth.md), "Sign-in with OIDC".
- **Roles and permissions.** Admin, User and Listen-only roles. Only admins with access to the library
  may edit catalog metadata. Each user has five permissions with optional overrides (download originals,
  share playlists, start scans, app access, use AI features), enabled libraries (Music, Audiobooks, Radio)
  and maximum streaming quality. Changes apply on the next request. Details:
  [permissions.md](permissions.md).
- **Subsonic keys.** Subsonic apps never receive the account password. Each user creates one key per device
  (shown once, revocable). The key works as `apiKey` or, for older apps, as a password (`u`+`t`+`s` or
  `u`+`p`). Because of that it is stored encrypted, not hashed, with an HMAC-SHA256 lookup value. The
  account password is never accepted on `/rest`.
- **Secrets at rest.** Subsonic keys are encrypted with AES-256-GCM using a master key: generated at first
  start in `data_dir/secrets/master.key`, given in `MELODICO_MASTER_KEY` or read from `master_key_file`
  (sops on NixOS, Docker secret). An unreadable explicit file or invalid master key stops startup.
  A different valid master key lets melodico start, but the affected app keys must be replaced.
  Music and listening data are unaffected. AI provider keys come from the server's environment or files.
  Server credentials stay out of the browser.
- **Trusted proxies.** The client IP comes from `X-Forwarded-For` only when the peer is in
  `trusted_proxies` (default: loopback). melodico reads neither `X-Forwarded-Proto` nor
  `X-Forwarded-Host`: `public_url` gives the scheme and host. `home_networks` labels IPs as "home
  network" or "away" (for example `100.64.0.0/10` for a tailnet).
- **HTTP hardening.** The main server's CSP defaults to the same origin. It also permits inline styles,
  `data:` and `blob:` images and `blob:` media. It blocks plugins and prevents other pages from framing
  the app. Other headers include `X-Content-Type-Options: nosniff`, `Referrer-Policy:
  same-origin`, a `Permissions-Policy` that turns off camera, microphone, location, sensors, payment and
  USB, and `Cross-Origin-Opener-Policy: same-origin` (`crates/melodico-server/src/security.rs`). The CSP of
  `index.html` adds `script-src 'self'` with the SHA-256 of its inline start script, which the server
  computes from the embedded page: SvelteKit's `csp` in `hash` mode writes the same hash in a meta tag,
  so no script runs with `unsafe-inline`. CSRF:
  unsafe methods on `/api` require `Sec-Fetch-Site: same-origin` or an `Origin` equal to `public_url`;
  others get 403 `cross_origin`. Without `public_url` an `Origin` with the `Host` of the request
  counts too, when that `Host` is a local name: an IP address, `localhost`, a name of one label, or a
  name under `.local`, `.lan`, `.home.arpa`, `.internal` or `.localhost`. Browsers send
  `Sec-Fetch-Site` only to HTTPS and `localhost`, so over plain HTTP on the home network
  (`http://<server>:4747`) only `Origin` tells; a public name cannot pass this way, so DNS rebinding
  cannot use it. A public name over plain HTTP needs `MELODICO_PUBLIC_URL`. `/rest` is excluded because it does not use cookies.
- **SSRF protection.** Every outgoing radio connection (streams, playlists, logos) resolves the name and
  rejects loopback, private, link-local, CGNAT, ULA, multicast, unspecified and IPv4-mapped addresses,
  connects to the verified IP (against DNS rebinding) and repeats the checks on every redirect. Only
  stations created by an admin may use local-network addresses ([radio.md](radio.md#ssrf-protection)).
- **HTTPS.** melodico speaks plain HTTP and lives at the root of its domain. TLS is done by the reverse proxy
  (for example Caddy with Let's Encrypt). With an `https://` `public_url` cookies are `Secure`; with
  `http://` or none melodico still works, logs a warning and the UI shows a banner: `GET /api/server/info`,
  open to everyone, gives `secure_context`.
- **Code.** `unsafe` Rust is forbidden in the workspace; dependency licenses are checked with `cargo deny`.

## External services

Library enrichment requires a user action. Scheduled radio catalog updates and OIDC discovery at startup can contact external services automatically. There is no telemetry and no analytics.
[privacy.md](privacy.md) lists every connection and when it happens.

| Service | When | Notes |
| --- | --- | --- |
| LRCLIB | Web playback on new servers. Admins can switch [lyrics](lyrics.md) to manual lookup or turn it off. A batch requires separate confirmation | Original tags and duration for missing lyrics or a new preview requested by an administrator. A preview enters SQLite only after confirmation |
| Deezer (public API) | An admin with Music access searches or imports metadata for an album | Rate limit respected; data and images stored locally; the UI states that melodico is not affiliated with Deezer ([deezer.md](deezer.md)) |
| Open Library | An admin with Audiobooks access searches, views results, compares or imports book metadata | [Open Library](openlibrary.md) metadata and artwork are kept locally |
| radio-browser | Weekly catalog update or the "Update now" button | Catalog stored locally; never refreshed on page open ([radio.md](radio.md)) |
| Radio streams | A user plays a station | All streams go through the server: stations do not see the listener's IP; ICY metadata gives "now on air"; no HLS in the MVP |
| AI providers | A user with the AI permission uses an AI feature | The optional text model receives a draft using the playlist name, description and genres. The image model receives the final prompt with fixed instructions. |

AI text providers: OpenAI-compatible (OpenAI, xAI Grok, Moonshot Kimi, Ollama, Google Gemini through its
compatible endpoint) and native Anthropic. Image providers: OpenAI and Google only. Keys are server-level, in
the server's environment or files, one per provider. The admin confirms the costs when turning on each
provider. Settings checks each configured connection when an admin opens it or presses "Check
again": the OIDC discovery document, the list of models of an AI provider (no library data sent). Daily limits per user and per
feature (defaults 50 for text, 10 for images) plus a server-wide daily cap; a reached limit blocks the call
before the provider is contacted. The clients, their structured output and their errors:
[ai.md](ai.md).

## Tests

- No test calls a real external service. Deezer, LRCLIB, Open Library, radio-browser and AI providers are tested against fake
  servers (for example wiremock) and recorded fixtures. A few public API responses (no key) were recorded
  once by hand and are stored under `tests/fixtures/`. OIDC is tested against a fake provider. No test
  calls a real AI provider.
- Test music is synthetic only. `tools/synthlib` generates short tones with ffmpeg in every supported format
  and writes tags from a catalog of scenarios. Profiles include `edge` (corner cases, a few seconds) and
  libraries of 100k tracks for performance tests.
- API tests use the harness in `crates/melodico-server/tests/common`: `TestApp::start()` runs the app on a
  random port with a temporary data directory and a reqwest client that keeps cookies; `stop()` shuts it
  down as SIGTERM does and removes its files. Tests using the harness declare `mod common;`.
  For same-origin requests, `common::http::send` takes the app, client, method, path and optional JSON
  body. It returns the raw response. `send_json` returns the status and parsed JSON, with `(204, null)`
  for no content. Malformed JSON fails the test. Use `same_origin` to build a binary upload and use the
  client directly when testing origin headers.
- The REST and Subsonic stream tests include `tests/common/marker.rs` directly. Both seek to a
  one-second tone at 60 s in a synthetic 540 s FLAC. The helper samples at least 100,000 bytes of MP3
  and checks with ffprobe that silence starts at 1 s (±0.5 s). Each test checks its own protocol.
- Rust: `cargo fmt --check`, `cargo clippy -- -D warnings`, tests, `cargo deny`,
  `cargo sqlx prepare --check`. Web: lint, `svelte-check`, Vitest, Playwright with axe on Chromium, Firefox
  and WebKit.
- Tests use synthetic music only, never real data.
