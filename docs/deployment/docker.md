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
| `/music` | Your library, mounted read-only (`:ro`); use a separate mount for audiobooks ([Your changes](#your-changes)) |
| User | UID:GID `1000:1000`, never root |
| Health | `melodico healthcheck`: the container turns `healthy` when `/healthz` returns HTTP 200 at the configured address and port (using `127.0.0.1` for `0.0.0.0` and `::1` for `::`) |
| Stop | SIGTERM: melodico allows up to 8 s for requests in flight and 1 s for jobs |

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

Once `docker compose ps` shows `healthy`, run `docker compose logs melodico | grep 'Setup code' | tail -1`.
Then open `http://<server>:4747`: the setup wizard asks for the setup code of the log and creates the
first admin ([README](../../README.md#quick-start-with-docker)).

The files of `deploy/` that are yours stay out of git: `melodico.env` (the secrets, `TZ` and the
`MELODICO_*` settings, read by Compose with `env_file:`), `.env` (`MUSIC_DIR` and `HOST_PORT`, read by
Compose for the path of the music and the published port), `docker-compose.override.yml`
([your changes](#your-changes)) and `data/`. Leave `docker-compose.yml` as it is: `git pull` and
`git checkout` then update it without touching your files.

The port is published on every address of the machine, in plain HTTP: melodico works, logs a warning and
the web app shows a banner. For HTTPS put a reverse proxy in front ([reverse-proxy.md](reverse-proxy.md))
and, for a proxy on the same host, publish the port on `127.0.0.1` only with
`HOST_PORT=127.0.0.1:4747` in `.env`. Keep the container listening on `0.0.0.0:4747`.

Without Compose, and without a clone, from the folder that holds `data/` (owned by `1000:1000`), with the
version of the [Published image](#published-image) you want to run (here `0.1.0-rc.18`):

```sh
docker run -d --name melodico --restart unless-stopped -p 127.0.0.1:4747:4747 \
  -v "$PWD/data:/data" -v /srv/music:/music:ro -e TZ=Europe/Rome slfhst/melodico:0.1.0-rc.18
```

Add `--env-file melodico.env` for the secrets and the settings, a copy of
[deploy/melodico.env.example](../../deploy/melodico.env.example). This command only publishes
the port on the host's loopback interface. Open `http://localhost:4747` there and get the code
with `docker logs melodico 2>&1 | grep 'Setup code' | tail -1`.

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
docker pull slfhst/melodico:0.1.0-rc.18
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
- Keep music and audiobooks mounted with `:ro` when using the default **Database** destinations.
- What melodico creates in `/data` is readable only by its user (umask 077).

### Write access

To use [folder storage](../settings.md#data-storage), make only the selected library writable.
The host filesystem must be mounted read-write, and the container's UID and GID must allow
reading, traversing and writing the root and relevant subfolders.

For the supplied music volume, add or update the entry for `/music` in
`deploy/docker-compose.override.yml`. Keep the existing source and target paths.

```yaml
services:
  melodico:
    volumes:
      - type: bind
        source: ${MUSIC_DIR:?MUSIC_DIR}
        target: /music
        read_only: false
        bind:
          create_host_path: false
```

For audiobooks, use your existing host path with target `/audiobooks`. Keep
`MELODICO_AUDIOBOOKS_DIR` set. If you use the short form, change only that volume's `:ro`
to `:rw`. Leave a legacy `lyrics_dir` mirror read-only.

From `deploy/`, run `docker compose up -d` to recreate the container after a volume change.
Choose **Check again** under **Settings → Configuration → Data storage**. When only file
permissions changed, you can recheck directly.

## Music on a network share

Docker binds `MUSIC_DIR` into the container when the container starts, and later mounts and unmounts on
the host do not reach it (the bind is `rprivate`):

- Mount the share before Docker starts: with systemd, in `/etc/fstab` add
  `x-systemd.before=docker.service` to the options of the share, or mount it with an automount unit that
  Docker waits for. A share mounted after the container started shows in it only after
  `docker compose restart melodico`.
- A share unmounted while the container runs stays visible inside it, as it was, until the next restart.
  After a restart with the share missing but an empty mount point still present, `/music` is empty,
  and a scan changes nothing and shows "The music folder seems empty or not mounted" until the share is
  back and the container restarted.
- After you mount the share again, `docker compose restart melodico`, then "Scan now" in Settings.

## Settings

Set any key with its `MELODICO_*` variable in `melodico.env` ([configuration.md](../configuration.md)).
The image already sets `MELODICO_DATA_DIR=/data`, `MELODICO_MUSIC_DIR=/music`,
`MELODICO_LISTEN=0.0.0.0:4747` and `GLIBC_TUNABLES`, which lets glibc give freed memory back to the
system ([configuration.md](../configuration.md#memory)). The ones you usually set:

- `MELODICO_PUBLIC_URL` is the address users reach melodico at. Use `https://` behind an HTTPS
  proxy so the session cookie is `Secure`. On plain HTTP, leave it unset for a local address or set
  the exact `http://` origin for a public name ([configuration](../configuration.md#public_url)).
- `MELODICO_TRUSTED_PROXIES` and `MELODICO_HOME_NETWORKS`: see [reverse-proxy.md](reverse-proxy.md);
- `TZ`, in `melodico.env` too: the time zone of the schedules (scan, backup, radio catalog), for example
  `Europe/Rome`; the default of the image is UTC.

melodico reads its settings at start. After a change of `melodico.env` (or of `.env`), apply it with
`docker compose up -d`, which creates the container again: `docker compose restart` keeps the variables
the container was created with. `docker compose up -d` prints `Started` even when melodico refuses the
new settings, so check `docker compose ps`: `healthy` within a minute; `Restarting` means that melodico
stops at start, and `docker compose logs melodico` says why, for example an unknown key inside a section.
Unrecognized top-level variables only cause a warning.

## Secrets

The secrets (master key, OIDC client secret, password of a preset admin, AI keys) go in `melodico.env`,
as [deploy/melodico.env.example](../../deploy/melodico.env.example) shows, readable by its owner only
(`chmod 600`). Their values can be read by whoever runs `docker inspect`: where that matters, give them
as files with Docker secrets and the `*_FILE` variables instead, in `docker-compose.override.yml`. Each
secret appears in `/run/secrets/` inside the container. Store the source files outside the clone
to keep them out of Git and the Docker build context. For example, with the master key and
[OIDC](authentik.md) enabled, set the public URL, issuer URL and client ID in `melodico.env`
and add this override. Omit both references to the OIDC secret and its file entry without OIDC.

```yaml
services:
  melodico:
    environment:
      MELODICO_MASTER_KEY_FILE: /run/secrets/melodico_master_key
      MELODICO_OIDC__CLIENT_SECRET_FILE: /run/secrets/melodico_oidc_secret
    secrets: [melodico_master_key, melodico_oidc_secret]
secrets:
  melodico_master_key:
    file: /etc/melodico/melodico-master-key
  melodico_oidc_secret:
    file: /etc/melodico/melodico-oidc-secret
```

Compose mounts these files as they are on the host: make them readable by UID 1000 (or the user of
`user:`) and by no one else, for example
`sudo chown 1000:1000 /etc/melodico/melodico-master-key` and
`sudo chmod 600 /etc/melodico/melodico-master-key`. Apply the same permissions to the OIDC secret.
The same secret as a variable and as a file is an error ([configuration.md](../configuration.md#secrets)).
To generate a new key for a fresh installation, see [master_key_file](../configuration.md#master_key_file).
Without a supplied master key, melodico creates `/data/secrets/master.key` at the first start.

## Update

Read [Before upgrading](../upgrade.md#before) and back up your data first. Run these commands
from the root of the clone.

```sh
git pull          # or git checkout v<version>: docker-compose.yml names the image of that version
cd deploy
docker compose pull
docker compose up -d
```

Once the new version runs, remove the previous image (about 560 MB):
`docker image rm slfhst/melodico:<previous version>`. Without Compose, `docker pull` the new version, then
`docker stop melodico && docker rm melodico` and the same `docker run` with the new version.

With the image built from the sources ([Build from the sources](#build-from-the-sources)), `git pull` then
the same `docker compose up -d --build`. Each build leaves the previous image without a name (`<none>` in
`docker images`) and its build cache: `docker image prune -f` after each update, and
`docker builder prune -f` now and then for the cache (the next build then takes longer).

At start melodico applies the database migrations. Before a migration it saves a snapshot of the database
in `/data/backups/` ([database.md](../database.md)). Take a backup of `/data` before a big update.

## Backup

Keep the configuration and any external secrets with your backups. By default melodico takes a
snapshot of the database every night in
`/data/backups/` ([backup.md](../backup.md)); copy that folder to another disk. Also keep the master
key from `/data/secrets/master.key`, `MELODICO_MASTER_KEY_FILE` or `MELODICO_MASTER_KEY`. The snapshots do not contain
it, and the stored keys (the Subsonic keys of the apps) open only with the key that encrypted them.

A [database restore](../backup.md#restore) exits with code 75. Compose restarts melodico with
`restart: unless-stopped`. Without automatic restarts, start the container again to finish the restore.

For a full copy of `/data`, choose an existing backup directory outside the clone (here `/var/backups`).
Stop the container first so that the database is not changing.

```sh
docker compose stop melodico
sudo sh -c 'umask 077 && tar -czf /var/backups/melodico-data-$(date +%F-%H%M%S).tar.gz data'  # from deploy/
docker compose start melodico
```

Restore: stop the container, put `data/` back with its owner (`chown -R 1000:1000 data`) and start it.

## Checks

The compressed image stays under 300 MB (about 211 MB, 564 MB unpacked). The release pipeline builds
the amd64 and the arm64 image.
