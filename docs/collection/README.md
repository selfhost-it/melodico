# Portable collection format

This is the reference for versions 1 and 2 of `melodico.json`. The [offline guide](guide.md) walks
through an example. The contract describes what the files carry between servers. Keep a
[backup](../backup.md) of server data as well.

## One work per folder

A music folder is one album. Put one UTF-8 JSON document called `melodico.json` in its root,
including for a compilation or an album with several discs. A folder such as `CD2` belongs
to its parent album. An audiobook has its own document in its book folder. Covers, artist
pictures and lyrics are separate files. The audio files and their tags stay untouched.

The document identifies its own format (`format` is `melodico`), integer `schemaVersion` and
`type`. Validate it against the local JSON Schema for that version and type. Each version
defines a closed set of properties at every level. Third-party tools can keep a local copy of
the published schemas. Documents carry no schema URL. Readers must never fetch a schema,
follow remote references or request provider data during validation or import.

## Reading and writing

A scan reads valid files offline even on a read-only share. An administrator chooses the
destination of new data independently for album metadata, covers, artist profiles, artist photos and lyrics, and for book
metadata and images. **Database** keeps changes in internal storage. Selecting the library
folder allows writes for that category. Access to a library alone gives no right to edit it.

| Question | Rule |
| --- | --- |
| What does a new server recover? | The supported metadata in the folder, the referenced files that are present and the original audio tags. SQLite indexes the result for the web app and Subsonic. |
| What stays on the server? | Accounts, settings, edits saved only internally, unresolved versions, listening history, ratings, playlists, bookmarks, book progress, keys and caches. Back up the database, master key and internal files separately. |
| What happens when folder storage is enabled? | Choose future changes only or export existing data after reviewing counts and space needed. |
| What happens when it is turned off? | Existing files stay in place and remain readable. Subsequent changes stay internal. A scan cannot undo a newer internal correction with an unchanged file. |
| What if a file disappears? | Retain its metadata internally. An administrator can restore the document, keep the data internally or revert to original tags. Keeping it internally postpones creation until the next explicit edit with folder storage enabled. |

### Values and provenance

Resolve each field independently. Use the document first, then an enrichment in the database,
then the original tags. For example, this partial album document supplies only the title.
An imported year in the database and genres in the audio tags can fill the other fields.

```json
{
  "format": "melodico",
  "schemaVersion": 1,
  "type": "album",
  "album": {
    "title": { "value": "Glass Harbour", "source": "tags" }
  }
}
```

A writer includes every available supported field, including track fields derived only
from tags. Each value carries its source. For the same album after a lookup and an edit,
the album fields might be the following fragment.

```json
{
  "title": { "value": "Glass Harbour", "source": "tags" },
  "year": { "value": 1996, "source": "deezer" },
  "genres": { "value": ["Ambient"], "source": "manual" }
}
```

A changed audio tag updates only values derived from tags. An external edit that changes
a value without changing its declared origin counts as manual when the server has the
prior document for comparison. On first import the reader honors the declared origins.
Undoing a Deezer import removes only values still attributable to that import.

Each component has its own UTC `updatedAt` timestamp. Album metadata, individual tracks,
artist profile, artist photo, cover and lyrics can change independently. For older albums that include a profile or photo, prefer the latest reliable update
for that component. Conflicting values without comparable dates need an administrator's
decision. Copying, scanning, moving or converting a document preserves these dates.

### Matching files

A track carries its path relative to the album root and the scanner's fingerprint.
The fingerprint is the decimal file size, a colon and the 32 lowercase hexadecimal digits
of XXH3-128 over three concatenated samples. Read up to 32768 bytes starting at each of
the offsets floor(size × n / 4) for n = 1, 2 and 3. Tag edits can change the fingerprint.
A missing path with exactly one matching fingerprint can be reassociated after a rename.

For a replacement recording, check title, artist, album, disc, track number and duration.
Require a unique match. Different MusicBrainz release IDs signal a possible change of
edition, even if the release group is the same. Preserve the old document and ask the
administrator before reusing edition-specific data. A missing ID alone is inconclusive.
A duration change beyond about one second can put synchronized lyrics out of step.

## Conflicts and shared folders

Give only one server write access to a shared collection. Mount the share read-only on
the others and select **Database** for their destinations. They can still scan the files
and save local corrections. There is no coordination between simultaneous writers.

If a requested write fails, keep the change internally and show the administrator the
pending item in Settings. Retry after a permission recheck or a nightly scan. Check the
destination and original file again before writing. If the file changed meanwhile,
preserve both versions. During a conflict the web app and Subsonic retain the previous
visible values. The administrator can choose field by field or choose all values from
one version. Cancelling leaves the conflict open. Ignoring an alert never authorizes a write.

For internal storage, apply unrelated external changes and flag only fields where a local
correction and a changed file disagree. Resolve those differences internally. A read-only
server never needs to modify the shared files.

## Compatibility

| Input | Result |
| --- | --- |
| Omitted optional property | Resolve the missing value from the next source. |
| Unknown property or invalid value, including in a track | Reject the entire document. Report the offending field in Settings. |
| Unsupported future version | Leave it intact and report an incompatible version. Do not interpret familiar fields. |
| Supported older version | Read using its own schema. Convert progressively when eligible. |

After a failed validation keep the last valid metadata, or use tags on first import.
Continue scanning other folders. Correcting a document allows normal import on the next scan.

