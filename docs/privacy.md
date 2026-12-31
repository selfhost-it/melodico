# Privacy and external connections

melodico runs on your server and keeps your data there. It sends no telemetry and no analytics, and it
has no account of ours to sign in to. On new servers, playing a track in the web app can send its
metadata to LRCLIB to find missing lyrics. To prevent this, set **LRCLIB** to **Off** in
**Settings → AI and services → Song lyrics** before listening. Other automatic connections include
scheduled radio catalog updates and discovery of a configured identity provider at startup.

The web app loads its own assets from your server (`Content-Security-Policy: default-src 'self'`).
Covers, artist pictures and radio logos come through the server.

## Playback diagnostics

All listeners can start a [local session](streaming.md#run-a-local-session) from the
account menu. This optional tool adds no network requests. Technical totals stay in
memory for this tab, independently of server metrics. A download happens only when
you select **Download report**. Review the JSON before sharing it yourself. Even
without names, titles, addresses, identifiers, positions or event history, the
totals can reveal which kinds of audio were active and for how long.
Discarding a report clears the copy in the tab. Files you downloaded remain on your device.

## Sharing a collection folder

A [portable album or book](collection/README.md) can reveal titles, artist names, relative
filenames, file fingerprints, provider identifiers, corrections and attached artwork or lyrics
to anyone who receives it. Inspect the folder before sharing it. Portable documents exclude
absolute paths, machine and account identifiers, network addresses, credentials, settings,
listening history and inventories of other folders. Free text and filenames can still contain
personal information you put there. Local lyric files can include full text and timestamps.
The album document can also reveal their source, digest, update time and original recording
duration or identify instrumental tracks. Check the [lyrics destinations](lyrics.md#save-results)
before sharing the music folder.

Reading, validating and exporting these documents use local data. The server bundles the
schemas and never resolves remote references supplied in a file. Separate provider lookups,
including automatic lyric searches during playback, follow the settings below.

## Every connection

This list covers every HTTP client in the code: `melodico_providers` (Deezer, LRCLIB, Open Library, radio-browser, AI),
`melodico_media` (radio streams and logos) and `melodico_server::oidc`. The weekly radio catalog update runs even when nobody
is listening.

| Service | When | What it sends |
| --- | --- | --- |
| Deezer, `api.deezer.com` and its image servers | An admin with Music access searches Deezer for an album or an artist, compares an album, imports it, or looks for an artist picture. Nothing in the background; never when "Deezer" is off in the Settings | The words searched and the Deezer ids chosen. The server reuses answers and images in `data_dir/deezer`. With folder storage, selected covers and artist pictures also go into the album folders |
| LRCLIB, `lrclib.net` | New servers look up missing [lyrics](lyrics.md) when web playback starts, even with the tab closed. Admins can choose **On request** or **Off** before listening. Upgrades preserve the previous behavior. When enabled, an administrator can also request a fresh preview, even if they later cancel. A library-wide search requires a music administrator to confirm the checked track count and disclosure. The summary, scans, exports, restores, opening the lyrics tab and OpenSubsonic reads stay offline for lyrics | Original title, artist, album if present, duration when available, server IP and melodico version. Requests can reveal what is playing. A batch can reveal part of the collection. No audio, file path or user data is sent |
| Open Library, `openlibrary.org`, `covers.openlibrary.org` and image redirects to `archive.org` | An admin with Audiobooks access searches, views result covers, compares, imports or refreshes book metadata and author photos while Open Library is enabled | Search words, ISBN, selected ids and User-Agent with the configured contact if set. Search results stay in memory. Catalog records and images are saved in `data_dir/openlibrary` |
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
- [Prometheus metrics](metrics.md) are off by default. When enabled, a collector
  can read aggregate technical data on a separate port without signing in.
  Limit access to a private network. The server uses route templates and
  fixed categories. Labels exclude usernames, client addresses, titles,
  station URLs, bookmark text, SQL, AI prompts and credentials. Counts and
  times can still reveal activity in a small installation. Protect reports
  and choose retention with that in mind. The browser sends no additional
  playback telemetry. Disabling the listener leaves past collector data
  under the collector operator's control.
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
