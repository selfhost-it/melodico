# Server settings

Admins open Settings (`/settings`) from the account menu to view server information and change
the settings available in the web app. **Users** opens account management (`/users`).
**Sign in as another user** ends the current session on this device and opens the sign-in page.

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
| `GET /api/server/info` | Everyone | What the sign-in page needs, the version included; once signed in the features on; for an admin, the server (below) |

A `PUT` holds one or more sections, each whole; the sections left out stay as they are. An unknown key,
a missing field or a value out of range is a 422 `invalid_request` whose message names the field, and
nothing is saved. Then every signed-in user receives `settings.changed` with
`{"sections": ["library", …]}`.

| Section | Field | Values | Default | Key in `settings` |
| --- | --- | --- | --- | --- |
| `library` | `scan_time` | `HH:MM`, 00:00 to 23:59 | `04:00` | `schedule.scan` |
| | `watch` | `true` or `false` | `true` | `scan.watch` |
| | `missing_days` | 0 to 3650 | 30 | `scan.missing_days` |
| `backup` | `time` | `HH:MM` | `03:30` | `schedule.backup` |
| | `keep` | 1 to 365 | 7 | `backup.keep` |
| `deezer` | `enabled` | `true` or `false` | `true` | `deezer.enabled` |
| `radio` | `weekday`, `time` | `monday` … `sunday`, `HH:MM` | `sunday`, `05:00` | `schedule.radio` |
| `ai` | `user_text`, `user_images`, `server_text`, `server_images` | 0 to 100 000 calls a day | 50, 10, 500, 100 | `ai.limits` |

When a change applies:

- the times: at the next check of the scheduler, within 30 seconds, without a restart
  ([architecture.md](architecture.md#jobs));
- `keep` at the next backup, `missing_days` at the next scan, `deezer.enabled` at the next request to
  Deezer ([deezer.md](deezer.md));
- `watch` at the next start of melodico: the file watcher reads it once ([scan.md](scan.md)). The page
  shows what the watcher does now next to the switch.

`GET` reads each value with the code that uses it, so it shows what applies: a value written by hand
that is not valid shows as the default the server uses.

## AI

The keys of the AI providers live in the environment, never in the web app ([ai.md](ai.md#settings)):
the section "AI" has no field for a key, a URL or a type, and each provider has its row in Connections.
For each configured provider it has the tick "I costi sono a carico del titolare della chiave", with the
note of `AiCostNote` (`web/src/lib/ai`), which goes beside every AI button too. Then the provider and
model of each function, among the providers with their costs ticked, the daily limits and the note on
privacy: in 0.1.0 only what a generated cover needs goes to the providers, the name and description of
the playlist and up to 3 main genres to the text model, the prompt to the image model.
An admin accepts the costs of each configured provider and picks the provider and model of each function
with `/api/admin/ai`. The daily limits of the calls are the section `ai` of `/api/admin/settings`:
`user_text` (50), `user_images` (10), `server_text` (500) and `server_images` (100), from 0 to 100 000
([ai.md](ai.md#calls-and-limits)).

## The page

The page has these sections; the radio and the AI add theirs.

- **Libreria**: the music and audiobook folders with their state ("leggibile", "non trovata", "non
  leggibile"), read-only; "Scansiona ora"; the time of the nightly scan, the file watcher and the days
  before a missing track is deleted, saved with "Salva"; next to the switch of the watcher, what it does
  now ("attivo", "in avvio", "spento", or "spento" because it could not start).
- **Backup**: the time and the copies to keep, saved with "Salva"; the last backup; "Esegui ora" starts a
  backup and "Esporta i dati (JSON)" an export ([export.md](export.md)), which "Scarica l'ultima
  esportazione" downloads.
- **Server**: version, public address, HTTPS yes or no, ffmpeg and its encoders, the data folder and the
  space it uses, the metrics. Read-only.
- **Deezer**: the switch "Deezer attivo", saved at once, and the notice that melodico is not affiliated with
  Deezer.
- **Connessioni**: each service that needs a credential, and whether the connection works
  ([Connections](#connections)). No field takes a credential.

Other users who open `/settings` see that the page is for admins.

## Server information

`GET /api/server/info` gives everyone, the sign-in page included:

- `version`, which the sign-in page shows;
- `needs_setup` ([auth.md](auth.md#first-start));
- `oidc` (the provider, or null) and `transcoding` (ffmpeg and its encoders found at start);
- `secure_context` (`public_url` is `https://`) and `public_url`.

A signed-in user also gets, null before sign-in so that a stranger cannot tell which features are on:

- `features`: `deezer` (the setting), `radio` (the catalog has stations), `ai` (a provider is
  configured and its costs are accepted), `ai_cover` (`cover_image` has such a provider).

An admin also gets `admin` (null for everyone else):

| Field | What it is |
| --- | --- |
| `music_dir`, `audiobooks_dir`, `data_dir` | `{"path", "state"}`, the state `readable`, `not_found` or `unreadable`; null when not configured |
| `data_used` | The bytes of the files in `data_dir`: database, caches, backups, exports. Only with `?data_used=true`, else null: it walks every file of the caches, so the settings page asks for it and the app shell, which reads this endpoint on every page, does not |
| `watcher` | What the file watcher does now: `starting` (adding the watches), `running`, `off` (the setting `scan.watch`) or `failed` (it could not watch the folder, or went past `fs.inotify.max_user_watches`: the log says why); null without `music_dir` |
| `ffmpeg_path`, `encoders` | ffmpeg of the configuration and the encoders the transcodes use, empty when transcoding is off |
| `metrics` | The address of the metrics, null when they are off |
| `last_backup`, `last_export` | When the last backup and the last export ended well, in seconds since 1970, or null |

## Connections

Credentials live in the environment of the server, usually an environment file, never in the web app
([configuration.md](configuration.md#secrets)).
`GET /api/admin/connections`, for admins only (anyone else gets 403 `forbidden`), checks each service when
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

The section "Connessioni" of the page asks when it opens and with "Verifica di nuovo", never at intervals
or by itself at start. Each row (`ConnectionStatus`) shows the state with an icon and text: grey
"Da configurare" with the variables to set and the optional ones apart ("Facoltative, se un proxy le
chiede"), a green tick "Connessione riuscita", a red cross "Connessione
non riuscita" with the message.
