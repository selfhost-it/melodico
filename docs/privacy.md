# Privacy and external connections

melodico runs on your server and keeps your data there. It sends no telemetry and no analytics, and it
has no account of ours to sign in to. Some connections are automatic, including scheduled radio catalog updates and
discovery of a configured identity provider at startup. The web app loads its own assets from your
server (`Content-Security-Policy: default-src 'self'`), and
covers, artist pictures and radio logos come through the server.

## Every connection

This list covers every HTTP client in the code: `melodico_providers` (Deezer, LRCLIB, Open Library, radio-browser, AI),
`melodico_media` (radio streams and logos) and `melodico_server::oidc`. The weekly radio catalog update runs even when nobody
is listening.

| Service | When | What it sends |
| --- | --- | --- |
| Deezer, `api.deezer.com` and its image servers | A user with the permission to edit metadata searches Deezer for an album or an artist, compares an album, imports it, or looks for an artist picture. Nothing in the background; never when "Deezer" is off in the Settings | The words searched and the Deezer ids chosen. Answers and images stay in `data_dir/deezer`, so a second import asks only for what is missing |
| LRCLIB, `lrclib.net` | [Lyrics](lyrics.md) are local by default. An admin can allow searches on request or when the web player plays a track without local lyrics. No lookup during scans | Original title, artist, album if present, duration when available, server IP and melodico version. Requests can reveal what is playing. No audio or listener account is sent |
| Open Library, `openlibrary.org`, `covers.openlibrary.org` and image redirects to `archive.org` | A user with Audiobooks and permission to edit metadata searches, views result covers, compares, imports or refreshes book metadata and author photos while Open Library is enabled | Search words, ISBN, selected ids and User-Agent with the configured contact if set. Search results stay in memory. Catalog records and images are saved in `data_dir/openlibrary` |
| radio-browser, `*.api.radio-browser.info` | The catalog update: every week (setting `schedule.radio`, Sunday at 05:00 by default) and when an admin asks for it through "Aggiorna ora" on the Radio page (`POST /api/admin/radio/catalog`). The server names come from the DNS of `all.api.radio-browser.info` | A request for the list of stations |
| radio-browser, click count | A user starts a station of the catalog: one click on `/json/url/{uuid}`, at most once an hour for each user and station | The id of the station, from the address of the server. radio-browser ranks the stations by their clicks |
| Radio stations | A user plays a station: the server reads the stream and passes it on. Also when a user adds or tests a station or changes its stream URL | A request for the stream, from the address of the server: the station never sees the listener |
| Radio logos | Someone looks at a station whose logo is not in the cache yet; a failed logo is tried again after 24 hours | A request for the image, from the address of the server |
| AI providers: OpenAI, Google, Anthropic, xAI, Moonshot, or your Ollama | Only for the providers whose key (or URL) the operator set. A user with the AI permission asks for a generated playlist cover, after an admin accepted the costs of the provider | The image model receives the description the user submits and fixed style rules. If the user asks for a suggestion and a text model is configured, that model receives a draft using the playlist name, description and up to three main genres. The provider charges the call to whoever owns the key ([ai.md](ai.md)) |
| AI providers, list of models | An admin opens Settings or presses "Check again", or picks a provider in AI and services | A request for the list of models, with the key. Free, and no data of the library |
| OIDC identity provider (Authentik, for example) | Only with an `[oidc]` section. At start and until it answers: the discovery document and the keys. At each sign-in with the provider: the code exchange, and userinfo when the ID token lacks the email or the name. When an admin opens Settings or presses "Check again": the discovery document | The client id and secret and the code of the sign-in, as OIDC requires |

The browser of a user who signs in with OIDC also visits the identity provider: that is the sign-in itself.

## What stays on the server

- The library, the users, their plays, ratings, favorites, queues and playlists: in the database
  (`data_dir/melodico.db`) and in `data_dir`. Your music files are only read.
- The logs go to stderr (the journal with systemd), never elsewhere. They never hold a password, a key or
  the query of a request, where Subsonic apps send their credentials.
- Prometheus metrics are off by default; when on, they listen on a port of their own
  ([metrics.md](metrics.md)).
- Only an admin can export user data. The JSON file includes all users ([export.md](export.md)).

## Listening history

Choose Preferences from the user menu and find Listening history. Turning off listening stats on
Home freezes the week and rhythm. The server keeps recording plays for play counts, smart
playlists and Subsonic apps. Turning stats back on includes those plays.

Choose Clear history and confirm to remove your music plays, totals and last play times for
playlists from the live database. The sidebar returns to its default order, with the last edited
playlists first. Your playlists, favorites, ratings, radio history, audiobook progress and
existing backups stay intact.

## Checking this list

Every outgoing connection goes through `reqwest`, or through a plain TCP connection for Shoutcast v1
radio streams in `melodico_media::outbound`. To check the list against the code:

```sh
grep -rn 'reqwest::Client\|Outbound::new\|TcpStream::connect' crates/*/src
```

The clients are `deezer.rs`, `openlibrary.rs` and `radio_browser.rs` in `melodico-providers`, the AI clients in
`melodico-providers/src/ai/`, `outbound.rs` in `melodico-media` (radio streams and logos) and `oidc.rs` in
`melodico-server`. `healthcheck.rs` connects only to melodico itself, for the health check of a
container.
