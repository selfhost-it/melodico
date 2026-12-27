# Upgrade

An upgrade replaces the program; the data in `data_dir` stays. melodico migrates its database by itself at
the first start of the new version, after a copy of it.

## Before

1. Read the new section of [CHANGELOG.md](../CHANGELOG.md). Versions follow SemVer: before 1.0.0 a minor
   version (0.1 → 0.2) can change the configuration.
2. Make sure your own backups hold the master key (`data_dir/secrets/master.key`, or the file of
   `master_key_file`) and your configuration: see [backup.md](backup.md).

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

With melodico as a flake input ([deployment/nixos.md](deployment/nixos.md)):

```sh
nix flake update melodico
nixos-rebuild switch --flake .#server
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
go back, `git checkout v<previous version>` and run the same commands. With `docker run` instead, run the
new `slfhst/melodico:<version>` with the same options. With the image built from the sources
([deployment/docker.md](deployment/docker.md#build-from-the-sources)), `git pull` then
`docker compose up -d --build`.

## From source

```sh
git pull
nix build .#melodico
```

Then stop melodico and start `./result/bin/melodico serve` again with the same settings.

With the example systemd unit ([deploy/melodico.service](../deploy/melodico.service)):

1. Copy the new binary over `/usr/local/bin/melodico`.
2. A unit copied before version 0.1.0-rc.10 lacks the line `Environment=GLIBC_TUNABLES=...` of the example
   ([configuration.md](configuration.md#memory)): add it under `ExecStart=`, then run `systemctl daemon-reload`.
3. Run `systemctl restart melodico`.

The unit also restarts melodico after a [database restore](backup.md#restore) exits with code 75
(`Restart=on-failure`). Without automatic restarts, start melodico again to finish the restore.

## What happens at the first start

- When the new version has migrations that the database lacks, melodico first copies the database to
  `data_dir/backups/pre-migration-<last applied migration>-<UTC time>.db`, logs the path, then migrates.
  Details: [database.md](database.md#migrations).
- When an upgrade adds support for new tags such as ReplayGain, the next full music scan reads
  every file once to collect them. Run "Scan now" or let the nightly scan do it. This scan can take
  as long as the initial scan. Track ids stay the same. Subsonic apps may refresh their index once.
- A setting that the new version no longer accepts stops the start, with exit code 1 and a message that
  names the key: `melodico: configuration: …`. Fix it as the CHANGELOG says, then start again.
- The log shows the version at start, in the line with `listening`; `GET /healthz` and
  `melodico --version` give it too.

## Going back

An older melodico refuses a database that a newer one migrated: the start stops with a message that names
the migration it does not know. To go back:

1. Stop melodico.
2. Delete `data_dir/melodico.db-wal` and `data_dir/melodico.db-shm`.
3. Copy the `pre-migration-*.db` snapshot of the upgrade over `data_dir/melodico.db`.
4. Start the older version.

What changed after the upgrade is lost. Without a migration, the older version starts on the same
database.

Smart playlists with more than one genre or artist in a rule need version 0.1.0-rc.18 or later.
This feature does not migrate the database. Earlier versions cannot open those playlists and may
fail to list any playlists. Before downgrading, edit each such rule down to one value or restore
a backup from before the change.
