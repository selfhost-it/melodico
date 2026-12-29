# Song lyrics

Play a song and select **Lyrics** beside **Up next** in the expanded player. Press **T** to
open or close lyrics. On a phone the artwork shrinks to leave more room for the text.

For timed lyrics, the highlighted line follows playback. Select a line to jump to its start.
Scrolling away pauses automatic scrolling. Select **Back to current line** or seek to resume it.
Plain lyrics keep their paragraphs and scroll by hand. The source appears below the text.

## Use local files

No online service is needed. The first usable source wins, in this order.

1. Lyrics in the track tags, including plain text, timestamped LRC and ID3 SYLT with
   millisecond timestamps.
2. A UTF-8 file beside the audio, with the same name up to the last extension. For
   `Music/Artist/Album/01.flac`, use `Music/Artist/Album/01.lrc` or `01.txt` in that folder.
   The player tries `.lrc` first. Reserve those two names for text that music listeners can read.
3. The same relative path under [`lyrics_dir`](configuration.md#lyrics_dir), if configured.
4. An earlier LRCLIB result in the database for this version of the recording.

For a timed file, put the start time before each line, for example `[00:04.25]Example`
at 4.25 seconds. The player follows whole lines. It does not generate timing for plain text.
Keep files within 256 KiB and 4,096 lines. The server checks local files on each read,
so adding a file needs no scan. Reload the player to bypass a recent browser result.

## Look up missing lyrics

An administrator chooses the server-wide behavior in **Settings → AI and services → Song lyrics**.

| LRCLIB | When a lookup can happen |
| --- | --- |
| Off (default) | Local files and saved results only. |
| On request | A listener selects **Search LRCLIB**. |
| On playback | Playback starts in the web player, even with the panel closed. |

Scanning, opening the tab and reading lyrics from another music app never start a lookup.
A lookup sends the original title and artist tags, album when present and track duration when
available to [LRCLIB](https://lrclib.net/). Files without a tagged title or artist stay local.
The service can infer listening activity from the timing of requests. See [Privacy](privacy.md).

Lyrics may be protected by copyright. Check the [service terms](https://lrclib.net/developers/terms)
and your permission to retrieve, store and display the text before enabling lookups.
The notice under the text does not grant those rights.

## Save results

melodico keeps successful results in its database, shared by listeners. A confirmed instrumental
track stays marked as such. A missing result suppresses further lookups for 30 days.
A temporary failure allows a retry. Turning LRCLIB off keeps existing results available.

**Save to** controls what happens to new imports. Changing it does not move existing copies.

- **Data folder** (default) keeps the database copy alone.
- **Album folder** also creates a new `.lrc` for timed lyrics or `.txt` for plain text beside
  the track. This requires write access. The default Docker music mount is read-only.
- **External folder** creates the same file under `lyrics_dir`, including artist and album
  directories as needed. For example, set `lyrics_dir = "/srv/lyrics"` and restart the server.
  Create and mount this separate directory first. This option works with a read-only music mount.

melodico never changes audio files or replaces existing lyrics files. If a folder is read-only
or a file already exists, the database copy remains available. Back up separate files alongside
your library. A local edit takes priority over an imported result.

### Write access with systemd

The supplied Linux unit and the NixOS module use `ProtectSystem=strict`. In addition to
filesystem permissions for the service user, grant write access to the selected destination.
For a separate folder on Linux, use `sudo systemctl edit melodico` and add this drop-in.

```ini
[Service]
ReadWritePaths=/srv/lyrics
```

Set `lyrics_dir` to that same directory and restart the service. On NixOS, add both settings
to the host configuration and rebuild.

```nix
services.melodico.settings.lyrics_dir = "/srv/lyrics";
systemd.services.melodico.serviceConfig.ReadWritePaths = [ "/srv/lyrics" ];
```

Keep the music mount read-only when using this separate folder. Album storage instead needs
write access inside the music library, which the NixOS module explicitly marks read-only.
Without that access the player uses the database copy.

## API

Both endpoints require music access. Replace `{id}` with the numeric track ID.

- `GET /api/tracks/{id}/lyrics` reads local sources only.
- `POST /api/tracks/{id}/lyrics` requests an import if allowed and needed. Use
  `?trigger=play` for playback so the server enforces automatic mode. No body is required.

The response contains `status` (`found`, `missing`, `instrumental` or `unavailable`), `source`
(`embedded`, `album`, `external`, `lrclib` or null), `synced`, `lines`, the current `mode` and
`can_fetch`. Each line contains `value` and `start` in milliseconds, null for plain text.
[OpenSubsonic](subsonic.md) clients can read the same local results with `getLyricsBySongId`.
