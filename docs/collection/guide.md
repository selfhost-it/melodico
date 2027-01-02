# Trying portable albums and audiobooks offline

Use a scratch folder and an audio file you created. The [format reference](README.md)
defines the fields and how readers choose between sources.

1. Create a folder called `Glass Harbour` and put a sample track inside it.
2. Copy the first JSON example from the reference to `Glass Harbour/melodico.json`.
   The filename is lowercase. Save it as UTF-8. The document describes one album.
   The JSON Schema is a separate file for checking documents of that type and version.
3. Change the title to `Glass Harbour at Dawn` and its source to `manual`. This tells
   a fresh installation to preserve the correction when tags change.
4. Keep your audio and metadata together when copying the folder. You can scan the copy
   read-only. Check the corrected title and verify that the track still gets its own title
   from the audio file.

The example omits optional fields. A complete export includes available track details,
relative filenames and fingerprints. Anyone with a copy can read them. Avoid online
validation services for personal collections.

## Keep the schema beside your tools

Save the [v1](schemas/album-v1.json) and [v2](schemas/album-v2.json) schemas with
these [partial](examples/partial.json), [album](examples/album.json),
[multiple-disc](examples/discs.json) and [compilation](examples/compilation.json)
examples. Preserve the `schemas` and `examples` subdirectories. The server bundles the
schemas. A third-party editor or validator needs its own local copies.

For example, open this directory in VS Code. In the workspace's `.vscode/settings.json`,
associate the v2 examples with a local schema and disable schema downloads.

```json
{
  "json.schemaDownload.enable": false,
  "json.schemas": [
    { "fileMatch": ["examples/audiobook*.json"], "url": "./schemas/audiobook-v1.json" },
    { "fileMatch": ["examples/partial.json"], "url": "./schemas/album-v1.json" },
    { "fileMatch": ["examples/album.json", "examples/discs.json", "examples/compilation.json"],
      "url": "./schemas/album-v2.json" }
  ]
}
```

This association belongs to the editor. Leave `$schema` out of `melodico.json`.
Check your editor's extensions and network settings separately.

With Python 3 and both `jsonschema` (4.26 or later) and `rfc3339-validator` already installed,
run this from the directory containing the two subdirectories. It works offline.
It checks each document against a known local schema and prints one line per file.

```sh
python3 - <<'PY'
from pathlib import Path
import json
from jsonschema import Draft202012Validator
import rfc3339_validator  # Required for checking date-time formats.
if Draft202012Validator.FORMAT_CHECKER.conforms("ZZ", "date-time"):
    raise RuntimeError("Enable RFC 3339 validation")

for path in sorted(Path("examples").glob("*.json")):
    data = json.loads(path.read_text(encoding="utf-8"))
    version = data["schemaVersion"]
    kind = data["type"]
    if type(version) is not int:
        raise ValueError(f"{path} $.schemaVersion expected an integer")
    if not isinstance(kind, str) or version not in {"album": (1, 2), "audiobook": (1,)}.get(kind, ()):
        raise ValueError("Select a supported type and version")
    schema = Path("schemas", f"{kind}-v{version}.json")
    validator = Draft202012Validator(json.loads(schema.read_text(encoding="utf-8")),
                                     format_checker=Draft202012Validator.FORMAT_CHECKER)
    for error in validator.iter_errors(data):
        raise ValueError(f"{path} {error.json_path}: {error.validator}")
    print(path, "OK")
PY
```

## From a sample to a folder

```text
Glass Harbour/
  melodico.json
  01.flac
  01.lrc
  cover.jpg
```

Start from the full album example to inspect field names. Replace all synthetic file
references and fingerprints before use. To try the sample without computing fingerprints,
use the partial example instead. A document needs `format`, `schemaVersion`, `type` and
`album`. Each track you include needs both a relative path (such as `CD2/01.flac`) and a
fingerprint. The scanner checks files, renames and ambiguous matches. Schema validation
alone cannot confirm that any referenced file exists or belongs to this edition.

