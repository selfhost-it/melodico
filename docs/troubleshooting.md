# Troubleshooting

Start with the log: it names the reason of almost every problem below.

| How melodico runs | The log |
| --- | --- |
| [Linux installer](deployment/linux.md), NixOS module or the example systemd unit | `journalctl -u melodico -b` (`-f` to follow it) |
| Docker Compose | `docker compose logs melodico` in `deploy/` (`-f` to follow it) |
| In a terminal | Its stderr |

More detail: setting `log.level = "debug"` (or `MELODICO_LOG=debug`), then a restart. The log never holds
passwords, tokens, keys or the query of a request, so you can share it when you report a problem.

## The server

| What you see | What to do |
| --- | --- |
| melodico stops at once: `melodico: configuration: <key>: <reason>` | The key and the reason are in the message: a missing required key, an invalid value, an unknown key, or a secret written in `melodico.toml`. `melodico config check` checks the settings without starting ([configuration.md](configuration.md)) |
| `unknown environment variables, ignored: …`, and a setting has no effect or its key is missing | These `MELODICO_*` variables set no key: a typo, such as `MELODICO_PUBLICURL` for `MELODICO_PUBLIC_URL`, or a variable of another tool. Correct the name and restart ([configuration.md](configuration.md#environment-variables)) |
| `data_dir: … is not writable` | The user of melodico cannot write to `data_dir`: give it the folder (`chown`) or choose another one |
| `master key: …` | The key of `MELODICO_MASTER_KEY` or of `master_key_file` is not 32 bytes (raw, base64 or hex), or its file cannot be read |
| `… was migrated by a newer melodico …` | The database comes from a newer version: start that version, or go back as [upgrade.md](upgrade.md#going-back) says |
| `data_dir: … has N MiB free, less than 1 GiB` | Free some space: backups, caches and the database grow there |
| The setup code | At a start with no admin, the log shows `No admin yet. Setup code: XXXX-XXXX`; each start writes a new one, so take the latest. `journalctl -u melodico -b \| grep 'Setup code'`. With a preset admin (`initial_admin`) there is no code |

## The library

| What you see | What to do |
| --- | --- |
| No album, and the log says `music_dir: … cannot be read: …; melodico starts without it` | The path is wrong, or the user of melodico cannot read it. With the installer, add the service user to a group that can read the files (`sudo usermod -aG music melodico`), then restart. On NixOS, give the folder to a group in `extraGroups` (`chgrp -R music /srv/music`, `chmod -R g+rX /srv/music`); in a container, check the volume |
| "The music folder seems empty or not mounted" | A scan found the folder empty or missing a quarter of its tracks, and stopped without removing anything: a share not mounted, a disk off. Mount it, then **Settings → Library → Scan now**. If you did remove the music, confirm it as [scan.md](scan.md) says |
| New files do not show up | The file watcher sees local changes within seconds; on a network share (NFS, SMB) it sees nothing from other machines, so the nightly scan or **Scan now** finds them. Past the Linux limit of watched folders, the log says so and gives the `sysctl` to raise it ([scan.md](scan.md#file-watcher)) |
| `transcoding is off: tracks play as their original files` | ffmpeg or ffprobe is missing, or ffmpeg lacks the encoders `libmp3lame` and `libopus`. Install a full ffmpeg, or set `ffmpeg_path` and `ffprobe_path`. The NixOS module brings its own |

## Browser and network

| What you see | What to do |
| --- | --- |
| The banner "Connection not secure", and the app does not install | `public_url` is missing or not `https://`: put melodico behind an HTTPS reverse proxy and set `public_url` ([deployment/reverse-proxy.md](deployment/reverse-proxy.md)) |
| Signed out right after signing in | The browser opens melodico over `http://` while `public_url` is `https://`: the session cookie is `Secure` and the browser drops it. Open the `https://` address, or set `public_url` to the address you open |
| Every device shows the same address, the one of the proxy | `trusted_proxies` lacks the address of the reverse proxy, so melodico does not believe its `X-Forwarded-For` |
| The page does not update by itself (scans, imports, the title of a radio) | The reverse proxy buffers the live events of `/api/events`: turn buffering off ([deployment/reverse-proxy.md](deployment/reverse-proxy.md#another-proxy)) |
| When melodico restarts, the player skips the rest of a track or marks an audiobook as finished | The reverse proxy speaks HTTP/1.0 to melodico, as nginx before 1.29.7 does by default: set `proxy_http_version 1.1;` ([deployment/reverse-proxy.md](deployment/reverse-proxy.md#another-proxy)) |
| Sign-in with Authentik or another OIDC provider | [deployment/authentik.md](deployment/authentik.md#when-it-does-not-work) |

## Features

| What you see | What to do |
| --- | --- |
| A Subsonic app does not sign in | Apps sign in with a key, never with the password of the account: create one in **Profile → Keys for the apps** and give it to the app as the password. The user needs the permission "Access from the apps". Use the address of melodico without `/rest` ([subsonic.md](subsonic.md#connecting-an-app)) |
| "Deezer does not answer" (it: "Deezer non risponde") | melodico cannot reach `api.deezer.com`: the network, the DNS, or missing CA certificates on the host. The log names the reason |
| Deezer is not offered | Deezer is off in **Settings → Deezer**, or the user lacks the permission to edit metadata |
| The radio page says "No station in the catalog" (it: "Nessuna stazione nel catalogo") | A new server has no catalog until its first update: the weekly one (Sunday at 05:00 by default), or one an admin starts with **Update now** (it: "Aggiorna ora") on the Radio page. An update that fails leaves the catalog as it was: radio-browser is out of reach (the network, the DNS of `all.api.radio-browser.info`, missing CA certificates on the host) or sent too few stations; the log names the reason ([radio.md](radio.md#radio-page)) |
| A station does not play | The station is down or sends a format melodico does not play (HLS); the log says why. A station of your own on the local network plays only when an admin created it |
| AI functions are not offered | An AI provider needs its key in the environment, an admin who accepts its costs in **Settings → AI and services**, and a model for the function; the user needs the AI permission ([ai.md](ai.md)) |

## Report a problem

Give the version (`melodico --version`, or `/healthz`), what you did, what you expected, what happened,
and the lines of the log around it.
