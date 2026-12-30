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
- melodico keeps the newest 7 snapshots (setting `backup.keep`, 1 to 365 in Settings) and deletes the
  older ones. The snapshots taken before a migration (`pre-migration-*.db`, see
  [database.md](database.md#migrations)) follow their own rule.
- A backup runs at startup if none has ever succeeded or if the last successful one is older than
  24 hours and a scheduled time has passed since then. A restart after a restore skips this step.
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
| Files of melodico | `{data_dir}/deezer/`, `{data_dir}/openlibrary/`, `{data_dir}/playlists/covers/`, `{data_dir}/audiobooks/authors/`, `{data_dir}/radio/`, `{data_dir}/exports/` | Imported Deezer and Open Library data and images, playlist covers, author portraits, the radio catalog, the exports of the users |
| The configuration | `melodico.toml` and the environment file, or the NixOS configuration | The settings that are not in the database, and the secrets |

`{data_dir}/cache/` needs no backup: melodico builds it again. Back up your music and audiobooks separately,
including any [companion files](settings.md#data-storage) in their folders.

A portable folder can [rebuild a catalog](collection/guide.md#recover-a-collection)
without restoring a snapshot. It carries the files actually present at the time
of the copy. Include disc subfolders, `melodico.json`, cover images, `artist.jpg`,
`.lrc` and `.txt` files. Keep any older `lyrics_dir` mirror in your backup as well.
After returning a category to **Database**, later edits in that category stay
on the server. To include them in a copy, review the export preview for
conflicts. An export can leave an existing document unchanged even when no
save is waiting. Check the actual values in the files before copying the
folder. Keep a server backup for every correction that remains local.

Keep a separate backup for every server using the collection. Accounts, playlists,
ratings, listening history, progress, bookmarks, dismissed alerts and unpublished
corrections belong to each installation. The files in a folder can reveal titles,
credits, relative filenames, fingerprints and the text of songs. Share a copy
only with people who should have that information.

## Restore

### On a running server

The backup directory can be a symbolic link to another disk. Only readable, regular snapshot
files are offered. Hard links are supported, but a symbolic link to a file is skipped.

1. As an administrator, open **Settings → Configuration → Backup and restore**.
2. Under **Restore**, check the time of the latest server backup and the number of copies kept.
   Restore is unavailable until a snapshot exists. A JSON export cannot restore the database.
3. Choose **Restore…** and check the time again. Press Escape or choose **Cancel** to leave the
   database alone. Choose **Restore now** to replace it. Playback stops during the restart.
4. Keep the browser tab open. When the app reconnects it reports the outcome, even if you have
   left Settings. Reloading the tab resumes tracking. Signing out clears the pending notification
   without stopping the server job. If the restored database predates your session, sign in
   again as an administrator in the same tab to see the result.

Only the process that applied the backup can confirm it. If the server restarts again before
you sign back in, the page can report that the backup was not applied even if it succeeded.
Check the startup log and compare the accounts and settings with the snapshot before retrying.

The server checks a private copy, then backs up the current database under the usual retention policy. Allow
space for both copies. The safety backup becomes the newest snapshot, even with one copy kept.
A backup in the same minute can reuse the selected name. To go back, restore the newest snapshot
before the next backup runs. The startup backup is skipped on this restart.

If preparation fails, the server stays online with the current database. Otherwise it shuts down
cleanly and exits with code 75. Docker Compose with `restart: unless-stopped` and the supplied systemd
and NixOS services restart it automatically. If you run the binary directly, start it again with
the same configuration. On startup melodico replaces the database, clears its old SQLite journals
and applies any pending migrations. If replacement fails, check the log and the file ending in
`.failed` in the data directory. The previous database stays in use.

Accounts, settings, sessions and app keys return to their state at the time of the snapshot.
Sessions and keys created since then disappear, and revocations made since then can be undone.
You may have to sign in again. The master key, audio files and other files outside the database
stay as they are.

### Manual restore

On a new server, first put back the files of [What to back up](#what-to-back-up), then:

1. Stop melodico.
2. Copy the snapshot onto `{data_dir}/melodico.db`.
3. Delete `melodico.db-wal` and `melodico.db-shm`, if they exist.
4. Start melodico.
5. Keep `secrets/master.key` (or the file of `master_key_file`): the snapshot does not contain it, and
   the stored keys of the Subsonic apps open only with the key that encrypted them.

Changes made after the snapshot are lost.
