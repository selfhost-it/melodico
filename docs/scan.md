# Library scan

The scanner (`crates/melodico-scanner`) keeps the library in the database in step with `music_dir`. It
only reads the music folder: it never writes, moves or deletes a file there.

## Walk

The scan walks `music_dir` in parallel (`jwalk`, one thread per core) and keeps the audio files by
extension, whatever their case: `flac`, `m4a`, `mp3`, `aac`, `opus`, `ogg`, `oga`, `wav`, `aif`,
`aiff`, `wv`, `ape`.

It skips:

- hidden files and folders, whose name starts with `.` (`.DS_Store`, `._01.flac`, `.Trash-1000`);
- the folders `@eaDir` (Synology thumbnails), `$RECYCLE.BIN` and `lost+found`;
- links to folders. A link to a file is followed: the track is the target file, at the link's path;
- names that are not UTF-8, with a warning in the log.

If a directory listing stops partway through, the scanner counts a read error and protects the
tracks under that directory, including entries it never saw. Other directories are still scanned
normally. Walk warnings retain relative names in the server log only.

## Changes

For each file the walk reads its size and modification time and compares them with the track at the same
path in the database. The files and tracks fall into four sets:

| Set | What | Read again |
| --- | --- | --- |
| Unchanged | Same path, size and time | No |
| Changed | Same path, another size or time; or a missing track back at its path | Fingerprint and tags |
| New | A path the database does not know | Fingerprint and tags |
| Missing | A track present until now whose file is gone | No |

Migration `0049_replay_gain_rescan` marks existing tracks as changed. The next full scan reads their
tags once to pick up ReplayGain, keeping track ids, ratings and Deezer imports.

## Tags

Each new or changed file is read with lofty (`crates/melodico-scanner/src/tags.rs`). The tags are trimmed,
empty values are left out, and they are saved as `tracks.file_tags` (JSON). Text values are limited
to 1,024 UTF-8 bytes each and multi-value fields to 64 values.

| Field | From |
| --- | --- |
| `title` | `TITLE` |
| `artists` | The values of the multi-value `ARTISTS`, else those of `ARTIST`; split later |
| `album_artists`, `album` | `ALBUMARTIST`, `ALBUM` |
| `track`, `track_total`, `disc`, `disc_total` | Number and total tags, or a `3/12` value |
| `date`, `year` | The recording date, else the year or release date, as written; the year is its first four digits |
| `genres` | Every `GENRE` value; split later |
| `compilation` | `TCMP`, `cpil` or `COMPILATION` set to 1 |
| `musicbrainz` | Recording, track, release, release group, artist and album artist ids |
| `replay_gain` | `REPLAYGAIN_TRACK_GAIN`, `REPLAYGAIN_TRACK_PEAK`, `REPLAYGAIN_ALBUM_GAIN` and `REPLAYGAIN_ALBUM_PEAK` from ID3v2 TXXX (MP3, WAV, AIFF), iTunes freeform tags (AAC and ALAC in MP4), Vorbis comments (FLAC, Vorbis, Opus) or APE tags (WavPack, APE) |

For each missing or invalid gain, the scanner tries the corresponding `R128_TRACK_GAIN` or
`R128_ALBUM_GAIN` in Vorbis comments, common in Opus files. It divides the signed integer by 256
and adds 5 dB to convert from −23 to −18 LUFS. It drops each invalid value independently, including
non-finite numbers, gains outside −60 to +60 dB and peaks at or below zero or above 10. Only valid
values go into `replay_gain`. If none remain, the scanner omits the object.

The pictures of a file are not read with its tags, which would hold each of them in memory: only the choice
of a cover reads one (see "Covers"). `tracks.has_embedded_cover` is no longer filled: it is 0 for the tracks
read since, and nothing reads it.

The audio properties come from lofty: duration, bitrate, sample rate, bit depth, channels, codec and
container. When lofty gives no duration, sample rate or channels, symphonia reads the container (FLAC,
MP3, AAC, MP4, Ogg, WAV, AIFF). A file still without a duration is an error.

Without a title tag the title comes from the file name: `01 - Pioggia` and `02. Vento` give the part
after the number, `Lena Varo - Neve` the part after the artist. Any other name stays whole, without its
extension, for Deezer matching later.

A file that cannot be read (an empty or corrupt file, or one the server may not open) is logged and
counted in `failed`; the scan continues. A failed read creates no new track. An existing track keeps its previous
data if the scanner cannot read the changed file. A folder that cannot be read counts as a failure too.

