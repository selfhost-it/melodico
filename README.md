<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/melodico-logo-lime-b.svg">
    <img src="assets/logo/melodico-logo-b.svg" alt="melodico" width="360">
  </picture>
</h1>

<p align="center">
  A self-hosted music server for your albums, audiobooks and internet radio.<br>
  Listen in your browser or connect a Subsonic app.
</p>

<p align="center">
  <a href="#quick-start-with-docker">Docker Compose</a> ·
  <a href="#nixos">NixOS</a> ·
  <a href="https://github.com/selfhost-it/melodico/releases">Linux downloads</a> ·
  <a href="#documentation">Documentation</a>
</p>

![The album library with genre filters, artwork and Undertow paused in the player](docs/screenshots/albums.png)

Point melodico at your music folder. Each folder with music becomes one album, even if the tracks
have different artists. Disc folders stay together. You can rename a file or move it and keep its
ratings, play history and place in your playlists. **melodico never writes to your music files.**

One Rust binary serves the web app and both APIs, with SQLite for storage. It runs on Linux
(x86_64 and ARM64). The interface is available in English and Italian.

## Features

- **Library.** Browse folders or search across albums, artists, tracks and playlists. Filter by genre,
  rate tracks, save favorites and skip songs you disable. Each listener has their own history.
- **Playback.** Play originals with near-gapless transitions, use keyboard shortcuts and pick up your
  saved queue on another device. [FFmpeg](docs/streaming.md) can transcode to MP3 at 320 kbps or
  Opus at 128 kbps. Download individual tracks in their original format or an entire album as a ZIP.
- **Home and mixes.** Resume an album, see your listening patterns and rediscover music you own.
  Daily mixes draw on your five-star tracks, unplayed albums and artists you listen to.
  Your server calculates them locally.
- **Playlists.** Arrange tracks by hand, share a playlist with other listeners or save your own copy.
  A [smart playlist](docs/smart-playlists.md) can find, for example, jazz tracks rated four stars or
  higher that you haven't played in 90 days. It updates each time you open it.
