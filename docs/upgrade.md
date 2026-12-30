# Upgrade

An upgrade replaces the program; the data in `data_dir` stays. melodico migrates its database by itself at
the first start of the new version, after a copy of it.

## Before

1. Read the new section of [CHANGELOG.md](../CHANGELOG.md). Versions follow SemVer: before 1.0.0 a minor
   version (0.1 → 0.2) can change the configuration.
2. Make sure your own backups hold the master key (`data_dir/secrets/master.key`, or the file of
   `master_key_file`, or the value of `MELODICO_MASTER_KEY`), a database snapshot, artwork and your
   configuration. See [backup.md](backup.md).
3. Wait until nobody is listening. Stopping a server older than 0.1.0-rc.17 can mark a transcoded
   audiobook as finished. For nginx, check the [HTTP/1.1 setting](deployment/reverse-proxy.md#another-proxy)
   so that an interrupted stream is detected.
4. Version 0.1.0-rc.18 adds a database table for [track waveforms](streaming.md#track-waveforms).
   Keep the snapshot from before the migration if you may need to go back.

## Linux with systemd

For a server set up with the [Linux installer](deployment/linux.md), run

```sh
curl -fsSL https://raw.githubusercontent.com/selfhost-it/melodico/main/deploy/install.sh | sudo bash
```

The installer checks the new binary and your existing configuration before replacing the
program and restarting the service. It keeps `/etc/melodico/melodico.env` and
`/etc/melodico/melodico.toml` intact. If the service unit changes, it saves the previous one as
`/etc/systemd/system/melodico.service.bak`. Keep your overrides in a drop-in with
`sudo systemctl edit melodico`. The same version changes nothing and the installer refuses
to downgrade. See [Going back](#going-back) before considering an older binary.

## NixOS

With melodico as a flake input ([deployment/nixos.md](deployment/nixos.md)), update any pinned
tag in the input URL first. Then run the following in the host flake directory.

```sh
nix flake update melodico
sudo nixos-rebuild switch --flake .#server
```

`nixos-rebuild switch --rollback` gives back the previous program, not the previous database: see
[Going back](#going-back).

## Docker

With [deploy/docker-compose.yml](../deploy/docker-compose.yml) ([deployment/docker.md](deployment/docker.md)),
from the clone:

```sh
git pull          # or git checkout v<version>
cd deploy
docker compose pull
docker compose up -d
```

`docker-compose.yml` names the published image of its version, `slfhst/melodico:<version>`: Compose pulls
it from Docker Hub, without login, and replaces the container; `data/`, `melodico.env` and `.env` stay. To
go back, follow [Going back](#going-back) before starting a container from a previous tag.
With `docker run`, [replace the container](deployment/docker.md#update) using the new
`slfhst/melodico:<version>` and the same options. With the image built from the sources
([deployment/docker.md](deployment/docker.md#build-from-the-sources)), `git pull` then
`docker compose up -d --build`.

## From source

```sh
git pull
nix build .#melodico
```

Then stop melodico and start `./result/bin/melodico serve` again with the same settings.

With the example systemd unit ([deploy/melodico.service](../deploy/melodico.service)):

1. Run `sudo systemctl stop melodico` before replacing `/usr/local/bin/melodico` with the new executable.
2. A unit copied before version 0.1.0-rc.10 lacks the line `Environment=GLIBC_TUNABLES=...` of the example
   ([configuration.md](configuration.md#memory)): add it under `ExecStart=`, then run `sudo systemctl daemon-reload`.
3. Run `sudo systemctl start melodico`.

The unit also restarts melodico after a [database restore](backup.md#restore) exits with code 75
(`Restart=on-failure`). Without automatic restarts, start melodico again to finish the restore.

## What happens at the first start

- When the new version has migrations that the database lacks, melodico first copies the database to
  `data_dir/backups/pre-migration-<last applied migration>-<UTC time>.db`, logs the path, then migrates.
  Details: [database.md](database.md#migrations).
- When an upgrade adds support for new tags such as ReplayGain, the next full music scan reads
  every file once to collect them. Run "Scan now" or let the nightly scan do it. This scan can take
  as long as the initial scan. Track ids stay the same. Subsonic apps may refresh their index once.
- Upgrading from before 0.1.0-rc.17 makes the next full scan look again for album covers missed
  because of read errors. The database now keeps records of missing tracks for 365 days by default.
  Saving **Settings → Library management → Library** also saved the previous retention period,
  even when you changed only the scan time. Check **Days before missing tracks are deleted**
  in **Settings → Configuration → Library** to switch from 30 days to 365.
- When upgrading from a version without the embedded lyrics index, the next full music
  scan rereads every track once. Wait for it to finish before checking the
  [missing lyrics estimate](lyrics.md#search-the-library). Online lookup requires a
  separate setting. The scan itself stays offline.
- Only administrators with access to the relevant library can change shared metadata.
  Check [account permissions](permissions.md#upgrading-from-a-version-with-metadata-overrides)
  if you previously assigned this permission to listeners.
- The former **External folder** destination for lyrics becomes **Database** on upgrade.
  The lookup mode stays unchanged. Keep `lyrics_dir` mounted read-only and select **Scan now**
  in **Settings → Library management** to [recover the old lyrics](lyrics.md#save-results).
  The scan leaves the original files in place.
- A setting that the new version no longer accepts stops the start, with exit code 1 and a message that
  names the key: `melodico: configuration: …`. Fix it as the CHANGELOG says, then start again.
- The log shows the version at start, in the line with `listening`; `GET /healthz` and
  `melodico --version` give it too.

## Going back

An older melodico refuses a database that a newer one migrated: the start stops with a message that names
the migration it does not know. To go back:

1. Stop melodico and back up the current data directory. Locate the snapshot taken before the
   upgrade from the version you are returning to.
2. Copy that `pre-migration-*.db` snapshot over `data_dir/melodico.db`, keeping the database writable
   by the service user.
3. Remove `data_dir/melodico.db-wal` and `data_dir/melodico.db-shm` if present.
4. Start the older version.

What changed after the upgrade is lost. Without a migration, the older version starts on the same
database.

Smart playlists with more than one genre or artist in a rule need version 0.1.0-rc.18 or later.
Earlier versions cannot read those rules and may fail to list any playlists. Even if you use
only single-value rules, returning from 0.1.0-rc.18 to an earlier release requires the database
snapshot from before the waveform migration.
