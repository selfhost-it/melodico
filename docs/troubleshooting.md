# Troubleshooting

Start with the log: it names the reason of almost every problem below.

| How melodico runs | The log |
| --- | --- |
| [Linux installer](deployment/linux.md), NixOS module or the example systemd unit | `journalctl -u melodico -b` (`-f` to follow it) |
| Docker Compose | `docker compose logs melodico` in `deploy/` (`-f` to follow it) |
| In a terminal | Its stderr |

More detail: setting `log.level = "debug"` (or `MELODICO_LOG=debug`), then a restart. Before sharing log lines,
remove setup codes, paths, addresses and any other private information.

## The server

| What you see | What to do |
| --- | --- |
| melodico stops at once: `melodico: configuration: <key>: <reason>` | The key and the reason are in the message: a missing required key, an invalid value, an unknown key, or a secret written in `melodico.toml`. `melodico config check` checks the settings without starting ([configuration.md](configuration.md)) |
| `unknown environment variables, ignored: …`, and a setting has no effect or its key is missing | These `MELODICO_*` variables set no key: a typo, such as `MELODICO_PUBLICURL` for `MELODICO_PUBLIC_URL`, or a variable of another tool. Correct the name and restart ([configuration.md](configuration.md#environment-variables)) |
| `data_dir: … is not writable` | The user of melodico cannot write to `data_dir`: give it the folder (`chown`) or choose another one |
| `master key: …` | The key of `MELODICO_MASTER_KEY` or of `master_key_file` is not 32 bytes (raw, base64 or hex), or its file cannot be read |
| `… was migrated by a newer melodico …` | The database comes from a newer version: start that version, or go back as [upgrade.md](upgrade.md#going-back) says |
| `data_dir: … has N MiB free, less than 1 GiB` | Free some space: backups, caches and the database grow there |
| The setup code | At a start with no admin, the log shows `No admin yet. Setup code: XXXX-XXXX`; each start writes a new one, so take the latest. `sudo journalctl -u melodico \| grep 'Setup code' \| tail -1`. With a preset admin (`initial_admin`) there is no code |

## The library

| What you see | What to do |
| --- | --- |
| No album, and the log says `music_dir: … cannot be read: …; melodico starts without it` | The path is wrong, or the user of melodico cannot read it. With the installer, add the service user to a group that can read the files (`sudo usermod -aG music melodico`), then restart. On NixOS, give the folder to a group in `extraGroups` (`chgrp -R music /srv/music`, `chmod -R g+rX /srv/music`); in a container, check the volume |
| "The music folder seems empty or not mounted" | A scan found the folder empty or missing more than a quarter of its known tracks, and stopped without removing anything: a share not mounted, a disk off. Mount it, then **Server settings → Library management → Scan now**. If you did remove the music, confirm it as [scan.md](scan.md) says |
| New files do not show up | The file watcher sees local changes within seconds; on a network share (NFS, SMB) it sees nothing from other machines, so the nightly scan or **Scan now** finds them. Past the Linux limit of watched folders, the log says so and gives the `sysctl` to raise it ([scan.md](scan.md#file-watcher)) |
| `transcoding is off: tracks play as their original files` | ffmpeg or ffprobe is missing, or ffmpeg lacks the encoders `libmp3lame` and `libopus`. Install a full ffmpeg, or set `ffmpeg_path` and `ffprobe_path`. The NixOS module brings its own |

### Cannot copy `melodico.json`

On a Unix filesystem, melodico publishes a new album or audiobook document with mode
`0644`. Anyone who can reach the file can read its metadata, relative filenames and
fingerprints, subject to access control lists (ACLs) and share rules. Only the owner
gets write permission. The service keeps its private `0077` mask for internal data.

Earlier versions could leave these documents at `0600`. An update cannot distinguish
an older generated file from one you deliberately made private. Replacing a document
therefore keeps narrower read permissions. A scan does not repair old permissions.

1. Check the path as the account that copies the collection. Run
   `namei -l -- "/srv/music/Example/melodico.json"` with your own path. The account
   needs search permission (`x`) on every directory, read permission to list a folder
   and read permission on the file. Check share rules, user and group mappings, and
   `getfacl` where available. A directory's default POSIX ACL can restrict a new
   document below `0644`. For an extended POSIX ACL, the group bits show the ACL
   mask. They do not prove that the owning group can read the file. If replacement
   would change an extended ACL or its owner or group, melodico leaves the original
   file in place. Check the ACLs of the file and its parent directory before retrying.
   If the replacement would belong to a different group and the group and others
   have different read permissions, melodico limits reading to the owner. A group
   change during the save can also cause a conflict. Check the owning group and
   the directory's group inheritance before trying again. The service becomes the
   owner of a new file. If the owner would lack read access (for example, mode
   `0044`), melodico refuses to publish the document. Check the original owner's
   access policy before making any change.
2. As the file owner, verify that this is a generated, regular file with one link in
   a trusted folder. If it has no custom ACL and you want all folder readers to read
   it, run `chmod go+r -- "/srv/music/Example/melodico.json"` on that file alone.
   For a shared group only, check the owning group and use `g+r` instead. Leave
   private files, audio, directories and the service mask unchanged.
3. Retry the copy as the intended reader. If an ACL or network share controls access,
   ask its administrator to check the effective permissions and inheritance.

## Browser and network

| What you see | What to do |
| --- | --- |
| The banner "Connection not secure", and the app does not install | `public_url` is missing or not `https://`: put melodico behind an HTTPS reverse proxy and set `public_url` ([deployment/reverse-proxy.md](deployment/reverse-proxy.md)) |
| Signed out right after signing in | The browser opens melodico over `http://` while `public_url` is `https://`: the session cookie is `Secure` and the browser drops it. Open the `https://` address, or set `public_url` to the address you open |
| Every device shows the same address, the one of the proxy | `trusted_proxies` lacks the address of the reverse proxy, so melodico does not believe its `X-Forwarded-For` |
| The page does not update by itself (scans, imports, the title of a radio) | The reverse proxy buffers the live events of `/api/events`: turn buffering off ([deployment/reverse-proxy.md](deployment/reverse-proxy.md#another-proxy)) |
| When melodico restarts, the player skips the rest of a track or marks an audiobook as finished | The reverse proxy speaks HTTP/1.0 to melodico, as nginx before 1.29.7 does by default: set `proxy_http_version 1.1;` ([deployment/reverse-proxy.md](deployment/reverse-proxy.md#another-proxy)) |
| Sign-in with Authentik or another OIDC provider | [deployment/authentik.md](deployment/authentik.md#when-it-does-not-work) |
| Music or an audiobook waits after a connection loss | Check the connection to the server. The player retries at the same position when the network returns ([streaming.md](streaming.md)). |
| The music panel shows low bars of equal height | The server may still be analysing the track. Check ffmpeg if the [waveform](streaming.md#track-waveforms) never appears. Seeking still works. |

## Features

| What you see | What to do |
| --- | --- |
| A Subsonic app does not sign in | Apps sign in with a key, never with the password of the account: create one in **Profile → Keys for the apps** and give it to the app as the password. The user needs the permission "Access from the apps". Use the address of melodico without `/rest` ([subsonic.md](subsonic.md#connecting-an-app)) |
| "Deezer does not answer" (it: "Deezer non risponde") | melodico cannot reach `api.deezer.com`: the network, the DNS, or missing CA certificates on the host. The log names the reason |
| Deezer is not offered | Deezer is off in **Server settings → AI and services**, or the account needs the Admin role and Music access |
| The radio page says "No station in the catalog" (it: "Nessuna stazione nel catalogo") | A new server has no catalog until its first update: the weekly one (Sunday at 05:00 by default), or one an admin starts with **Update now** (it: "Aggiorna ora") on the Radio page. An update that fails leaves the catalog as it was: radio-browser is out of reach (the network, the DNS of `all.api.radio-browser.info`, missing CA certificates on the host) or sent too few stations; the log names the reason ([radio.md](radio.md#radio-page)) |
| A station does not play | The station is down or sends a format melodico does not play (HLS); the log says why. A station of your own on the local network plays only when an admin created it |
| AI functions are not offered | Configure the provider on the server (an API key from the environment or a file, or the URL for Ollama). In **Server settings → AI and services**, accept the costs and choose a supported model for the function. Only OpenAI and Google generate images. The user needs the AI permission ([ai.md](ai.md)) |

## Report a problem

Give the version (`melodico --version`, or `/healthz`), what you did, what you expected, what happened,
and the lines of the log around it.

## Find unreadable music files

In **Settings → Library management → Library health → Unreadable**, admins with access to
Music can see the last successful checks for each folder. Check the scan status first. A failed
or canceled scan may leave earlier information on screen. A partial scan updates only its folders.
The timestamp marks the last change to the report. An identical scan keeps it and the same rows.
A clean report does not verify every recording. The scanner skips unchanged tracks.

- For folder errors, check that the server can list and traverse the directory. Tracks below an
  unreadable folder stay protected. A skipped non-UTF-8 name points to its parent folder. Rename
  the entry without changing its contents. These skips do not increment the failed-file metric.
- For a fingerprint or tag read failure, verify file permissions, storage availability and links.
  For invalid audio or tags, check the file in another reader. The folder link opens the parent
  the scanner was able to list. Unknown causes may have more detail in the server log.
- Retry in the report only refreshes the saved results. After repairing files or permissions,
  run a full scan. This also refreshes reports that reached the 1,000-detail limit.