- **Audiobooks.** Add a [separate folder](docs/configuration.md#audiobooks_dir) for chaptered M4B
  files and books split across files. Browse by author, series or narrator, change speed, bookmark
  passages with notes and resume on another device. Your music queue stays intact.
- **Internet radio.** Explore the [Radio Browser](https://www.radio-browser.info/) catalog on a world
  map, search by city or station, add your own streams and save favorites. Stations see your
  server's IP address when you listen.
- **Metadata and artwork.** Compare an album with [Deezer](docs/deezer.md), match untagged files
  by name and duration, and review the matches before importing. You can undo the import and go
  back to the original tags and artwork. *melodico is not affiliated with Deezer.*

| Home and daily mixes | Album and track ratings | Radio map |
| --- | --- | --- |
| [![Home with artist radio and a saved album](docs/screenshots/home.png)](docs/screenshots/home.png) | [![Neon Tide with track ratings and audio quality](docs/screenshots/album.png)](docs/screenshots/album.png) | [![Radio stations grouped by continent](docs/screenshots/radio.png)](docs/screenshots/radio.png) |

These views show the web app with a fictional library. Select an image to see it full size.

### Apps, accounts and privacy

- Install the [web app](docs/pwa.md) over HTTPS or create a revocable key for each
  [Subsonic or OpenSubsonic app](docs/subsonic.md). Compatibility tests replay requests from
  Substreamer, Symfonium and Feishin.
- Sign in with a password or [OpenID Connect](docs/deployment/authentik.md). Choose which libraries
  each person can access and set [permissions and streaming quality](docs/permissions.md).
- The server takes nightly [database snapshots](docs/backup.md). Back up your master key and media
  separately. Admins can [export user data](docs/export.md) as compressed JSON.
- There is **no telemetry**. The [privacy guide](docs/privacy.md) lists external connections,
  including scheduled radio catalog updates.
- **Optional AI covers.** Upload playlist artwork, use a collage of album covers or generate a cover
  with OpenAI or Google. A text model can help draft the prompt. An admin must enable the
  [provider](docs/ai.md) and accept the costs. Daily limits apply per user and per server.
  **The provider bills the API key holder.**

## Quick start with Docker

melodico is available as a release candidate. Compose pulls the version pinned in
[deploy/docker-compose.yml](deploy/docker-compose.yml) from [Docker Hub](https://hub.docker.com/r/slfhst/melodico)
without a login. Images are also available at `ghcr.io/selfhost-it/melodico`.

With Git, Docker and Docker Compose installed, replace `/path/to/music` with the absolute path
to an existing music folder on your server. The container runs as UID and GID 1000 and needs
read access to that folder.

```sh
git clone https://github.com/selfhost-it/melodico.git
cd melodico/deploy
cp melodico.env.example melodico.env && chmod 600 melodico.env
echo "MUSIC_DIR=/path/to/music" > .env
mkdir -p data && sudo chown 1000:1000 data
docker compose up -d
docker compose ps
```

1. Wait until `docker compose ps` shows `healthy`, then run
   `docker compose logs melodico | grep 'Setup code'` to get your one-time code.
2. Open <http://localhost:4747> on the server, or `http://<server>:4747` on your local network.
3. Enter the setup code from the log, check the music folder and create the first administrator.
   melodico scans the folder and opens your library.

Compose mounts your music read-only and stores the database, artwork and backups in `deploy/data/`.
The default port serves plain HTTP on all interfaces. Set up [HTTPS with a reverse proxy](docs/deployment/reverse-proxy.md)
before exposing it to the internet. The [Docker guide](docs/deployment/docker.md) covers audiobook
mounts, settings in `melodico.env` and running without a clone.

## Quick start from source

With [Nix](https://nixos.org/download/) and flakes enabled, replace `/path/to/music` as above.

```sh
git clone https://github.com/selfhost-it/melodico.git && cd melodico
nix build .#melodico
mkdir -p ~/melodico-data
MELODICO_DATA_DIR=~/melodico-data MELODICO_MUSIC_DIR=/path/to/music ./result/bin/melodico serve
```

Open <http://localhost:4747> and use the setup code printed in the terminal to create the first
administrator. For transcoding, put `ffmpeg` and `ffprobe` on your `PATH`. See the
[memory settings](docs/configuration.md#memory) for running the binary directly.

## NixOS

Add `melodico.url = "github:selfhost-it/melodico";` to your flake inputs and include
`melodico.nixosModules.default` in the host's modules. Then enable the service in `configuration.nix`.

```nix
{
  services.melodico = {
    enable = true;
    musicDir = "/srv/music";
    extraGroups = [ "music" ];
    settings.public_url = "https://music.example.org";
  };
}
```

The [NixOS guide](docs/deployment/nixos.md) includes a complete flake, service options and secrets.

## Documentation

| I want to… | Read |
| --- | --- |
| Configure the server | [Configuration](docs/configuration.md) · [Settings](docs/settings.md) · [Sign-in](docs/auth.md) |
| Organize my collection | [Scanning](docs/scan.md) · [Search](docs/search.md) · [Playlists](docs/playlists.md) · [Radio](docs/radio.md) |
| Protect my data | [Backups and restore](docs/backup.md) · [Data export](docs/export.md) |
| Maintain a server | [Upgrades](docs/upgrade.md) · [Troubleshooting](docs/troubleshooting.md) · [Metrics](docs/metrics.md) |
| Follow changes | [Releases](docs/release.md) · [Changelog](CHANGELOG.md) |
| Explore the code | [Architecture](docs/architecture.md) · [Library API](docs/library-api.md) · [Database](docs/database.md) |

## Contributing

Use the [issue tracker](https://github.com/selfhost-it/melodico/issues/new/choose) to report bugs or
request features. Please report vulnerabilities privately as described in [SECURITY.md](SECURITY.md).
We currently do not accept external pull requests.

## License

melodico is free software under the [GNU Affero General Public License, version 3 or later](LICENSE)
(AGPL-3.0-or-later). If you run a modified version for others over a network, you must offer them
its source code.

The setup wizard displays the platform logos in one color. The
[NixOS logo](https://github.com/NixOS/branding), designed by Simon Frankau and revised by Tim Cuthbertson,
is licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Docker and the Docker logo
are trademarks of Docker, Inc. melodico is affiliated with neither Docker nor NixOS.

## How melodico was built

The entire project, from design and code to tests and documentation, was built with AI using
**Claude** and **Codex**.