## Albums

An album is a folder (`crates/melodico-scanner/src/folders.rs`):

- a subfolder whose name matches `^(cd|disc|disk|disco|disque)[\s._-]*\d+` in any case (`CD1`,
  `Disc 2`, `Disco 2 - Bonus`) is a disc: its files belong to the album of the parent folder, and
  a track without a disc tag takes the number of its folder;
- every other folder with audio files is an album, even one of loose singles (`Download`), and a
  folder inside an album folder is an album of its own. Albums are never split by tags.

After the writes of each batch, in the same transaction, the scan brings up to date the albums whose
tracks changed, from their present tracks (`crates/melodico-scanner/src/refresh/album.rs`):

| Value | From |
| --- | --- |
| Title | The most frequent `ALBUM` tag, else the folder name without a leading year (`2024 – Neon Tide` gives "Neon Tide") |
| Year | The most frequent year |
| Artist | See below |
| `track_count`, `disc_count`, `duration_ms`, `total_size` | The present tracks: their number, their discs (a track without a disc number is on disc 1), the sum of their durations and file sizes |
| Genre | The most frequent main genre (`genre_primary_id`, `album_genres.is_primary`); every genre of the tracks goes to `album_genres` |
| `format_summary` | `FLAC 24/96` when every track has that codec, bit depth and sample rate; `MP3 320` for lossy tracks of one codec, with their mean bitrate; `mixed` when the tracks differ, a code the web app shows as "Misto" or "Mixed" |

On a tie the value of the first track (by disc, track number, path) wins. The values the files give go
to `albums.file_values`; a value in `override_values` (a Deezer import, an edit) wins in the columns.
After a Deezer import the album artist is Deezer's (`override_values.album_artist_id`).
The artist in `file_values` stays the one of the tags: a track whose artists come from an import
counts with the main artist of its tags.

The artist of an album, one for each album, so collaborations never make another album:

1. the `ALBUMARTIST` most tracks give, split as `ARTIST` is (its main artist);
2. else, unless a track is flagged as part of a compilation (`is_compilation`), the most frequent main
   artist if it has at least half of the tracks (exactly half is enough);
3. else the special artist "Various Artists": its normalized name is `various artists`, its name never
   changes, and the web app shows it in the language of the user, "Artisti vari" in Italian
   (`artistName` in `web/src/lib/i18n/names.ts`). An `ALBUMARTIST` "Various Artists" is that artist.

Guests are linked only through `track_artists` with role `featured`.

## Covers

After its writes the scan chooses the cover of each album whose tracks changed, and of each album
in its scope whose folder image changed since the cover was last chosen: added, removed, renamed or
rewritten in place. A partial scan reads each candidate album once. It combines the IDs found
through the folder path index with the IDs of albums refreshed by the writes. This includes a
parent album when only a disc folder was scanned, even on a retry after cancellation when
the disc's tracks are already up to date.

The album keeps a stamp of its folder image in `file_values` (`cover_stamp`: its
name, size, and modification and change times to the nanosecond, or `none`); the scan compares it
with the file. An album without a stamp, as after a scan by a version without covers or a scan
stopped before its covers, gets its cover at the next scan. The first of these is the cover
(`crates/melodico-scanner/src/covers.rs`):

1. the Deezer cover, when an import brought it and the user chose it: the import writes it
   in `override_values` (`cover_source` `deezer`, `cover_ref` the Deezer album id, `cover_hash` the SHA-256 of the image),
   and the scan keeps it;
2. an image in the album folder named `cover`, `folder` or `front`, with the extension `.jpg`,
   `.jpeg`, `.png` or `.webp`, in any case. With several, the first name of that list wins, then the
   first extension. Images in disc folders do not count;
3. the picture embedded in the first track (by disc, track number, path): its front cover, else its
   first picture (MP4 pictures have no type; APE and WavPack pictures are read from their APE tag). The
   file is opened whenever the folder has no image: the database does not say which files hold a picture;
4. none: the web app shows a placeholder.

