# Backups

melodico takes a snapshot of its database every night. Your own backups must also hold the master key,
which the snapshots do not contain. The code is in `crates/melodico-core/src/backup.rs`.

## Snapshots

- Every day at 03:30 server time (setting `schedule.backup`), the job `backup` copies the database with
  `VACUUM INTO` to `{data_dir}/backups/melodico-YYYYMMDD-HHMM.db`. The time in the name is UTC.
- The copy is consistent even while melodico runs, and writes go on during it: it reads through a read
  connection. It gets its name only after `PRAGMA integrity_check`
  passes, so a failed backup leaves no file that looks good. Cancelling the job, or stopping melodico,
  interrupts the copy or the check at once and leaves no file. A second backup in the same minute replaces
  the first.
- melodico keeps the newest 7 snapshots (setting `backup.keep`, a whole number from 1) and deletes the
  older ones. The snapshots taken before a migration (`pre-migration-*.db`, see
  [database.md](database.md#migrations)) follow their own rule.
- If the last backup that ended well is older than 24 hours and a backup time has passed since, for
  example because melodico was off at 03:30, the backup runs at start.
- An admin takes a snapshot now with `POST /api/admin/backup`: 202 with `{"job_id": …}`, or 409
  `job_running` while a backup runs. The message of the job names the file.

Copy `backups/` and the master key to another disk: a snapshot on the same disk does not survive it.

## What to back up

The snapshots hold the database only. A backup of the whole server, with your own tool (restic, borg,
rsync…):

| What | Where | Why |
| --- | --- | --- |
| The snapshots | `{data_dir}/backups/` | The database: library, users, plays, ratings, playlists, settings. Copy a snapshot, not the live `melodico.db`, which changes while you copy it |
| The master key | `{data_dir}/secrets/master.key`, the file of `master_key_file` or `MELODICO_MASTER_KEY` | Opens the secrets stored in the database (the keys of the Subsonic apps) |
| Files of melodico | `{data_dir}/deezer/`, `{data_dir}/playlists/covers/`, `{data_dir}/radio/`, `{data_dir}/exports/` | Imported Deezer data and covers, playlist covers, the radio catalog, the exports of the users |
| The configuration | `melodico.toml` and the environment file, or the NixOS configuration | The settings that are not in the database, and the secrets |

`{data_dir}/cache/` needs no backup: melodico builds it again. Your music is yours to back up: melodico
only reads it.

## Restore

On a new server, first put back the files of [What to back up](#what-to-back-up), then:

1. Stop melodico.
2. Copy the snapshot onto `{data_dir}/melodico.db`.
3. Delete `melodico.db-wal` and `melodico.db-shm`, if they exist.
4. Start melodico.
5. Keep `secrets/master.key` (or the file of `master_key_file`): the snapshot does not contain it, and
   the stored keys of the Subsonic apps open only with the key that encrypted them.

Changes made after the snapshot are lost.
