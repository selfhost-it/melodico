# Configuration

melodico reads its startup settings once, at start: the defaults, then `melodico.toml`, then the
`MELODICO_*` environment variables. Each source overrides the one before it. melodico never writes the file.
[deploy/melodico.toml.example](../deploy/melodico.toml.example) includes all TOML keys, with only `data_dir` enabled.

## Where settings live

| Where | What | Changed by |
| --- | --- | --- |
| `melodico.toml` and `MELODICO_*` | What melodico needs before it starts: address, directories, proxies and networks, ffmpeg, OIDC, the first admin, the AI providers, the radio-browser servers and the Deezer and Open Library APIs, scheduled jobs on or off, metrics, logs (the keys below) | The operator, then a restart (with Docker Compose `docker compose up -d`, see below) |
| `MELODICO_*` only, usually from an environment file, or files (`*_file`) | Secrets: the master key, the OIDC client secret, the first admin's password, the keys of the AI providers ([Secrets](#secrets)) | The operator, then a restart (the same) |
| Settings page (saved in the database) | Library: scan time, file watcher (changes take effect after restart), days before missing tracks are removed (0 to 3650, default 365). Backups: time and copies kept. Deezer and Open Library on or off. [Lyrics](lyrics.md) retrieval and [destinations for metadata, artwork and lyrics](settings.md#data-storage). AI: costs accepted, models and limits. The state of each connection, read-only | An admin, while melodico runs |
| Administration pages (saved in the database) | Users, roles, permissions, Subsonic keys | An admin, or each user for their own keys |

Settings → AI and services shows the variables and a [configuration guide](settings.md#configuration-guide)
for Authentik and the AI providers. Startup settings shown on the Settings page are read-only. The day and time of the weekly
radio catalog update have no section on the page yet: an admin changes them with
`PUT /api/admin/settings` ([settings.md](settings.md)).

A restart rereads the variables only where the environment file is read again. With Docker Compose that
is `docker compose up -d`, which creates the container again; `docker compose restart` keeps the old
values. Then check that melodico runs. An invalid value or unknown key inside a section stops the
start, and the container goes
`Restarting` while `docker compose up -d` still says `Started`
([deployment/docker.md](deployment/docker.md#settings)).

## The file

melodico reads the file given by `--config FILE` or by `MELODICO_CONFIG`. Without either, it reads
`./melodico.toml` if that exists, and otherwise runs on defaults and environment variables alone. A file
given but missing is an error, and so is an unknown key.

## Environment variables

- Every key has a variable: `MELODICO_` and the key in upper case, with `__` between nested keys:
  `MELODICO_LISTEN`, `MELODICO_LOG__FORMAT`, `MELODICO_OIDC__CLIENT_ID`.
- Leave a variable empty to keep the value from the file or the default. This also applies to
  `MELODICO_CONFIG=`, which leaves the choice of file to `--config` or the default path.
- `MELODICO_LOG` is short for `MELODICO_LOG__LEVEL` and takes precedence if both are set.
- Values are read like TOML values: `3` is a number, `true` a boolean, and a list is written
  `["10.0.0.0/8", "fd00::/8"]`. Text made only of digits must be quoted to stay text:
  `MELODICO_OIDC__CLIENT_ID='"12345"'`. Secrets are the exception: they are read as text, as given.
- A `MELODICO_*` variable whose first part names no key, such as `MELODICO_PUBLICURL`, is ignored, so other
  tools can use the prefix. At start one warning in the log names all of them, never their values, and leaves
  out the empty ones; `melodico config check` prints the same warning on stderr. If a wrong setting stops
  melodico before the log starts, the warning is on stderr too, above the error: the missing key can be the
  one of a mistyped variable.
- An unknown key inside a section, such as `MELODICO_LOG__COLOUR`, is an error.
- The Docker image is configured with environment variables only.

## Memory

glibc's malloc raises its thresholds by itself each time a large block is freed (a decoded cover, a page of
the radio catalog, a password hash), and from then on keeps the freed memory in its per-thread arenas instead
of giving it back to the system. After a scan and some browsing, melodico could stay at several hundred MB
at rest for memory it no longer uses. Fixed thresholds stop that:

```sh
GLIBC_TUNABLES=glibc.malloc.mmap_threshold=1048576:glibc.malloc.trim_threshold=1048576
```

- The Docker image, the example systemd unit [deploy/melodico.service](../deploy/melodico.service) (also in
  the release archives) and the NixOS module set it already.
- Started by hand, set it on the command line:
  `GLIBC_TUNABLES=glibc.malloc.mmap_threshold=1048576:glibc.malloc.trim_threshold=1048576 melodico serve`.
- To change it or turn it off (an empty value), override it where you install:
  - Docker: `GLIBC_TUNABLES=...` in `melodico.env` or `environment:` of the Compose file;
  - systemd unit: `GLIBC_TUNABLES=...` in `/etc/melodico/melodico.env`, which `EnvironmentFile=` reads
    after `Environment=`;
  - NixOS: `systemd.services.melodico.environment.GLIBC_TUNABLES = "...";`.
- The cost: more `mmap` and `munmap` calls for blocks of 1 MiB and more, so the first scan of a library is
  somewhat slower.
- `ffmpeg` and `ffprobe`, started by melodico, inherit it.
- It applies only to builds linked with glibc, such as the Docker image, the release archives and the Nix
  package; other C libraries ignore it.

## Secrets

Each secret comes from its environment variable, or from a file named by its `*_file` key:

| Secret | Variable | File key |
| --- | --- | --- |
| Master key | `MELODICO_MASTER_KEY` | `master_key_file` |
| OIDC client secret | `MELODICO_OIDC__CLIENT_SECRET` | `oidc.client_secret_file` |
| First admin's password | `MELODICO_INITIAL_ADMIN__PASSWORD` | `initial_admin.password_file` |
| AI provider keys | `MELODICO_AI__OPENAI__API_KEY`, `…__GOOGLE__…`, `…__ANTHROPIC__…`, `…__XAI__…`, `…__MOONSHOT__…` | `ai.<provider>.api_key_file` |
| Ollama token or password | `MELODICO_AI__OLLAMA__TOKEN`, `MELODICO_AI__OLLAMA__PASSWORD` | `ai.ollama.token_file`, `ai.ollama.password_file` |

- The usual place is an environment file, one `KEY=value` per line, readable by its
  owner only ([deploy/melodico.env.example](../deploy/melodico.env.example)). melodico does not read it:
  whoever starts melodico does. Docker reads it with `env_file:`, systemd with `EnvironmentFile=`
  ([deploy/melodico.service](../deploy/melodico.service)), the NixOS module with
  `services.melodico.environmentFile` ([deployment/nixos.md](deployment/nixos.md)).
- Files fit sops-nix, systemd credentials and Docker secrets.
- A secret is never written in `melodico.toml`: on NixOS that file is in the Nix store, readable by every
  user. melodico refuses `master_key`, `oidc.client_secret`, `initial_admin.password` or an AI key in the file: the
  error names the variable and the file key to use, and never repeats the value.
- The variable and the file of the same secret together are an error that names both.
- A secret variable is read as text, as given, even when it looks like a number or a list. An empty one
  counts as not set.
- `melodico config check` prints `(hidden)` in place of a secret. The logs and the API never show one.
- The value of a variable can be read by whoever inspects the process or the container
  (`docker inspect`): use a file where that matters.

## Checks at start

- A missing required key, an invalid value or an unknown key stops melodico with exit code 1 and a message
  that names the key and the reason, for example
  `melodico: configuration: public_url: must have no path, for example https://musica.example.org`. For an
  unknown key it names the variable, or the file, and the keys of the section:
  `melodico: configuration: MELODICO_LOG__COLOUR (log.colour): unknown key; [log] has level and format`.
- `data_dir` is created if missing. If melodico cannot write there, it stops.
- If `music_dir` or `audiobooks_dir` cannot be read, melodico logs a warning and starts without it.
  The startup check uses the server process's effective permissions on each configured root.
  It creates no files in either library. A writable root does not guarantee that the server can
  save files in every album or audiobook folder, or that the volume has free space.
- `melodico config check` checks the values and prints the configuration in effect as TOML. It does not
  touch the directories, read secret files or check the master key and first admin password.
  The server checks these at startup and requires `public_url` if OIDC is configured.

## Keys

### `listen`

Address and port of the HTTP server. melodico speaks plain HTTP; HTTPS belongs to the reverse proxy.

- Type: address and port
- Default: `0.0.0.0:4747`
- Environment: `MELODICO_LISTEN`
- Example: `listen = "127.0.0.1:4747"`

### `public_url`

The address users reach melodico at: `http://` or `https://`, the host and an optional port. It has no path, query, fragment or user information, because melodico lives at the root of its domain. melodico uses it for the OIDC callback and password reset links. The Preferences tab in Settings shows this address as the server URL for Subsonic apps. If `GET /api/server/info` returns no `public_url`, the tab shows the browser's current origin. Without it, or with `http://`, melodico works over plain HTTP: cookies are not `Secure`, the log has a warning at start and the UI shows a banner (`secure_context` false in `GET /api/server/info`). Without it, sign-in over plain HTTP works only at a local address (an IP address, `localhost`, a name of one label or under `.localhost`, `.local`, `.lan`, `.home.arpa`, `.internal`): a public name over plain HTTP needs `public_url` ([architecture.md](architecture.md), CSRF).

- Type: URL
- Default: none
- Environment: `MELODICO_PUBLIC_URL`
- Example: `public_url = "https://musica.example.org"`

### `data_dir`

The database (`melodico.db`), caches, Deezer, Open Library and radio data, backups, exports and `secrets/`. Required. Docker uses `/data`, the NixOS module `/var/lib/melodico`.

At start melodico creates the folder and its layout (`secrets/`, `cache/images/`, `deezer/`, `openlibrary/`, `radio/`,
`playlists/covers/`, `backups/`, `exports/`) and stops if it cannot write there. What melodico creates is
open only to its user (umask 077): the database, the snapshots and the master key are 0600, and `secrets/`
is set to 0700 at every start. The first author portrait upload creates `audiobooks/authors/`. With less than 1 GiB free, the log has a warning.

- Type: path
- Default: none: required
- Environment: `MELODICO_DATA_DIR`
- Example: `data_dir = "/var/lib/melodico"`

### `music_dir`

Your music. The default **Database** destination requires only read access. To save companion
files beside albums, grant [write access](settings.md#library-folder-access) and choose
**Music folder** for the relevant categories in **Settings → Configuration → Data storage**.
Docker uses `/music`.

- Type: path
- Default: none
- Environment: `MELODICO_MUSIC_DIR`
- Example: `music_dir = "/srv/music"`

### `audiobooks_dir`

Your audiobooks. The default **Database** destination requires only read access. To use
**Audiobooks folder**, grant [write access](settings.md#library-folder-access) separately.
With Docker, mount them on `/audiobooks` and set this key
([deployment/docker.md](deployment/docker.md#your-changes)); without it melodico has no audiobook folder.

- Type: path
- Default: none
- Environment: `MELODICO_AUDIOBOOKS_DIR`
- Example: `audiobooks_dir = "/srv/audiobooks"`

### `lyrics_dir`

A read-only source for lyrics saved by earlier versions. Use the absolute path to
an existing directory without symlinks, separate from the music, audiobook and data folders.
In Docker, mount it read-only. If the folder is missing or unsafe, the server logs a warning
and starts without it. An upgrade changes the former external destination to **Database**
and keeps your lookup mode and existing files. With the folder mounted, choose **Scan now**
in **Settings → Library management** to [recover the lyrics](lyrics.md#save-results).

- Type: absolute path
- Default: none
- Environment: `MELODICO_LYRICS_DIR`
- Example: `lyrics_dir = "/srv/lyrics"`

### `trusted_proxies`

Networks of the reverse proxies whose `X-Forwarded-For` header melodico believes. From any other peer it is ignored. List only proxies: a client inside one of these networks can claim any address. Write IPv4 networks in IPv4 form: a `::ffff:` network never matches.

- Type: list of networks (CIDR)
- Default: `["127.0.0.1/32", "::1/128"]`
- Environment: `MELODICO_TRUSTED_PROXIES`
- Example: `trusted_proxies = ["127.0.0.1/32", "172.18.0.0/16"]`

### `home_networks`

Clients in these networks count as "home", the others as "away": the list of connected devices shows it. An IPv4 address mapped in IPv6 counts as IPv4, so write IPv4 networks in IPv4 form. Add `100.64.0.0/10` for a Tailscale tailnet.

- Type: list of networks (CIDR)
- Default: `["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "fc00::/7"]`
- Environment: `MELODICO_HOME_NETWORKS`
- Example: `home_networks = ["192.168.1.0/24", "100.64.0.0/10"]`

### `master_key`

The master key that encrypts the stored secrets (the Subsonic keys of the apps): 32 bytes as base64 or hex. From the environment only; the same key as `master_key_file`, which has the details. A value that is not 32 bytes stops the start, and the error never shows it.

- Type: secret text
- Default: none
- Environment: `MELODICO_MASTER_KEY`
- Example: `MELODICO_MASTER_KEY=` and the output of `head -c 32 /dev/urandom | base64`, in the environment file

### `master_key_file`

File with the master key that encrypts the stored secrets (the Subsonic keys of the apps): 32 bytes, raw, base64 or hex. Text is always read as base64 or hex, so a 32-character password is not a key. A file that does not hold 32 bytes stops the start, and the error never shows its content. Without this key or `master_key`, melodico generates `data_dir/secrets/master.key` (base64, 0600) at first start and logs a warning to back it up. Include the key in your backups: each encrypted value records which key encrypted it (the first 8 hex digits of the key's SHA-256), and with another key melodico still starts but the stored keys must be entered again.

To make a private key file, run `(umask 077 && head -c 32 /dev/urandom | base64 > melodico-master-key)` in a directory without an existing key.

- Type: path
- Default: none
- Environment: `MELODICO_MASTER_KEY_FILE`
- Example: `master_key_file = "/run/secrets/melodico-master-key"`

### `ffmpeg_path`

The ffmpeg program for transcoding and track waveforms. A bare name is looked up in `PATH`. At start melodico checks that ffmpeg and ffprobe answer `-version` and that ffmpeg has the encoders `libmp3lame` and `libopus`; otherwise transcoding is off, the log has a warning with the reason and `GET /api/server/info` gives `transcoding` false ([streaming.md](streaming.md#transcoding)). Tracks play as originals when the user’s maximum quality allows it. A stream that needs transcoding to enforce that limit gets 503 `transcode_unavailable`.

- Type: path
- Default: `ffmpeg`
- Environment: `MELODICO_FFMPEG_PATH`
- Example: `ffmpeg_path = "/usr/bin/ffmpeg"`

The [music panel waveform](streaming.md#track-waveforms) also uses this executable.
Without ffmpeg or its `astats` filter, cached waveforms still appear. For other tracks the bars
stay low and seeking still works.
Waveforms use a separate queue and consume no transcode slots.

### `ffprobe_path`

The ffprobe program, used when scanning audiobooks and checking transcoding support. A bare name is looked up in `PATH`.

- Type: path
- Default: `ffprobe`
- Environment: `MELODICO_FFPROBE_PATH`
- Example: `ffprobe_path = "/usr/bin/ffprobe"`

### `transcode.max_concurrent`

Transcodes running at once. A request beyond it waits up to 2 seconds for a slot, then gets 503 `transcode_busy` with `Retry-After` ([streaming.md](streaming.md#processes)). The per-user limit is half the total rounded down, with a minimum of two slots, always subject to the server total.

- Type: whole number, 1 or more
- Default: the parallelism available to the process, falling back to 1
- Environment: `MELODICO_TRANSCODE__MAX_CONCURRENT`
- Example: `max_concurrent = 2` under `[transcode]`

### `images.cache_max_mib`

The ceiling of the image cache (`cache/images/` in `data_dir`), in MiB. Past it, the images used least
recently go: they are made again when asked for. See [images.md](images.md).

- Type: whole number
- Default: `2048` (2 GiB)
- Environment: `MELODICO_IMAGES__CACHE_MAX_MIB`
- Example: `cache_max_mib = 4096` under `[images]`

## Subsonic

The API of the apps ([subsonic.md](subsonic.md)).

### `subsonic.ignored_articles`

The articles that the indexes of artists (`getIndexes`, `getArtists`) skip at the start of a name,
separated by spaces: with `The`, "The Beatles" is under B. Case does not matter; the apps receive
the list as `ignoredArticles`.

- Type: text
- Default: `"The El La Los Las Le Les Il Lo Gli"`
- Environment: `MELODICO_SUBSONIC__IGNORED_ARTICLES`
- Example: `ignored_articles = "The Il La"` under `[subsonic]`

## OIDC

Login with an OIDC provider such as Authentik. Without OIDC settings in the file or environment, users log in with their
password only. With OIDC, `issuer_url`, `client_id`, the client secret (`client_secret` or
`client_secret_file`) and `public_url` are required: without them melodico does not start. Monitoring
shows whether melodico reaches the provider ([settings.md](settings.md#connections)). The redirect URI to register with the provider is
`{public_url}/api/auth/oidc/callback`. How sign-in works: [auth.md](auth.md), "Sign-in with OIDC"; how to
set up Authentik: [deployment/authentik.md](deployment/authentik.md).

### `oidc.issuer_url`

The issuer of the provider; melodico reads its discovery document.

- Type: URL
- Default: none
- Environment: `MELODICO_OIDC__ISSUER_URL`
- Example: `issuer_url = "https://auth.example.org/application/o/melodico/"` under `[oidc]`

### `oidc.client_id`

The client ID that the provider gave melodico.

- Type: text
- Default: none
- Environment: `MELODICO_OIDC__CLIENT_ID`
- Example: `client_id = "melodico"` under `[oidc]`

### `oidc.client_secret`

The client secret that the provider gave melodico. From the environment only.

- Type: secret text
- Default: none
- Environment: `MELODICO_OIDC__CLIENT_SECRET`
- Example: `MELODICO_OIDC__CLIENT_SECRET=` and the secret, in the environment file

### `oidc.client_secret_file`

File with the client secret, instead of `oidc.client_secret`.

- Type: path
- Default: none
- Environment: `MELODICO_OIDC__CLIENT_SECRET_FILE`
- Example: `client_secret_file = "/run/secrets/melodico-oidc-secret"` under `[oidc]`

### `oidc.display_name`

The provider name on the login button.

- Type: text
- Default: `Authentik`
- Environment: `MELODICO_OIDC__DISPLAY_NAME`
- Example: `display_name = "Casa"` under `[oidc]`

### `oidc.scopes`

The scopes melodico asks for.

- Type: list of text
- Default: `["openid", "profile", "email"]`
- Environment: `MELODICO_OIDC__SCOPES`
- Example: `scopes = ["openid", "profile", "email"]` under `[oidc]`

## First admin

The first admin, created at first start instead of the one-time setup code printed in the log
([auth.md](auth.md), "First start"). With an `[initial_admin]` section, the username and the password
(`password` or `password_file`) are required.

- At every start melodico reads the password. If no user has the username (in any case), it creates
  an admin with that password; if one has, it changes nothing and says so in the log, so a new
  password in the file does not replace the one in use.
- The password must have 10 to 128 characters and differ from the username even ignoring case. A final
  line break in the file is not part of it.
- A file that is missing or unreadable, or a password that breaks the rules, stops melodico with exit
  code 1 and an error that names the variable, or the key and the file, never the password, for example
  `initial_admin.password_file: /run/secrets/melodico-admin-password: cannot read it: No such file or
  directory (os error 2)`.
- With an `[initial_admin]` section there is no setup code, unless no admin can sign in after the
  start: for example when the username belongs to an existing user who is not an admin
  ([auth.md](auth.md), "First start").
- The file can come from sops-nix, from a systemd credential (`LoadCredential=`, then
  `MELODICO_INITIAL_ADMIN__PASSWORD_FILE=%d/admin-password`: systemd puts `$CREDENTIALS_DIRECTORY`
  in place of `%d`) or from a Docker secret (`/run/secrets/<name>`).

### `initial_admin.username`

The username of the first admin. It must contain at least one non-whitespace character.

- Type: text
- Default: none
- Environment: `MELODICO_INITIAL_ADMIN__USERNAME`
- Example: `username = "admin"` under `[initial_admin]`

### `initial_admin.password`

The password of the first admin. From the environment only.

- Type: secret text
- Default: none
- Environment: `MELODICO_INITIAL_ADMIN__PASSWORD`
- Example: `MELODICO_INITIAL_ADMIN__PASSWORD=` and the password, in the environment file

### `initial_admin.password_file`

File with the password of the first admin, instead of `initial_admin.password`.

- Type: path
- Default: none
- Environment: `MELODICO_INITIAL_ADMIN__PASSWORD_FILE`
- Example: `password_file = "/run/secrets/melodico-admin-password"` under `[initial_admin]`

## AI providers

The providers of the AI features ([ai.md](ai.md)):
one per kind, with fixed names. A provider is configured when its key is set; Ollama when its URL is.
The keys are secrets: from the environment or from a file, never in `melodico.toml`
([Secrets](#secrets)). Monitoring checks each configured provider by listing its models; then
an admin accepts its costs and picks the model of each feature in Settings → AI and services
([settings.md](settings.md#ai)). Changing a key takes a restart.

### `ai.openai.api_key`

The API key of OpenAI (text and images). From the environment only.

- Type: secret text
- Default: none
- Environment: `MELODICO_AI__OPENAI__API_KEY`
- Example: `MELODICO_AI__OPENAI__API_KEY=` and the key, in the environment file

### `ai.openai.api_key_file`

File with the API key of OpenAI, instead of `ai.openai.api_key`.

- Type: path
- Default: none
- Environment: `MELODICO_AI__OPENAI__API_KEY_FILE`
- Example: `api_key_file = "/run/secrets/melodico-openai-key"` under `[ai.openai]`

### `ai.google.api_key`

The API key of Google Gemini (text and images). From the environment only.

- Type: secret text
- Default: none
- Environment: `MELODICO_AI__GOOGLE__API_KEY`
- Example: `MELODICO_AI__GOOGLE__API_KEY=` and the key, in the environment file

### `ai.google.api_key_file`

File with the API key of Google Gemini, instead of `ai.google.api_key`.

- Type: path
- Default: none
- Environment: `MELODICO_AI__GOOGLE__API_KEY_FILE`
- Example: `api_key_file = "/run/secrets/melodico-google-key"` under `[ai.google]`

### `ai.anthropic.api_key`

The API key of Anthropic (text). From the environment only.

- Type: secret text
- Default: none
- Environment: `MELODICO_AI__ANTHROPIC__API_KEY`
- Example: `MELODICO_AI__ANTHROPIC__API_KEY=` and the key, in the environment file

### `ai.anthropic.api_key_file`

File with the API key of Anthropic, instead of `ai.anthropic.api_key`.

- Type: path
- Default: none
- Environment: `MELODICO_AI__ANTHROPIC__API_KEY_FILE`
- Example: `api_key_file = "/run/secrets/melodico-anthropic-key"` under `[ai.anthropic]`

### `ai.xai.api_key`

The API key of xAI (Grok) (text). From the environment only.

- Type: secret text
- Default: none
- Environment: `MELODICO_AI__XAI__API_KEY`
- Example: `MELODICO_AI__XAI__API_KEY=` and the key, in the environment file

### `ai.xai.api_key_file`

File with the API key of xAI (Grok), instead of `ai.xai.api_key`.

- Type: path
- Default: none
- Environment: `MELODICO_AI__XAI__API_KEY_FILE`
- Example: `api_key_file = "/run/secrets/melodico-xai-key"` under `[ai.xai]`

### `ai.moonshot.api_key`

The API key of Moonshot (Kimi) (text). From the environment only.

- Type: secret text
- Default: none
- Environment: `MELODICO_AI__MOONSHOT__API_KEY`
- Example: `MELODICO_AI__MOONSHOT__API_KEY=` and the key, in the environment file

### `ai.moonshot.api_key_file`

File with the API key of Moonshot (Kimi), instead of `ai.moonshot.api_key`.

- Type: path
- Default: none
- Environment: `MELODICO_AI__MOONSHOT__API_KEY_FILE`
- Example: `api_key_file = "/run/secrets/melodico-moonshot-key"` under `[ai.moonshot]`

### `ai.ollama.url`

The address of a self-hosted Ollama server (text). Ollama is configured when it is set; the other
`ai.ollama` keys need it.

- Type: URL
- Default: none
- Environment: `MELODICO_AI__OLLAMA__URL`
- Example: `url = "http://ollama:11434"` under `[ai.ollama]`

### `ai.ollama.token`

The token of a proxy in front of Ollama, sent as `Authorization: Bearer`. Optional; not together with
`ai.ollama.username`. From the environment only.

- Type: secret text
- Default: none
- Environment: `MELODICO_AI__OLLAMA__TOKEN`
- Example: `MELODICO_AI__OLLAMA__TOKEN=` and the token, in the environment file

### `ai.ollama.token_file`

File with the token of Ollama, instead of `ai.ollama.token`.

- Type: path
- Default: none
- Environment: `MELODICO_AI__OLLAMA__TOKEN_FILE`
- Example: `token_file = "/run/secrets/melodico-ollama-token"` under `[ai.ollama]`

### `ai.ollama.username`

The user of a proxy in front of Ollama that asks for HTTP basic authentication, with
`ai.ollama.password`. Optional.

- Type: text
- Default: none
- Environment: `MELODICO_AI__OLLAMA__USERNAME`
- Example: `username = "melodico"` under `[ai.ollama]`

### `ai.ollama.password`

The password of `ai.ollama.username`. From the environment only.

- Type: secret text
- Default: none
- Environment: `MELODICO_AI__OLLAMA__PASSWORD`
- Example: `MELODICO_AI__OLLAMA__PASSWORD=` and the password, in the environment file

### `ai.ollama.password_file`

File with the password of Ollama, instead of `ai.ollama.password`.

- Type: path
- Default: none
- Environment: `MELODICO_AI__OLLAMA__PASSWORD_FILE`
- Example: `password_file = "/run/secrets/melodico-ollama-password"` under `[ai.ollama]`

## radio-browser

### `radio_browser.servers`

The radio-browser servers to ask, in this order, in place of those that the DNS gives
([radio.md](radio.md)): the update of the catalog and the clicks on stations go there. For tests and
mirrors; the Playwright server (`web/tests/server.sh`) points it at a closed local port, so nothing
reaches radio-browser.

- Type: list of URLs
- Default: none, the servers of the DNS
- Environment: `MELODICO_RADIO_BROWSER__SERVERS`
- Example: `servers = ["https://de1.api.radio-browser.info/"]` under `[radio_browser]`

## Deezer

### `deezer.api_url`

The address of the Deezer API ([deezer.md](deezer.md)). For tests; the Playwright server points it at a
closed local port, so nothing reaches Deezer.

- Type: URL
- Default: `https://api.deezer.com/`
- Environment: `MELODICO_DEEZER__API_URL`
- Example: `api_url = "https://api.deezer.com/"` under `[deezer]`

## Open Library

### `openlibrary.api_url`

Base URL for [Open Library](openlibrary.md) metadata. Defaults to `https://openlibrary.org/`.
Use `MELODICO_OPENLIBRARY__API_URL` to point to a mirror or a test service.

### `openlibrary.covers_url`

Base URL for covers and author photos. Defaults to `https://covers.openlibrary.org/`.
Override with `MELODICO_OPENLIBRARY__COVERS_URL`.

### `openlibrary.contact`

Optional operator email address or HTTP(S) URL, also settable with `MELODICO_OPENLIBRARY__CONTACT`.
Use 3 to 254 printable ASCII characters without spaces. The server sends this contact in the User-Agent
on every request, including images and redirects. With a contact the limit is three requests per second.
Without one melodico sends the project URL and limits itself to one request per second.

## Jobs

### `jobs.scheduled`

Whether the scan, the backup and the update of the radio catalog start at the times of their schedules
([settings.md](settings.md)). With `false`, manual starts and file watching still work.
A user with the scan permission can start a scan. Backups and radio updates require an admin.
At startup the scan and the backup still catch up once when due ([scan.md](scan.md), [backup.md](backup.md)).
The server skips the backup catch-up when it has just restored a snapshot.
The Playwright server sets `false` to prevent scheduled runs during tests.

- Type: boolean
- Default: `true`
- Environment: `MELODICO_JOBS__SCHEDULED`
- Example: `scheduled = false` under `[jobs]`

## Metrics

### `metrics.enabled`

Serve Prometheus metrics on `metrics.listen`, apart from the main port. See
[metrics.md](metrics.md). The example configuration, Docker Compose file,
systemd unit and NixOS module leave the listener off unless explicitly enabled.
The browser cannot change this setting. A nonempty environment variable overrides
the matching TOML value at startup. An empty variable leaves the file in effect,
so set `MELODICO_METRICS__ENABLED=false` to override a file that enables it.

- Type: boolean
- Default: `false`
- Environment: `MELODICO_METRICS__ENABLED`
- Example: `enabled = true` under `[metrics]`

### `metrics.listen`

Address and port of the metrics. When enabled, a bind failure stops startup
with an error. Give every instance its own free metrics address. Disabling
the listener releases its port on shutdown.

- Type: address and port
- Default: `127.0.0.1:9747`
- Environment: `MELODICO_METRICS__LISTEN`
- Example: `listen = "127.0.0.1:9747"` under `[metrics]`

## Logs

Logs go to stderr.

### `log.level`

A level (`error`, `warn`, `info`, `debug`, `trace`) or a filter such as `info,melodico_server=debug`.

- Type: text
- Default: `info`
- Environment: `MELODICO_LOG` or `MELODICO_LOG__LEVEL`
- Example: `level = "debug"` under `[log]`

### `log.format`

`text`, or `json` for one JSON object per line.

- Type: `text` or `json`
- Default: `text`
- Environment: `MELODICO_LOG__FORMAT`
- Example: `format = "json"` under `[log]`