The album keeps the source (`cover_source`: `deezer`, `folder`, `embedded` or `none`), the
reference (`cover_ref`: the image or the track, relative to the music folder, or the Deezer album id),
the SHA-256 hash of the image (`cover_hash`) and its dominant color (`dominant_color`, `#rrggbb`;
see [images.md](images.md#dominant-color)). What the files give is also kept in
`file_values`, so "Undo Deezer import" can bring it back. An image larger than 32 MiB, or one that
does not decode, is not a cover: the next level is tried. The same goes for a file or a folder the system
cannot read at that moment (an error of the disk or of the network share, a missing permission), but not for
good: if no other level gives a cover the album keeps the one it had, and without a stamp it gets another
choice at the next scan. A scan whose albums give the same cover as before writes nothing.

Versions before 0.1.0-rc.17 kept the outcome of such an error. Migration `0051_cover_rescan` removes the stamp
of the albums without a cover, and of those that show an embedded picture although their folder has an
image: the next full scan chooses their cover again.

## Artists

Each track has a main artist and guests (`crates/melodico-scanner/src/credits.rs`):

- several `artists` values (a multi-value `ARTISTS`) are used as they are: the first is the main
  artist, the others are guests;
- a single value is split on ` feat. `, ` feat `, ` ft. `, ` ft `, ` featuring ` (any case), `;`
  and a slash between spaces (` / `): the first part is the main artist, the others are guests. `AC/DC`
  stays whole, and `&`, `,`, ` x `, ` e `, ` and ` never split, since band names hold them
  (`Simon & Garfunkel`, `Earth, Wind & Fire`);
- a bracket of the title that starts with a feat. word, `(feat. X)` or `[feat. X]`, adds X to the
  guests. The title shown loses that bracket (the web app shows the guests as "con X" / "with X");
  `file_tags` keeps the title as written.

The links are `track_artists`: the main artist with role `primary` at position 0, the guests with role
`featured` after it. An artist is one row per normalized name (NFKC, lower case, runs of white space as
one space), so `Élodie` written composed or decomposed is one artist. Each link keeps the spelling of its
track (`track_artists.name`); the artist is shown in the spelling most of its present tracks give, the
first in alphabetical order on a tie.

The lists sort artists, albums and tracks by a sort key (`sort_name`, `sort_title`;
`melodico_core::search::sort_key`): the name folded as search folds it (lower case, without
accents, so "Élodie" sorts under E), with a leading `#` when it does not start with a letter from a to
z, so those names come first, where the alphabetical index of the web app puts them. Migration 0024
marks the sort keys of an existing library for rewriting at startup; a start stopped or failed before the
end writes them at the following one.

## Genres

Genres are tags, never a fixed list (`crates/melodico-scanner/src/genres.rs`). Every `GENRE` value
is split on `;`, `,` and `/` and trimmed; `&` never splits, so `R&B` and `Drum & Bass` stay whole. The
first genre of a track is its main genre (`track_genres.position` 0). A genre is one row per normalized
name, as an artist is; each link keeps its spelling (`track_genres.name`), and the genre is shown in the
spelling most of its present tracks give.

## Counts and orphans

In the same refresh the scan counts, for each artist the writes touched, the albums it is the
artist of that have present tracks (`artists.album_count`), the present tracks on those albums or
credited to it as a main artist (counted once in `track_count`) and those it is a guest on
(`featured_count`). An album without present tracks keeps its values and counts zero.

An artist or a genre that no link and no album refers to any more is deleted, in the same transaction.
An artist a user rated or saved as a favourite stays, and so does an artist or a genre that a rule of a
[smart playlist](smart-playlists.md) names. A missing track keeps its links, so its artists and
genres stay until the purge deletes it; after the purge the scan deletes every artist and genre left
orphan.

A scan that finds no change writes nothing: it touches no row, so nothing is refreshed.

## Identity

A track keeps its id, and with it ratings, plays, favorites and imported values, while its file changes
or moves. The rules, in order:

1. Present track with the same path, size and time. No further read is needed.
2. Changed file or missing track back at the same path. The scanner reads the fingerprint and tags
   again and keeps the id.
3. A new path whose fingerprint equals that of a missing track: a move, the id stays.
4. A move and a change in the same scan: a new file and a track missing since this scan pair when the
   duration is within 1 s and the normalized title (lower case, single spaces), the main artist and the
   codec are equal. The title is the one the file gives (its tag, or else its name), not one imported
   later.
5. Otherwise: a new track.

The fingerprint is the file size and the xxh3-128 hash of three blocks of up to 32 KiB at 25%, 50% and 75% of
the file (`<size>:<hash>`). A change to the tags at the head or the tail keeps it only if the file keeps its
size, as when the new tags fit in the padding of the old ones: a tag that changes the size of the file changes
the fingerprint too. Rule 3 also matches tracks missing since earlier scans; rule 4 only those missing since
this one.

On a changed or moved track the scan writes the file values again, except the fields the owner
imported (`override_values`): its artists too stay those of the import (`override_values.artists`), and
an album with imported genres (`override_values.genres`) keeps them in `album_genres`.

**Albums follow their tracks.** An album is a folder. When more than half of an album's tracks
move to the same folder, and that folder has no album yet, the album moves with them and keeps its id.
The tracks it left behind join the album of their own folder.

## Missing tracks

A track whose file is gone gets `missing_since` and is hidden. If its file comes back at the same path
or matches by fingerprint elsewhere, the track is present again with all its data. After `scan.missing_days` days (setting,
365 by default) the next full scan deletes it, with the ratings, favorites and plays of every user: a
file that comes back later is a new track, with a new id. Albums left without tracks and folders left
without albums, tracks or subfolders go with it.

Admins with Music access can open **Settings → Library management → Library health → Missing**
to see each missing path, when it disappeared and its earliest cleanup time. The date uses the
current retention setting, even for an absence that started before the setting changed. With
zero days, cleanup can happen during the same full scan. Until cleanup, a playlist may still
list an unavailable entry. The separate warning about a refused scan means that scan stopped
before it could mark new absences. Reading the report never starts or confirms a scan.

A track stays past its days while its file may be back:

- A partial scan deletes no track: it does not look for those outside its folders.
- A full scan keeps the tracks whose file it found, even if it stopped before it wrote them or could
  not read their tags. A later scan brings them back.
- A full scan that cannot list a folder, reach a file or fingerprint a new one deletes no track: any of
  them may be there under a new name. The server log includes the relative path when available. A
  folder that the server can never read, such as the recycle bin of a NAS, holds back every deletion
  until the server can read it or it leaves the music folder.

## Unmounted folder

Before it marks any track missing, the scan stops without touching anything when:

- `music_dir` does not exist or cannot be read (`missing`);
- `music_dir` has no audio file (`empty`);
- more than 25% of the tracks present until now would go missing, after moves are matched
  (`too_many_missing`).

The scan sends admins a `library.unmounted` event with the reason, the number of tracks that would
disappear and the number previously present. Check the disk or network mount first. If the folder
is unavailable, reconnect it and choose **Scan now**. An unreadable path gives no evidence that
its tracks are missing. A successful full music scan sends `library.mounted`.

If you removed the files yourself, use the confirmation in the warning. Review the counts and the
recovery period before continuing. The server scans both configured libraries again. Only the
chosen library can bypass its guard, once, for the same reason and counts. A larger loss or a
different reason stops that library again. If recovery is set to zero days, a clean full scan can
delete the missing tracks immediately.

Settings → Library keeps the time and result of the last full scan across restarts. A scan of
one folder or a watcher update leaves that result in place. If both libraries stop, each has its
own reason and counts. Scans recorded before the server started saving these counts still have
their time and result. Run a full scan to get the details.

A partial scan (below) applies the same rules to the whole library: the tracks outside its folders
count as found, and a music folder with nothing in it at all is `empty`. In one read transaction
the scanner loads only the paths in scope, the total track count and the IDs of all previously
missing tracks. The latter can reappear in a different folder. The total minus those IDs gives the
number of tracks present before the scan. The path index matches each folder exactly and its
descendants from `folder/` inclusive to `folder0` exclusive in binary order. A full scan still reads
the tracks in one pass.

## Batches

The files are read on a pool of worker threads (`rayon`), two per core and at most 8: they mostly wait for
the disk, which on a NAS is slow. Each batch of 500 files (`BATCH`) is read in parallel, then written by
the single writer connection in one transaction. The covers are chosen on a pool of 3 threads of their own,
as many as the images a scan may decode at once.

New files are fingerprinted ahead of the writes only when some track is missing, since only then can a
new file be a move. Otherwise, as in a first scan, the scanner computes the fingerprint in the same batch
as it reads the tags.

In memory a scan keeps the paths with their size and time (the walk, and the tracks of the database by
path), and one batch at a time.
## The scan job

A scan runs as the background job `scan` (`crates/melodico-scanner/src/job.rs`), one at a time:

- **full** scans both configured roots, music first and then audiobooks. A refusal for one root can
  leave the other updated. Users with `start_scan`, the scheduler and server startup can trigger it.
- **partial**: some folders of the music folder, given as `{"folders": ["Artist/Album"]}` in the
  parameters of the job (`Jobs::start_with`). The file watcher starts it (`triggered_by` is
  `watcher`), or a user requests a folder scan. Only the tracks under those folders can be changed, added or go missing; a folder that
  no longer exists holds no file, so its tracks go missing. A folder inside another one of the list is
  walked once; a folder that the full walk would skip (hidden, `@eaDir`, under a link) holds no file.
  The audiobook watcher uses `"audiobooks": true` to scan only audiobook folders.

With only `audiobooks_dir` configured, a full scan runs for audiobooks alone. Without either root
the job fails with "no music folder: set music_dir in the configuration".

### When it runs

- every day at 04:00, a full scan: the setting `schedule.scan` changes the time
  ([architecture.md](architecture.md#jobs), [settings.md](settings.md)); if a partial scan of
  the file watcher is running then, the full scan starts at the first check after it ends;
- at start, a full scan only if none ever ended well or the last one that did is older than 24 hours;
  a scan that failed or was cancelled does not count, nor does a partial scan;
- when a user with `start_scan` asks ("Scan now", `POST /api/library/scan`);
- when a user with `start_scan` requests a partial scan with `POST /api/library/scan` and
  `{"folder": …}`. In the web app, admins open a music folder under Settings → Library management
  → Folders and choose "Rescan folder". The scan is recorded as `user:<id>:folder`.
  Like a watcher scan, it does not count as a full scan at startup. A scheduled scan waits for it.
- after a change in the music folder, a partial scan of the folders that changed (the file watcher,
  below).

### File watcher

With a `music_dir`, the server watches the music folder and every folder under it (inotify on Linux,
the `notify` crate):

- each change maps to its album folder: the folder of a file, the parent of a disc folder
  (`CD1`, `Disc 2`), a folder that was removed; hidden files and the folders the walk skips are
  ignored. A deleted image can look like a removed folder. For a recognized cover name the
  scanner also checks the parent album's image without walking the parent's tracks;
- 2 seconds after the last change, a partial scan of the album folders that changed starts (trigger
  `watcher`); if a scan is running, it tries again 2 seconds later;
- the setting `scan.watch` (JSON `true` or `false`, default `true`) turns it off; it is read at
  start, so a change applies after a restart;
- Linux limits the folders a user can watch (`fs.inotify.max_user_watches`). Past the limit, at start
  or later, the server logs a warning with the command that raises it,
  `sudo sysctl fs.inotify.max_user_watches=524288`, and turns the watcher off until the next start;
- network shares (NFS, SMB) send no change events from other machines: there the nightly scan finds
  the changes;
- every 5 seconds the server looks at the music folder itself. When its disk is unmounted, or was not
  mounted at the start, the watcher waits. Once the disk is back it watches the folder again, without a
  restart, and a scan of the whole folder finds what changed meanwhile. A successful recheck clears
  the active warning for that root only. Settings still shows the historical full scan. If setting up the watches
  fails temporarily, the next check tries again. After a disk mounted on a folder inside it comes
  back, restart the server. With Docker restart the container in any case
  ([deployment/docker.md](deployment/docker.md#music-on-a-network-share)).

The settings page shows what the watcher does now (`watcher` in `GET /api/server/info`,
[settings.md](settings.md#server-information)): starting, running, waiting for a folder that is missing
or empty, off by the setting, or failed.

The nightly scan and "Scan now" always request a full scan.

### Progress

For music, each file counts two steps: found by the walk, then done (unchanged, or read and written). Until the walk
ends a full scan uses the `files` counter of the last successful full scan as an estimate. Without
that estimate, including for partial scans, the progress stays at 0% until the walk ends. Music
progress reaches 100% when the music scan ends, before any audiobook scan. It goes to the
clients as `job.progress` (at most 4 a second,
[architecture.md](architecture.md#events)) with these counters:

| Counter | What |
| --- | --- |
| `files` | Audio files the walk found so far |
| `files_done` | Files done so far, unchanged or read and written: the setup wizard shows "X di Y file" with `files` |
| `albums_added` | Albums created ("3 nuovi album trovati" / "3 new albums found") |
| `tracks_added` | New tracks |
| `tracks_changed` | Tracks read again at their path, or found at another path |
| `tracks_removed` | Tracks that went missing |

### Stopping

Cancelling the job stops the scan at the next batch boundary, or during the walk. Each batch is written
in one transaction, with the albums, artists and genres it touched brought up to date, and the end of the
scan still runs (orphans are deleted). The files not read yet are left as they were: the next scan finds
them unchanged, changed or new, as if this one had not run. A track found at a new path but not written,
after a stop or because its file cannot be read, stays in its album, even when the album already took its
new folder, so the album keeps its id and data. The covers come last and stop too, between chunks of 64
albums: the albums left lose their stamp, so the next scan chooses their cover.
The job ends `cancelled`.

### API

| Route | Who | What |
| --- | --- | --- |
| `GET /api/library/scan` | Signed in | `running` and `last` give the current job and the most recently finished job, or `null`. Admins also get `last_full` when available and `missing_days` for music. |
| `POST /api/library/scan` | Permission `start_scan` | Starts a full scan, or with `{"folder": path}` a partial scan of a music subfolder (an empty path or the music root starts a full scan): 202 with `{"job_id": …}`, or 409 `job_running`; `path` as in `GET /api/folders` ([library-api.md](library-api.md#folders)): 400 `invalid_path`, 404 `not_found` |
| `DELETE /api/library/scan` | Permission `start_scan` | Stops the running scan: 202, or 404 `not_found` when none runs |

Each run holds `id`, `partial`, `state` (`running`, `done`, `failed`, `cancelled`), `percent`,
`counters` (above), `error` (details for admins only), `started_at` and `finished_at` (Unix
seconds). Starting and stopping require `start_scan` (403 `forbidden_permission`,
[permissions.md](permissions.md)).

On a failed scan, admins can receive `music_refusal` and `audiobooks_refusal`. Each holds
`reason` (`missing`, `empty` or `too_many_missing`), `known` and `missing`. The two counts refer
to music tracks or audiobook files. `partial_refusals` lists the latest partial refusal for
each library since the last full scan, newest first (at most two runs, omitted if empty).
A successful scan of another folder does not clear a warning. Use the first job ID with a
refusal for that library, falling back to the refusal in `last_full`. To confirm music
removal, send the ID and the displayed recovery period, for example
`{"job_id": 42, "missing_days": 365}`, to `POST /api/admin/library/confirm-removal`.
For audiobooks, send `{"job_id": 42}` to `POST /api/admin/audiobooks/confirm-removal`.

- 202 returns the new full scan's `job_id`. Approval lives only in that job.
- 409 `job_running` or `stale_scan` means a scan is running or the warning or recovery period
  has changed. An unreadable root or zero missing files cannot be confirmed this way.
- 403 `forbidden` means the caller is not an admin.

For older clients, a POST without a body returns 204 and approves the next full scan of that
library without starting it. A partial scan leaves this pending confirmation alone.

The metrics `melodico_scan_duration_seconds` and `melodico_scan_tracks_total` count successful music scans ([metrics.md](metrics.md)).

## Audiobook catalog

Set `audiobooks_dir` to a separate read-only library root. The scanner accepts the music file
extensions above plus `.m4b`. A full scan also discovers that root,
and its [file watcher](#file-watcher) queues a scan limited to the changed audiobook folders. The
configured `ffprobe_path` reads additional metadata from the files. The scanner releases the
probe output after extracting playback properties, book tags and chapter markers. Cancellation
is checked between files, including inside large books. A book is a folder, with its
audio files ordered by disc, track number, and natural file name. A file numbered zero comes first
within its disc. CUE sheets and Audible DRM containers are outside the catalog.

Every scan still checks that ffprobe starts. Unchanged audio files can reuse the previous
analysis at the same path. The scanner compares the file size, device, inode, modification
and change times including nanoseconds, analysis format version and ffprobe version output.
It reopens each file for reading and always checks cover art separately. A moved file, a
missing or invalid analysis, or a change time without a fractional part needs a full read.
Even if the saved analysis contains invalid UTF-8, only the affected file needs a fresh
probe. The first scan after upgrading from a version without saved analysis fills the cache.
As with other metadata-based shortcuts, a filesystem that conceals changes to all of
these attributes can delay detection until one of them changes.

A scan updates the file values of authors, year and synopsis. Imported values still take precedence.
The scanner uses the file authors for identity checks when tags change.

For each book the scanner chooses a folder image or the first file's embedded picture using the
[album cover rules](#covers). It saves the image's dominant color (`#rrggbb`) alongside its source,
reference and hash. A rescan clears the color if the cover disappears. Existing books gain their
colors on the next full scan.

The scanner matches each folder by its sorted file fingerprints, counting repeated fingerprints
separately. Unchanged copies keep their IDs first. Among the remaining books, a unique match
follows a move even when two books swap paths. Within a matched book, a file keeps its ID by
path first, then by fingerprint with the same file name, then by fingerprint alone. Ties use the
previous playback order, and each ID can be claimed only once. The same matches determine
the missing-file count and the IDs saved to the catalog. Updating tags on
a single file keeps its ID when its path, title, author and duration still agree. Confirmed
removals hide the book and keep its identity available if the files return. A root that cannot be
read is protected from updates, and an empty catalog or a scan that would lose more than a quarter
of the known files needs confirmation. If a file in a book cannot be read, that book is left as it was.

The scan commits the entire catalog in one transaction. With the same file IDs in the same
order it updates only changed files and chapters. A change to the ID sequence rebuilds that
book's files and chapters using the matched IDs. Chapter timing or duration changes realign
the chapters of saved positions and bookmarks without recording a new play. The positions
themselves stay as saved. When some files of a book go missing, a position can lie past the
end of what is left. The web app and the Subsonic apps then get the end of the book. Resuming
from that end, or deleting it from an app, leaves the saved position alone. Listening from
another point moves it as usual. A browser that plays the book during the scan saves its place
[in the file](streaming.md#audiobook-playback), which stays right on the new times.

Once the files are back everything is where it was: positions, bookmarks, rating and favorite. A
hidden book is recognized by the files it had when it disappeared: all of them in any folder, or
some of them in its own, as when they went missing in more than one scan. Without any of these
files, a book in that folder is a new one.

The scanner never marks a book finished, however short it becomes. Listeners who finished it
keep that status, including automatic completion near the end. A book that grows is in progress
again for those whose place is no longer near its end. A change to just the cover or the title
leaves playback positions untouched.

MP4 audiobook containers and MP3 files can contain embedded chapters. Otherwise each file contributes
one chapter, using its tagged title when available. Chapter start and end are milliseconds from the
beginning of the book, and each chapter also records its start within the underlying file to support
seeking.

The guard publishes `audiobooks.unmounted` to admins. The [confirmation API](#api) counts audio
files, so a single book may account for several losses. Missing books have no automatic expiry.
The recovery period for music applies only to music tracks.

## Music library health

### Possible copies of the same file

In **Settings → Library management → Library health → Copies of the same file**, admins with
Music access can inspect groups of present tracks with the same stored fingerprint. Expand a
group to compare the albums, paths, durations and formats. Opening the report does not reread or
change music files. A moved track keeps its identity under the usual matching rules. A missing
track does not count towards a group.

A fingerprint matches the file size and samples up to 32 KiB at 25%, 50% and 75% of the file.
The leading tag can differ without changing any of those bytes. Conversely, changing tags can
alter the size or sample offsets and prevent a match. No acoustic comparison is made. Do not rely
on this report to find the same recording from different discs or to establish byte equality.

### Incomplete albums

In **Settings → Library management → Library health → Incomplete albums**, music administrators
can inspect gaps in a disc or track sequence. Open an album to check the files, or accept
the current gaps for the whole album. If a later scan finds different gaps, the album appears
again. The action changes neither the files nor their tags.

The report groups present tracks by their catalog album and reads only the stored file tags.
The album name must be consistent. Each disc needs a reliable track total with at least half
of its tracks present. When a disc total is given, at least half the discs must be present.
Numbers must be positive and at most 200. Conflicting totals, repeated positions on the same
disc and ambiguous continuous numbering across discs suppress a warning. A missing disc
requires a declared disc total. Display overrides and online metadata have no effect.

`GET /api/admin/library/health/incomplete` returns the total and an album page. Pass the
returned `next` as `cursor` and use `limit` from 1 to 100. Each gap includes `first` and
`last` inclusive. A null `disc` denotes a range of entire discs. Otherwise the range refers
to tracks on that disc. Send the displayed `signature` in a JSON object to
`POST /api/admin/library/health/incomplete/{id}/accept`. If the result has changed, the
server returns 409 and the report needs refreshing.
