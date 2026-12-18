# melodico

melodico is a lightweight, self-hosted music server. One program serves your music library to a web app
and to any Subsonic or OpenSubsonic app: albums from your folders, a player in the browser, smart
playlists, metadata from Deezer, a world map of web radios and optional AI helpers. It runs on x86_64
and aarch64, on a home server or a small VPS.

Status: the first release, 0.1.0, is in preparation; release candidates come first. The Docker image is
public on Docker Hub, [`slfhst/melodico`](https://hub.docker.com/r/slfhst/melodico):
`docker pull slfhst/melodico:<version>` needs no account. The source is at
<https://github.com/selfhost-it/melodico>.

![The home page: what you played, mixes, your listening rhythm](docs/screenshots/home.png)

## Features

- **Library and player.** An album is a folder: melodico reads the tags and never writes to your files.
  Albums, artists, tracks and folders, search, ratings and favorites. The web player has a queue saved on
  the server, near-gapless playback and keyboard shortcuts, and installs as an app (PWA). Tracks play as
  they are, or transcoded with ffmpeg to MP3 320 or Opus 128 kbps; albums download as ZIP files. Users
  have roles and permissions, and sign in with a password or with an OIDC provider such as Authentik.
  The interface is in English and Italian.
- **Audiobooks.** Keep a separate [audiobook folder](docs/configuration.md#audiobooks_dir) for
  chaptered M4B files and books split across several audio files. Browse by author, series or
  narrator. Listen at your own speed, save notes with bookmarks and resume on another device.
  Your music queue stays in place. See [Subsonic](docs/subsonic.md) for compatible apps.
- **Smart playlists.** Rules on ratings, plays, genres, years, favorites and more, with an order and a
  limit. A smart playlist is evaluated each time it opens, so it follows your library.
- **Import from Deezer.** Album and artist data, covers and artist pictures from the public Deezer API,
  only when you ask for them. You compare the data before the import, and restore the data of your files
  at any time. *melodico is not affiliated with Deezer.*
- **Radio.** About 50,000 web radios of [radio-browser](https://www.radio-browser.info) on a world map,
  plus your own stations. The streams go through your server, so the stations never see your listeners'
  addresses.
- **AI, optional.** Generated playlist covers, with your own OpenAI or Google key, and daily limits per
  user. *Your key, your bill: the provider charges every call to whoever owns the key.* melodico calls a
  provider only when a user asks for a cover, and only after an admin has accepted the costs.
- **Subsonic and OpenSubsonic.** Each device gets a key of its own. Built for Substreamer and
  Symfonium (Android) and Feishin (desktop): test suites replay the requests of each app; see
  [docs/subsonic.md](docs/subsonic.md).
- **Privacy.** No telemetry. melodico contacts another service only when someone uses a feature that
  needs it: [docs/privacy.md](docs/privacy.md) lists every connection.

| Albums | Album | Radio |
| --- | --- | --- |
| ![The album grid](docs/screenshots/albums.png) | ![An album with its tracks](docs/screenshots/album.png) | ![The radio map](docs/screenshots/radio.png) |

The screenshots show a synthetic test library; `web/tests/screenshots.spec.ts` takes them.

## Quick start with Docker

From a clone of this repository, on a machine with Docker and Docker Compose. Compose pulls the published
image of the version of the clone, `slfhst/melodico:<version>`, without login:

```sh
git clone https://github.com/selfhost-it/melodico.git
cd melodico/deploy
cp melodico.env.example melodico.env && chmod 600 melodico.env
echo "MUSIC_DIR=/path/to/music" > .env
mkdir -p data && sudo chown 1000:1000 data
docker compose up -d
```

Then:

1. `docker compose ps` shows melodico `healthy`.
2. Open `http://<server>:4747` (`http://localhost:4747` on the same machine): the setup wizard starts.
3. Copy the setup code from the log, `docker compose logs melodico | grep 'Setup code'`: the line
   `No admin yet. Setup code: XXXX-XXXX`.
4. Create the first admin. melodico scans the music folder and opens the library.

`melodico.env` holds the secrets and the settings as `MELODICO_*` variables, `.env` the folder of your
music, `data/` everything melodico writes; the music is mounted read-only. For HTTPS, a reverse proxy
and the other settings, see [docs/deployment/docker.md](docs/deployment/docker.md); it also shows
`docker run` without a clone, and how to build the image from the sources.

## Quick start from source

From a clone of this repository, with [Nix](https://nixos.org/download/) and flakes:

```sh
git clone https://github.com/selfhost-it/melodico.git && cd melodico
nix build .#melodico
mkdir -p ~/melodico-data
MELODICO_DATA_DIR=~/melodico-data MELODICO_MUSIC_DIR=/path/to/music ./result/bin/melodico serve
```

1. Open <http://localhost:4747>: the setup wizard starts.
2. Copy the setup code from the log of melodico, the line `No admin yet. Setup code: XXXX-XXXX`.
3. Create the first admin. melodico scans the music folder and opens the library.

Started by hand, melodico gives freed memory back to the system with `GLIBC_TUNABLES`: see
[docs/configuration.md](docs/configuration.md#memory).

melodico reads the music folder and never writes there. Transcoding needs `ffmpeg` and `ffprobe` in the
`PATH`; without them tracks play as their original files.

## NixOS

The flake has a NixOS module that runs melodico as a hardened systemd service:

```nix
{
  imports = [ melodico.nixosModules.default ];
  services.melodico = {
    enable = true;
    musicDir = "/srv/music";
    # A group that can read the music.
    extraGroups = [ "music" ];
    settings.public_url = "https://music.example.org";
  };
}
```

[docs/deployment/nixos.md](docs/deployment/nixos.md) has the whole example, every option and the secrets.

## Documentation

| Topic | Page |
| --- | --- |
| Every setting, in `melodico.toml` or as a `MELODICO_*` variable | [docs/configuration.md](docs/configuration.md) |
| Docker and Docker Compose | [docs/deployment/docker.md](docs/deployment/docker.md) |
| HTTPS with a reverse proxy | [docs/deployment/reverse-proxy.md](docs/deployment/reverse-proxy.md) |
| NixOS module | [docs/deployment/nixos.md](docs/deployment/nixos.md) |
| Sign-in with Authentik (OIDC) | [docs/deployment/authentik.md](docs/deployment/authentik.md) |
| Backups and restore | [docs/backup.md](docs/backup.md) |
| Upgrade | [docs/upgrade.md](docs/upgrade.md) |
| When something does not work | [docs/troubleshooting.md](docs/troubleshooting.md) |
| External connections and privacy | [docs/privacy.md](docs/privacy.md) |
| Subsonic apps | [docs/subsonic.md](docs/subsonic.md) |
| AI providers and their costs | [docs/ai.md](docs/ai.md) |
| Export of user data, metrics | [docs/export.md](docs/export.md), [docs/metrics.md](docs/metrics.md) |
| Versions and changelog | [docs/release.md](docs/release.md), [CHANGELOG.md](CHANGELOG.md) |

For developers: [docs/architecture.md](docs/architecture.md).

## Repository layout

| Path | Content |
| --- | --- |
| `crates/` | Rust workspace: `melodico-core`, `melodico-scanner`, `melodico-media`, `melodico-providers`, `melodico-server` (the `melodico` binary) |
| `web/` | Svelte 5 single-page app (SvelteKit), embedded in the binary |
| `tools/` | Synthetic music for tests (`synthlib`), the steps of the release workflow and helpers that regenerate files |
| `docs/` | User guides and architecture |
| `.github/` | The release workflow and the issue templates |
| `deploy/` | Docker Compose file, example configuration, environment file and systemd unit |
| `Dockerfile` | The Docker image, built from source |
| `nix/` | Nix package and NixOS module |
| `assets/` | Icons and other static assets |

## Contributing

Issues are open: report bugs and ask for features with the templates of the issue tracker, and report
vulnerabilities privately as [SECURITY.md](SECURITY.md) says. External pull requests are not accepted for
now.

## License

melodico is free software under the [GNU Affero General Public License, version 3 or later](LICENSE)
(AGPL-3.0-or-later): if you run a modified melodico for others over a network, you must offer them its
source code.

The setup wizard names the platforms with their logos, in one color. The
[NixOS logo](https://github.com/NixOS/branding), designed by Simon Frankau and revised by Tim Cuthbertson, is
under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Docker and the Docker logo are trademarks of
Docker, Inc.; melodico is not affiliated with Docker or NixOS.
