# Song lyrics

Play a song and select **Lyrics** beside **Up next** in the expanded player. Press **T** to
open or close lyrics. On a phone the artwork shrinks to leave more room for the text.

For timed lyrics, the highlighted line follows playback. Select a line to jump to its start.
Scrolling away pauses automatic scrolling. Select **Back to current line** or seek to resume it.
Plain lyrics keep their paragraphs and scroll by hand. The source appears below the text.

New installations search LRCLIB for missing lyrics when playback starts in the web app.
This sends track metadata to LRCLIB, even with the lyrics tab closed. For local playback only,
an administrator can select **Off** in **Settings → AI and services → Song lyrics** before
anyone plays music. Upgrades preserve the existing mode, including local-only use on servers
where no choice was saved.

## Use local files

No online service is needed. The first usable source wins, in this order.

1. Lyrics in the track tags, including plain text, timestamped LRC and ID3 SYLT with
   millisecond timestamps.
2. A UTF-8 file beside the audio, with the same name up to the last extension. For
   `Music/Artist/Album/01.flac`, use `Music/Artist/Album/01.lrc` or `01.txt` in that folder.
   The player normally tries `.lrc` first. An explicit choice in the album document can
   select a plain text file even when the original timed file is still present. Reserve both
   names for text that music listeners can read.
