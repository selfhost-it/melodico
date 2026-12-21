# Docker

The image is published on Docker Hub as [`slfhst/melodico`](https://hub.docker.com/r/slfhst/melodico), for
`linux/amd64` and `linux/arm64`, and `docker pull` needs no account ([Published image](#published-image)).
The [Dockerfile](../../Dockerfile) builds it from the sources. It holds the `melodico` binary, `ffmpeg`, the CA certificates and the time zones, on
`debian:trixie-slim`. It is configured with `MELODICO_*` environment variables only
([configuration.md](../configuration.md)); there is no configuration file inside it.

| What | Value |
| --- | --- |
| Port | `4747`, plain HTTP: HTTPS belongs to the reverse proxy ([reverse-proxy.md](reverse-proxy.md)) |
| `/data` | Volume, read-write: database, caches, backups, exports, `secrets/master.key` |
| `/music` | Your library, mounted read-only (`:ro`); the audiobooks only if you add them ([Your changes](#your-changes)) |
| User | UID:GID `1000:1000`, never root |
| Health | `melodico healthcheck`: the container turns `healthy` once `/healthz` answers |
| Stop | SIGTERM: melodico finishes the requests in flight and exits within 10 s |

## Start with Compose

[deploy/docker-compose.yml](../../deploy/docker-compose.yml) pulls the published image of the version of the
clone, `slfhst/melodico:<version>`, and starts it. From a clone of the repository:

```sh
git clone https://github.com/selfhost-it/melodico.git
cd melodico/deploy
cp melodico.env.example melodico.env && chmod 600 melodico.env   # secrets and settings
echo "MUSIC_DIR=/path/to/music" > .env                            # the folder of your music
mkdir -p data && sudo chown 1000:1000 data                        # the data of melodico
docker compose up -d
docker compose ps
```

Once `docker compose ps` shows `healthy`, run `docker compose logs melodico | grep 'Setup code'`.
Then open `http://<server>:4747`: the setup wizard asks for the setup code of the log and creates the
first admin ([README](../../README.md#quick-start-with-docker)).

The files of `deploy/` that are yours stay out of git: `melodico.env` (the secrets, `TZ` and the
`MELODICO_*` settings, read by Compose with `env_file:`), `.env` (`MUSIC_DIR` and `HOST_PORT`, read by
Compose for the path of the music and the published port), `docker-compose.override.yml`
([your changes](#your-changes)) and `data/`. Leave `docker-compose.yml` as it is: `git pull` and
`git checkout` then update it without touching your files.

The port is published on every address of the machine, in plain HTTP: melodico works, logs a warning and
the web app shows a banner. For HTTPS put a reverse proxy in front ([reverse-proxy.md](reverse-proxy.md))
and publish the port on `127.0.0.1` only: `HOST_PORT=127.0.0.1:4747` in `.env`.

Without Compose, and without a clone, from the folder that holds `data/` (owned by `1000:1000`), with the
version of the [Published image](#published-image) in place of `<version>`:

```sh
docker run -d --name melodico --restart unless-stopped -p 127.0.0.1:4747:4747 \
  -v "$PWD/data:/data" -v /srv/music:/music:ro -e TZ=Europe/Rome slfhst/melodico:<version>
```

Add `--env-file melodico.env` for the secrets and the settings, a copy of
[deploy/melodico.env.example](../../deploy/melodico.env.example).

### Build from the sources

To run the image of the sources of the clone, for example a branch before its release, add to
`docker-compose.override.yml` ([Your changes](#your-changes)):

```yaml
services:
  melodico:
    image: melodico:local
    build:
      context: ..
      args:
        BUILD_COMMIT: ${BUILD_COMMIT:-}   # the commit shown in the log and in melodico --version
```

Then build and start it, from `deploy/` (the first build takes several minutes):

```sh
BUILD_COMMIT=$(git rev-parse --short=12 HEAD) docker compose up -d --build
```

Without the override, `docker compose up -d` goes back to the published image. Without Compose:
`docker build -t melodico:local .` from the clone. The image builds for `linux/amd64` and `linux/arm64`;
another architecture than the build machine's: `docker buildx build --platform linux/arm64 -t melodico:arm64 .`
(the build machine needs qemu binfmt for the last stage).

### Your changes

Compose reads `docker-compose.override.yml`, next to `docker-compose.yml`, by itself and merges the two.
Put there what you change, for example the audiobooks and another user:

```yaml
services:
  melodico:
    user: "1000:1000"                    # see Permissions
    environment:
      MELODICO_AUDIOBOOKS_DIR: /audiobooks
    volumes:
      - /srv/audiobooks:/audiobooks:ro
```

Without them melodico has no audiobook folder, and the setup says so.

## Published image

Each release publishes the image for `linux/amd64` and `linux/arm64` on Docker Hub, public:

```sh
docker pull slfhst/melodico:<version>     # for example 0.1.0; no login
```

Every release also moves `:latest`, release candidates (`0.1.0-rc.N`) included, and a stable version also
moves `:<major>.<minor>`. `latest` is the quickest way to try melodico, but it changes under you at the next
release: pin a version to choose when you upgrade. The same image, with the same digest, is also
`ghcr.io/selfhost-it/melodico:<version>` ([release.md](../release.md#release-pipeline)).

## Permissions

- melodico runs as UID 1000 and GID 1000. `/data` must belong to that user: create the folder and
  `chown` it before the first start. If Docker creates a missing bind-mounted folder, it belongs to
  root, and melodico stops with `data_dir: /data is not writable: Permission denied (os error 13)`. A
  named volume starts owned by 1000.
- To run as another user, set `user: "UID:GID"` in `docker-compose.override.yml` (`--user UID:GID`
  with `docker run`) and give `/data` to that user. No entrypoint script changes owners for you.
- The music and the audiobooks need only to be readable by that user. Mount them with `:ro`: melodico
  never writes there.
- What melodico creates in `/data` is readable only by its user (umask 077).

## Music on a network share

Docker binds `MUSIC_DIR` into the container when the container starts, and later mounts and unmounts on
the host do not reach it (the bind is `rprivate`):

- Mount the share before Docker starts: with systemd, in `/etc/fstab` add
  `x-systemd.before=docker.service` to the options of the share, or mount it with an automount unit that
  Docker waits for. A share mounted after the container started shows in it only after
  `docker compose restart melodico`.
- A share unmounted while the container runs stays visible inside it, as it was, until the next restart.
  After a restart with the share missing, `/music` is an empty folder: the setup says that it is empty,
  and a scan changes nothing and shows "The music folder seems empty or not mounted" until the share is
  back and the container restarted.
- After you mount the share again, `docker compose restart melodico`, then "Scan now" in Settings.

## Settings

Set any key with its `MELODICO_*` variable in `melodico.env` ([configuration.md](../configuration.md)).
The image already sets `MELODICO_DATA_DIR=/data`, `MELODICO_MUSIC_DIR=/music`,
`MELODICO_LISTEN=0.0.0.0:4747` and `GLIBC_TUNABLES`, which lets glibc give freed memory back to the
system ([configuration.md](../configuration.md#memory)). The ones you usually set:

- `MELODICO_PUBLIC_URL`: the address users reach melodico at, `https://` behind the proxy. Leave it
  unset while you open melodico over plain HTTP: with `https://` the session cookie is `Secure`, and the
  browser drops it over HTTP;
- `MELODICO_TRUSTED_PROXIES` and `MELODICO_HOME_NETWORKS`: see [reverse-proxy.md](reverse-proxy.md);
- `TZ`, in `melodico.env` too: the time zone of the schedules (scan, backup), for example
  `Europe/Rome`; the default of the image is UTC.

melodico reads its settings at start. After a change of `melodico.env` (or of `.env`), apply it with
`docker compose up -d`, which creates the container again: `docker compose restart` keeps the variables
the container was created with. `docker compose up -d` prints `Started` even when melodico refuses the
new settings, so check `docker compose ps`: `healthy` within a minute; `Restarting` means that melodico
stops at start, and `docker compose logs melodico` says why, for example an unknown key.

## Secrets

The secrets (master key, OIDC client secret, password of a preset admin, AI keys) go in `melodico.env`,
as [deploy/melodico.env.example](../../deploy/melodico.env.example) shows, readable by its owner only
(`chmod 600`). Their values can be read by whoever runs `docker inspect`: where that matters, give them
as files with Docker secrets and the `*_FILE` variables instead, in `docker-compose.override.yml`. Each
secret is a file in `/run/secrets/`:

```yaml
services:
  melodico:
    environment:
      MELODICO_MASTER_KEY_FILE: /run/secrets/melodico_master_key
      MELODICO_OIDC__CLIENT_SECRET_FILE: /run/secrets/melodico_oidc_secret
    secrets: [melodico_master_key, melodico_oidc_secret]
secrets:
  melodico_master_key:
    file: ./melodico-master-key       # head -c 32 /dev/urandom | base64 > melodico-master-key
  melodico_oidc_secret:
    file: ./melodico-oidc-secret
```

Compose mounts these files as they are on the host: make them readable by UID 1000 (or the user of
`user:`) and by no one else, for example `sudo chown 1000:1000 melodico-*` and `chmod 600 melodico-*`.
The same secret as a variable and as a file is an error ([configuration.md](../configuration.md#secrets)).
Without a master key, melodico creates `/data/secrets/master.key` at the first start.

## Update

```sh
git pull          # or git checkout v<version>: docker-compose.yml names the image of that version
cd deploy
docker compose pull
docker compose up -d
```

Once the new version runs, remove the previous image (about 560 MB):
`docker image rm slfhst/melodico:<previous version>`. Without Compose, `docker pull` the new version, then
`docker rm -f melodico` and the same `docker run` with the new version.

With the image built from the sources ([Build from the sources](#build-from-the-sources)), `git pull` then
the same `docker compose up -d --build`. Each build leaves the previous image without a name (`<none>` in
`docker images`) and its build cache: `docker image prune -f` after each update, and
`docker builder prune -f` now and then for the cache (the next build then takes longer).

At start melodico applies the database migrations. Before a migration it saves a snapshot of the database
in `/data/backups/` ([database.md](../database.md)). Take a backup of `/data` before a big update.

## Backup

Everything melodico owns is in `/data`. It takes a snapshot of the database every night in
`/data/backups/` ([backup.md](../backup.md)); copy that folder to another disk. Also keep the master
key: `/data/secrets/master.key`, or the file of `MELODICO_MASTER_KEY_FILE`. The snapshots do not contain
it, and the stored keys (the Subsonic keys of the apps) open only with the key that encrypted them.

A [database restore](../backup.md#restore) exits with code 75. Compose restarts melodico with
`restart: unless-stopped`. Without automatic restarts, start the container again to finish the restore.

For a full copy of `/data`, stop the container first so that the database is not changing:

```sh
docker compose stop melodico
sudo tar -czf melodico-data-$(date +%F).tar.gz data   # from deploy/
docker compose start melodico
```

Restore: stop the container, put `data/` back with its owner (`chown -R 1000:1000 data`) and start it.

## Checks

The compressed image stays under 300 MB (about 211 MB, 564 MB unpacked). The release pipeline builds
the amd64 and the arm64 image.