An older document can be upgraded when someone opens the album detail page or playback of
one of its tracks starts, including from a playlist. For Subsonic, only a now-playing report
(`scrobble` with `submission=false`) counts. A client that submits only listening history,
even a batch of offline plays, triggers no conversion. Search, previews, queuing, preloading,
stream requests, startup and scanning alone leave the format unchanged.

Convert only a valid older document in a writable folder selected for metadata, with no
unresolved conflict. Validate the result and preserve the original on failure. A format
change leaves the other albums alone. Older servers on the share might now encounter an
unsupported future version. See [privacy](../privacy.md) before sharing a folder.

## Album fields

The [version 1 schema](schemas/album-v1.json) describes the base document.
[Version 2](schemas/album-v2.json) adds an optional main artist profile. Upgrading a v1
album preserves all existing properties and changes `schemaVersion` to 2. Readers select
the schema **before** interpreting any album fields.

| Property | Meaning |
| --- | --- |
| `album` | Required object. Title, ordered artists, release date (year, month or day precision), year, genres, label, compilation flag, disc count, UPC and provider identifiers are optional. |
| `tracks` | Ordered tracks. Each needs a relative `path` and `fingerprint`. Duration is in milliseconds. Disc and track numbers start at one. Artists and guests are separate ordered lists. |
| `musicBrainzRelease`, `musicBrainzReleaseGroup` | A particular edition and the family of related editions. Individual tracks can identify their recording and release track separately. |
| `artist` | Main artist metadata and an optional `photo` reference. Track credits stay with the track. |
| `cover`, `artist.photo` | Relative image path and optional component timestamp. |
| `tracks[].lyrics` | Optional `synced` and `plain` paths, instrumental flag and component timestamp. Version 2 also supports source, SHA-256 of the text file and the recording duration for timing checks. See [the guide](guide.md#check-lyrics-independently). |

Descriptive fields use a `value` with a `source` such as `tags`, `manual` or `deezer`.
File references, fingerprints, measurements and timestamps describe the file or component directly.
Relative paths use forward slashes within this folder. Never traverse parent directories or follow
links outside the collection. All [example files](guide.md) are synthetic.

Each track can also carry ReplayGain fields `trackGain` and `albumGain` (decibels)
and `trackPeak` and `albumPeak` (linear peak values). Each measurement retains its source.

### Main artist

New album documents use `artist.id` to reference a shared directory under the music
root. For example, an album with artist ID `41e5cbaa-7032-48f6-85d5-de37d3816ecd`
uses `.melodico/artists/41e5cbaa-7032-48f6-85d5-de37d3816ecd/`. Its name is independent
of display names and folder layout. Copy this hidden directory along with your music.
A full scan can recover the shared profile offline, even on a read-only mount.

Each directory can hold an independent `artist.jpg` and an `artist.json` such as

```json
{
  "format": "melodico",
  "schemaVersion": 1,
  "type": "artist",
  "artist": {
    "id": "41e5cbaa-7032-48f6-85d5-de37d3816ecd",
    "name": {"value": "Paper Coast", "source": "tags"},
    "updatedAt": "2025-03-05T00:00:00Z"
  }
}
```

The envelope above has exactly four fields. The artist uses the album v2 artist
definition with a required matching UUID and no inline photo reference. The server
accepts only known UUIDs. Changing the directory name breaks this link.

The optional v2 `artist` object describes the first artist of `album.artists`. An
export uses a stable, lowercase UUID in `artist.id`, independent of any database key,
server or directory. Keep it with the artist even if the credit spelling changes.
Different artists with the same name have different UUIDs. The optional profile
fields are `name`, `biography` (up to 16,384 characters), ordered `genres`,
`musicBrainzArtist` and numeric `deezerId`. Each has a value and source.
Keep guests in the track credits, and album genres in `album.genres`. A partial
document can omit the whole profile or any field, including the UUID.

`artist.updatedAt` dates the profile. `artist.photo` describes a separate picture,
with its own relative `path`, optional `updatedAt` and optional lowercase hexadecimal
`sha256` of the picture bytes. Both dates are ISO 8601 UTC strings ending in `Z`.
The [complete example](examples/album.json) shows these independent dates.

When a change of main artist leaves the old picture in the folder, the optional
top-level `unassignedArtistPhoto` holds its SHA-256. A new server can then flag
the leftover file instead of crediting it to the new artist. Replacing the picture
with a different image ends the ambiguity. Ownership never travels with the hash.

## Audiobook fields

The [audiobook v1 schema](schemas/audiobook-v1.json) applies to `type: "audiobook"`.
Each book occupies its own folder, including books made up of many files.
Use filenames within that folder, without directory components. The same document
size limits and rules for missing fields, provenance and compatibility apply.

| Property | Meaning |
| --- | --- |
| `audiobook` | Required object. Optional title, ordered authors and narrators, description, series and seriesIndex, year, publishers, ISBNs (`isbn`), languages and genres. |
| `audiobook.openLibraryWork`, `audiobook.openLibraryEdition` | Public work and edition identifiers ending in W and M respectively. |
| `files` | Playback order. Each file has a relative path and fingerprint. An export includes the measured `durationMs`. |
| `files[].chapters` | Playback order within that file. Each chapter has a start and end in the book (`startMs`, `endMs`) and a `fileOffsetMs` for seeking in that file. All three are milliseconds. A chapter title is optional. |
| `cover` | Separate picture. Relative filename, optional source and date. |

Each descriptive field wraps its value with the source `tags`, `manual` or `openlibrary`.
The book and cover have independent UTC `updatedAt` dates. Playback positions, completion,
bookmarks and local identifiers stay on the server. See the [examples](guide.md#try-audiobooks).