3. The same relative path under [`lyrics_dir`](configuration.md#lyrics_dir), if configured.
4. A saved result or a local copy recovered by the scanner.

When an administrator chooses a new version while retaining the original file, the player
shows the confirmed version until someone edits the selected local file. A reference can
still point to the earlier filename after an audio rename. The server remembers the
original file and checks its contents, so a rename alone preserves a confirmed database
version. A later edit to that file takes priority. A replacement at a different path needs
a fresh review. Embedded lyrics always win.

For a timed file, put the start time before each line, for example `[00:04.25]Example`
at 4.25 seconds. The player follows whole lines. It does not generate timing for plain text.
Keep files within 256 KiB and 4,096 lines. The server checks local files on each read,
so adding a file needs no scan. Reload the player to bypass a recent browser result.

### Recover an existing collection

A scan indexes local sidecars even when the music folder is read-only and the selected
destination is **Database**. A full music scan also reads an existing `lyrics_dir` mirror.
Leave that mirror configured and mounted read-only while you scan. Check the log if the
mirror is unavailable. Repeating the scan preserves manual edits and keeps one internal
copy per track. When two audio files share a stem, the server suspends automatic lookup,
filename matching and publication for those names, even before a transcript exists.
If a renamed recording still refers to its original text file, another track that takes
its old name has the same restrictions. The original recording keeps its text. For
example, if `02.flac` still uses `01.lrc`, give a new recording a name such as `03.flac`
and rescan. An explicit reference to a different file, such as `02.txt`, stays readable
if no other track claims it. If that file disappears, the player can use the saved copy.
Moving the whole album preserves its relative references.

When the scanner cannot identify a replacement reliably, it sets aside the previous
lyrics. The player skips saved copies and same-name text files while the match is
unresolved or rejected. Lyrics embedded in the current audio remain available.

Copy an album with its [portable document](collection/guide.md#check-lyrics-independently)
to recover file attribution, lyric timestamps and confirmed instrumental recordings on
another server. An instrumental flag requires the same recording fingerprint and
survives a filename collision. If you replace a track with another recording of
the same song, the scanner retains the lyrics and compares timed lyrics against the
earlier duration. A difference of more than one second can indicate a timing mismatch,
even with an identically named LRC file. Similar durations alone cannot guarantee
alignment. Plain lyrics have no timing requirement.

## Look up missing lyrics

An administrator chooses the server-wide behavior in **Settings → AI and services → Song lyrics**.

| LRCLIB | When a lookup can happen |
| --- | --- |
| Off | Local files and saved results only. |
| On request | A listener selects **Search LRCLIB**. |
| On playback (new installations) | Playback starts in the web player, even with the panel closed. |

If local lyrics are missing and lookup is off, the player explains how to turn it on.
Administrators can follow the link to the song lyrics settings, choose **On playback**
or **On request** and save. Other listeners can ask an administrator to enable lookup.

Scanning, opening the tab and reading lyrics from another music app never start a lookup.
A lookup sends the original title and artist tags, album when present and track duration when
available to [LRCLIB](https://lrclib.net/). Files without a tagged title or artist stay local.
The service can infer listening activity from the timing of requests. See [Privacy](privacy.md).

Lyrics may be protected by copyright. Check the [service terms](https://lrclib.net/developers/terms)
and your permission to retrieve, store and display the text before using online lookup.
The notice under the text does not grant those rights.

## Search the library

An administrator with music access can search for missing lyrics when LRCLIB is set to **On
request** or **On playback**. The batch runs independently of playback.

After upgrading from a version without the embedded lyrics index, run **Scan now** and wait
for the first full music scan to finish before searching the existing collection. This scan
rereads even unchanged files to index their embedded lyrics. Until it has checked each track,
that track is unavailable for batch lookup and the estimate may be incomplete.

1. Open **Settings → Library management → Library health**. **Missing lyrics** shows an estimate
   from the local index. A scan updates the index. Opening the page does not read every audio
   file or contact LRCLIB.
2. Select **Look up missing lyrics**. The server checks the files, embedded tags and database
   before displaying the number of eligible tracks. This can take time on a network drive.
   Tracks with lyrics, confirmed instrumentals and recent misses stay out of the search, as do
   unreadable files, ambiguous filenames and tracks missing a title or artist tag.
3. Review the saved destination and the data sent. LRCLIB sees the server IP address, the
   melodico version and the track metadata described above. A series of requests can reveal part
   of your collection. **Cancel** or Escape leaves the entire check offline.
4. Choose **Start the search** to confirm. The page shows progress, results and any wait
   requested by LRCLIB. The search continues if you close the page. A new search always
   requires another confirmation. Scanning, exporting local data and restoring a backup
   never initiate one.

The server checks each selection again before sending metadata and before saving a result.
Lyrics added in the meantime stay intact. The player and background search share a limit of
one request per second across the server. **Stop** allows a request already sent to finish.
**Resume** continues with the remaining tracks, even after a restart. Turning LRCLIB off
prevents further requests. Turn it back on and choose **Resume** to continue. A temporary
service failure leaves the track available for retry. If LRCLIB asks for a delay, the search
waits and continues automatically at the time shown. An empty or unusable non-instrumental
response appears separately in the results. The search continues and the track stays eligible
for a future search.

The [saved destination](#save-results) applies to each result. If the folder cannot be written,
**Show details** opens the sync problems. After fixing access, use **Check again** to retry the
write from the database without another online lookup.

## Save results

melodico keeps successful results in its database, shared by listeners. A confirmed instrumental
track stays marked as such. A missing result suppresses further lookups for 30 days.
A temporary failure allows a retry. Turning LRCLIB off keeps existing results available.

In **Settings → Configuration → [Data storage](settings.md#data-storage) → Music**, choose
the destination for **Lyrics**. **AI and services → Song lyrics** shows the saved destination
and links here. Changing the destination keeps the LRCLIB lookup mode unchanged.

- **Database** (default) keeps the database copy alone.
- **Music folder** also creates a new `.lrc` for timed lyrics or `.txt` for plain text beside
  the track. This requires write access. The default Docker music mount is read-only.

An upgrade preserves your lookup mode. If you previously chose **External folder**,
new imports go to **Database**. Keep the existing `lyrics_dir` setting and mount the old
folder read-only. Choose **Scan now** in **Settings → Library management** to index those lyrics.
melodico keeps the original files unchanged and offers only **Database** and **Music folder**
as destinations for new imports, even with `lyrics_dir` configured.

With **Music folder** and **On playback**, even an ordinary listener's first web play
can create a missing file. The server checks again for local lyrics after the lookup.
An ordinary listener's manual search for missing lyrics saves only to the database.
Automatic imports never replace an existing file. If a write fails, the database copy
remains available. Back up separate files alongside your library.

Lyrics and album metadata have independent destinations. A lyric file can stand alone.
If an earlier album document names a different file, a scan keeps the selected filename
unless the document has a reliably newer timestamp for the lyrics themselves.
When both destinations are **Music folder**, the album's `melodico.json` can also carry
the relative filename, source, UTC update time, file digest and original timing duration,
or the confirmed instrumental flag. A file alone cannot convey instrumental status.

### Review a replacement

If the timing looks wrong, an administrator with music access can choose **Search LRCLIB
again** in **Lyrics**. The player flags a duration change of more than one second.
This search requires LRCLIB to be enabled and the original artist and title tags to be
available. Embedded text stays in the audio and cannot be replaced here.

1. Review the proposed lyrics. A search, a missing result, a network failure or **Cancel**
   leaves the current text intact.
2. Check the destination in the dialog. **Database** preserves the files. **Music folder**
   can replace the existing file of the same type **without a backup**. A change of type
   creates a separate file and leaves the original in place. The old mirror stays read-only.
3. Choose **Replace lyrics** only if you want to apply the result. A changed file or
   destination invalidates the preview. Search again to review the current version.

melodico never edits audio or tags. The server replaces a confirmed file atomically and
never creates a `.bak`. If a write fails, it keeps the result in the database. A later
retry cannot overwrite a file that has changed since confirmation. If the track moves or
a new recording of the same song takes its place, pending lyrics follow it. A retry can
create a missing file at the new location. Replacing an existing one needs a new review.

### Write access with systemd

The supplied Linux unit and the NixOS module use `ProtectSystem=strict`. Follow the
[Linux](deployment/linux.md#write-access) or [NixOS](deployment/nixos.md#write-access)
instructions to enable writes to the music folder, then select **Check again** in
**Data storage**. On a read-only mount the player uses the database copy.

## API

All endpoints require music access. Replace `{id}` with the numeric track ID.

- `GET /api/tracks/{id}/lyrics` reads local sources only.
- `POST /api/tracks/{id}/lyrics` requests an import if allowed and needed. Use
  `?trigger=play` for playback so the server enforces automatic mode. No body is required.

The response contains `status` (`found`, `missing`, `instrumental` or `unavailable`), `source`
(`embedded`, `album`, `external`, `lrclib` or null), `synced`, `lines`, the current `mode` and
`can_fetch` for missing lyrics. Each line contains `value` and `start` in milliseconds, null
for plain text. [OpenSubsonic](subsonic.md) clients can read the same local results with
`getLyricsBySongId`.

For administrators, `timing_warning_ms` reports significant duration changes and
`can_search` enables a new lookup for existing lyrics.

- `POST /api/tracks/{id}/lyrics/preview` returns the proposed lines, `storage`,
  `replaces_file` and a single-use token valid for ten minutes. Another preview by the
  same administrator invalidates the token.
- `POST /api/tracks/{id}/lyrics/confirm` accepts `token` and `replace_without_backup: true`
  after explicit confirmation. It returns the updated lyrics or HTTP 409 for a stale preview.

### Administrative search API

These endpoints also require an administrator. The two summary requests and the status
request are local reads.

| Request | Result |
| --- | --- |
| `GET /api/admin/lyrics/batch/counts` | Indexed estimate, including separate counts of timed and plain lyrics |
| `GET /api/admin/lyrics/batch` | Checked counts, saved destination, provider availability and a revision of the selection |
| `POST /api/admin/lyrics/batch` | Start with `{"confirm":true,"revision":"…"}` or resume with `{"confirm":true,"resume":42}` using the previous job ID. Returns HTTP 202 and the new job ID. HTTP 409 means the selection is stale or a job is running |
| `DELETE /api/admin/lyrics/batch` | Request a stop. HTTP 202 means the worker received the request |
| `GET /api/admin/lyrics/batch/status` | Provider availability and the latest job, if any. The counters include `retry_at` in Unix milliseconds (zero outside a requested delay). `finished_at` is in Unix seconds |