The document limit is 4 MiB, 16 levels below the root and 200,000 values including
containers. A document can describe up to 10,000 tracks within these limits.
Use `cover.jpg` in the album folder. For multi-disc releases, keep it beside
the disc folders. The main artist's portrait and profile have their own settings
and share one [directory per artist](README.md#main-artist).

## Check the result and recover

Keep a separate copy before editing. Change a year to `"nineteen"` in the album
example to see a type error at `$.album.year.value`. Restore the integer `1996` and
validate again. Omitting an optional field is allowed. A misspelling like `titel` in
a track rejects the entire document. Python identifies the containing object, such as
`$.tracks[0]`. **Sync problems** identifies the field as `tracks[0].titel` or
`album.year.value`. Invalid JSON syntax must be fixed before validation.
A newer, unsupported version needs a compatible reader. Changing just the version number
can cause data loss. For either validation failure the server keeps prior valid values
or uses audio tags on the first scan.

Rescan the folder and compare the title and year with the album page. In Settings,
inspect any sync problems. Resolve different values field by field or cancel to keep
both versions. To revert an edit, restore your saved document and rescan. Resolve any
intervening local edits before writing. A different MusicBrainz release ID on replacement
audio needs confirmation before reusing the old edition's metadata. A missing ID alone
does not establish a change of edition.

A scan can read two v1 albums without converting either. With writable folder storage,
open one album or start playback of one of its tracks in a playlist to upgrade that
album to v2. Adding the playlist to the queue leaves both files alone. A Subsonic
client has to report current playback. Uploading listening history alone has no effect.
A second server using a read-only mount and Database can read the upgraded album if
it supports v2. Otherwise it reports an unsupported version and preserves the file.

### Change the main artist

A personal `artist.jpg` stays in the album folder. With metadata stored there,
`unassignedArtistPhoto` identifies the previous artist’s picture in that folder
by its SHA-256. A fresh server flags that file for review. A different picture
is eligible immediately on the next scan.

With metadata in Database, copying the folder alone can leave a new server
with no current document. It cannot infer a previous artist change from the
picture bytes. Before moving the album, either export the current metadata or
check that the picture matches the main artist in the files you are copying.

### Move artist profiles to shared folders

1. Back up the database and music. Run a full scan to read earlier album profiles
   and pictures. Resolve genuine differences first. Profiles with the same values
   and different sources agree. Among identical values a manual source takes
   precedence over Deezer, then tags.
2. In **Data storage**, choose **Music folder** for artist profiles and optionally
   artist photos. Each starts in **Database**. Include existing data to transfer
   earlier choices. To recover the links on a fresh server, also store album
   metadata in the music folder. Older documents without `artist.id` need a
   confirmed metadata save to add the link.
3. Check `.melodico/artists/<uuid>/artist.json` and, if available and enabled,
   `artist.jpg`. Ten albums by one main artist share a single directory. Album
   covers, guest credits and artist names on individual tracks stay independent.
   Existing album documents and pictures are left in place during transfer.
   New shared profiles and portraits normally use mode `0644`, with `0755`
   for new directories. Inherited ACLs and existing restrictions can limit
   access further. No existing directory is made public by the transfer.
4. Copy the albums and their hidden artist directories to the new music root.
   Include hidden files in backups. Scan and check the biography, genres and
   portrait. With a single album and no shared folder, only metadata present
   on that album can be recovered. Switching back to **Database** stops new
   writes and leaves existing files readable.

### Comparing copies

A valid shared profile takes precedence over older album copies. Without one,
the latest reliable `artist.updatedAt` selects between different album profiles.
The album and photo dates cannot break a tie. If dates are equal or missing,
**Sync problems** reports the affected artist once. Compare the `artist` sections
across the albums sharing that UUID, preserve both versions and correct the chosen
profile and its UTC date before scanning again. The scanner preserves the files.

If a shared document is missing, invalid or changed during a pending save, check
the UUID, permissions and contents. Preserve the external edit separately before
restoring the last known file. Scan again and retry the pending save. Unknown
formats are never silently converted.

Suppose the two discs of the example are replaced by a reissue. The old release ID
ends in `0001`. If the new release ID ends in `0003`, check the possible edition
change in Settings before reusing the original artwork or year, even when both
editions share the same release group. If either or both IDs are absent, matching
requires a unique candidate with compatible title, artist, album, disc, track number
and duration. An ambiguous match needs review.

### Review tracks after changing files

After editing tags or replacing recordings, scan the affected folder. Under
**Settings → Library management → Sync problems**, choose **Review tracks**
on the album. A matching title in a metadata search alone cannot identify
the recording. Expand a filename to compare saved data with the current
file and listen to the current track.

- Choose **Same recording** to keep corrections and imported metadata for
  that recording. The usual field rules still apply. The choice does not
  copy the displayed values into the audio tags.
- When disc or track numbers are missing or an artist credit includes
  additional names, check the suggested group. **Mark group as matching**
  selects the proposed matches. Choose **Decide later** on any exceptions.
  Check live versions, duplicate titles and conflicting positions individually.
- Choose **Different recording** to use the current tags without applying the
  previous recording’s corrections. Previous data remains separate in the
  database. Conflicting MusicBrainz identifiers can prevent reuse. Correct
  mistaken identifiers outside melodico and scan again before comparing.
- **Decide later** keeps that track open for review. Cancel to leave all
  choices unapplied. **Ignore** only silences the alert.

Save the choices after checking the number of reviewed tracks. With **Database**,
the album document stays unchanged. With **Music folder**, check the sync list
for any remaining conflicts or writes waiting for access. If the files change
during review, scan again and reopen the comparison. A pending album conflict
can prevent a metadata import until it is resolved.

### Check lyrics independently

Place timed lines in `CD1/01.lrc` or plain text in `CD1/01.txt` beside `CD1/01.flac`.
Both files work without a document. When both metadata and lyrics go to the album,
inspect `tracks[].lyrics` in the version 2 document. It can name the relative file in
`synced` or `plain`, record its `source` (`lrclib` or `manual`), its own UTC `updatedAt`,
and a lowercase hexadecimal `sha256` of the exact file bytes. A changed text file takes
precedence over the saved attribution. For timed lines, `durationMs` records the duration
of the audio when these lyrics were saved. A later recording can have a different duration.

A confirmed instrumental recording can carry `instrumental: true` without a text file.
A failed search has no portable marker. The document contains no lyric text or listener
information. Anyone who receives the folder can still read the text files and their names.

## Estimate the extra space

A local estimate compares only categories moving from the database to a library folder.
It reads the catalog, archived images and existing files. It never creates a test file
or contacts a provider. The units are files.

- Metadata counts one document per album, including an album with several discs.
- Covers count archived album images. Artist profiles and artist photos each count
  once per main artist.
- Lyrics count one transcript per recording. Confirmed instrumentals have no transcript.
  Missing lyrics include unsuccessful lookups. Neither group needs a text file.

Matching files and conflicts need no extra bytes because existing files stay in place.
Pending saves are separate from copies available only on the server. An inaccessible
folder can prevent an exact comparison. File sizes exclude filesystem overhead.

## Recover a collection

Keep the original folder layout, including disc subfolders, pictures, lyrics and
`melodico.json`. Make the collection readable by the new server, then choose
**Server settings → Library management → Scan now**. The scanner can read these
files offline on a read-only volume. Opening a track can display its local lyrics
without looking them up again. Choose **Database** for any category you want to
edit without writing to that volume. Existing files remain in place and the scanner
continues to read them.

On an existing server, the scan keeps accounts, playlists and ratings. If a file
changes the genre and disagrees with a local correction to the year, the genre
updates immediately. Listeners keep seeing the corrected year until an administrator
chooses which value to use. With Metadata set to Database, that choice changes
only the catalog. Review conflicts in **Library management → Sync problems**.

A collection contains no accounts, playlists, ratings or server configuration.
To move those records as well, use a [server backup](../backup.md).

## Share a collection between servers

Give the first server write access only to the folders you intend it to maintain.
Use a different service account or a read-only mount for the second server. Give
each installation a separate, writable data directory. On the second server leave
all destinations on **Database**. Both servers can read the same documents,
artwork and local lyrics. Only the first server needs write access to the media.
Back up each server separately. A database correction on one is invisible to
the other until you publish it to the collection.

1. Scan the shared album on both servers. Suppose its year in `melodico.json` is
   1976. On the second server start with an album whose genres have no local
   corrections or previous Deezer imports. With **Database** selected, preview
   a Deezer import after the initial scan. Choose an edition that changes the
   year to 1977 and leaves **Genres** unchanged. If the preview adds or replaces
   genres, choose another example. Confirm the import and take this server
   offline. The years illustrate the sequence. Use your actual values.
2. Back up the writable document. Set `album.year.value` to `1978` and
   `album.genres.value` to `["Chamber"]`. Even a single genre needs an array.
   Set each edited field's `source` to `manual`. Keep the album and track
   identifiers intact.
3. On the second server choose **Server settings → Library management → Scan now**.
   The new genre appears in the web player and Subsonic. The local year remains
   1977. Only the year needs a decision in **Sync problems**.
4. Choose **Compare and choose**. Cancel to leave the year open, or select 1978
   from the file and choose **Apply to the catalog**. Restart the second server.
   Its catalog retains the selection. The second server has written nothing to
   the shared folder and has no write waiting for that change.

## Try audiobooks

Save the [book schema](schemas/audiobook-v1.json) and both examples in the same
subdirectories as the album examples. Run the Python command above offline. Expect
`OK` for each example. Add `"note": "draft"` to the first chapter. The error
points to `$.files[0].chapters[0]` and reports `additionalProperties`. Remove
`note` and check again. In Settings look for
`files[0].chapters[0].note`.

- [North Pier](examples/audiobook.json) has one M4B with embedded chapters. The
  second chapter starts at 25,000 ms in both the book and its only file.
- [Isola di tè](examples/audiobook-files.json) has two recordings without embedded
  chapters. The second starts at 20,000 ms in the book and zero within B.mp3.

Use separate folders for the two books. For real files, start with an export to get
their own filenames, fingerprints and timings. You can also omit `files` entirely
to use the original order and chapter markers. Save each document as `melodico.json`
next to its recordings and cover. **Scan now** checks both configured libraries.
Check the title, authors and narrator. Jump to the second chapter in each book to verify both offsets.
Copying the folders preserves the two dates in the document even when the filesystem
assigns new dates. A new server starts without any of your listening history.
