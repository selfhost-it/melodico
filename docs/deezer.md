# Deezer

melodico reads album and artist metadata from the public Deezer API (`https://api.deezer.com`, no key;
the key `deezer.api_url` changes it) only when a user asks for it. melodico is
not affiliated with Deezer.

## Client

The client is `melodico_providers::deezer::Deezer` (`crates/melodico-providers/src/deezer.rs`). Clones share
the connections and the rate limit, so the server keeps one.

- **User-Agent:** `melodico/<version>`.
- **Timeouts:** 5 seconds to connect, 15 seconds for the whole request.
- **Rate limit:** at most 40 requests in any 5 seconds, under the 50 that Deezer allows. The client keeps
  the times of the last 40 requests; one more waits until the oldest of them is 5 seconds old.
- **TLS:** rustls with the ring provider (`melodico_providers::install_crypto_provider`; aws-lc-rs, the
  provider of reqwest, has a license that cargo deny refuses), and the certificates of the system: the
  host or the container needs its CA certificates, or the client does not start.

Deezer reports most errors with HTTP 200 and a JSON body:
`{"error": {"type": "Exception", "message": "Quota limit exceeded", "code": 4}}`. The client maps
answers to these errors (`deezer::Error`):

| Answer | Error | What happens |
| --- | --- | --- |
| `code 4` (quota exceeded) | `Quota` | Tried again after 2 s, then after 4 s more: 3 attempts at most |
| `code 800` or HTTP 404 | `NotFound` | No such album, artist or track |
| Another `code` | `Api` | The code and the message of Deezer |
| No connection, a timeout, HTTP 5xx | `Unreachable` | The UI shows "Deezer does not answer" |
| Another HTTP status | `Status` | |
| A body that is not the JSON expected | `Invalid` | |
| Setting "Deezer on" off | `Disabled` | Nothing is sent |

## Setting "Deezer on"

`deezer.enabled` in the `settings` table, `true` or `false`; on by default. A missing value counts as
on. An invalid value, or a setting that cannot be read, counts as off. While it is off, the client sends
no new request. An admin changes it under **Settings → AI and services → Metadata providers**.
The switch "Deezer on" is saved at once (`PUT /api/admin/settings`), with the notice that melodico is not affiliated with Deezer
([settings.md](settings.md#the-page)).

## Endpoints

| Method | Endpoint | Model |
| --- | --- | --- |
| `search_albums(q)` | `/search/album?q=` | `AlbumSummary` |
| `album(id)` | `/album/{id}` | `Album` |
| `album_tracks(id)` | `/album/{id}/tracks?limit=500&index=`, page after page until `total` | `Track` |
| `artist(id)` | `/artist/{id}` | `Artist` |
| `search_artists(q)` | `/search/artist?q=` | `Artist` |

The models (`deezer::models`) keep only the fields melodico uses; Deezer sends more.

## When an album needs a decision

Matching titles alone cannot identify the recordings in an album. If a recording is ambiguous,
the edition may have changed, a document was removed or changed, or saved fields disagree,
choose **Review sync problem** in the Deezer dialog. Settings shows the [album's outstanding
decisions](settings.md#recovering-an-album-edit), including ignored alerts.

After resolving the problem, choose **Return to comparison** to review the selected Deezer
edition against the current files. This starts a new lookup and recalculates the matches.
Earlier track choices are discarded. If you had not selected an edition, return to search.
Confirm the import yourself after reviewing the comparison. For an interrupted undo, return
to the album and choose the undo command again.

Album search, preview, track matching and import check the catalog before asking Deezer.
A blocked request returns `409 metadata_conflict` with `error.details.kind` set to
`ambiguous`, `edition`, `missing`, `changed` or `conflict`. Both import and restore check again
inside the write transaction, so a new conflict can still stop the edit. The restore dialog
checks the album's sync problems before enabling confirmation.

## Search

The album dialog shares its search field and result messages with the
[Open Library](openlibrary.md) book dialog. The field receives focus on opening.
Enter starts a new search even if the previous one is still running. A late reply
cannot replace the newer results or overwrite words typed while waiting. Use the
arrow keys to select a result and Enter to review it.

Step 1 of the import: `POST /api/albums/{id}/deezer/search` with `{"q": "..."}` finds the album
`id` of the library on Deezer. It requires the Admin role and Music access
([permissions](permissions.md)).

- **Query.** `q` holds words, a Deezer album id (`302127`) or a link `deezer.com/(xx/)album/<id>`
  (`deezer::album_id`). Empty or absent: the album artist and the title, or the name of the folder when the
  files name no artist. At most 200 characters, else `422 invalid_request`. The answer gives the query it
  sent: `{"query": "...", "tracks": <tracks of the album>, "results": [...]}`.
- **Albums.** An id or a link reads that album alone. Words read the first 10 albums of `/search/album`
  (`MAX_RESULTS`). Each album is read in full through the [archive](#local-archive), with its tracks, so a
  result shows its date, record type, label, number of tracks and length, and a second search asks
  Deezer only for the words.
- **"Corrispondenza".** Each album gets a score from 0 to 100 against the album of the library
  (`deezer::search::score`), from these criteria:
  the likeness of the title, and of the artist when the files name one, for 40 %; the share of the files
  as long as a track of the album, within 2 s (`same_durations`), for 30 %; the number of tracks for
  15 %; the total duration for 15 %. Likeness is the Dice coefficient of the pairs of letters, case,
  spaces and punctuation aside; the number of tracks and the total duration score 1 when equal and less
  as the other grows apart. Another edition (Deluxe, Live, Remixes) differs in its title, its tracks or
  their length, so the edition of the files comes first. The best score comes first; between equals, the
  order of Deezer.
- **Errors.** `502 deezer_unreachable` when Deezer does not answer as it should (the panel shows
  "Deezer non risponde"); `409 deezer_disabled` if a request to Deezer is needed while the setting
  is off. A lookup by id or link can still use an archived album. An id of nothing finds nothing.
  An album of a search that Deezer sends broken (a track list shorter than its `total`, an unexpected
  body, an error code or status of its own) is left out with a warning in the log; the others still count.
  When no album is left to show and one was left out, as for an id or a link of a broken album, the
  search fails with that error, not "no album found".
- **Covers.** `GET /api/deezer/albums/{id}/cover?size=128` serves the cover of an album the search read, from
  the archive ([images](images.md)).

The panel "Metadati da Deezer" of the web app (`web/src/lib/deezer`)
opens from "Cerca metadati" in the menu of an album ("Altre azioni" and the right click or long press, on
the album page and in the grid and list of the Albums page) and in the "Metadati" panel of the Folders
page, for admins with Music access while Deezer is on. The menus open one panel of the app
(`panel.ts`, mounted in the layout of the signed-in pages); after an import the lists load again, so a
card shows the new title and cover at once. Opening it is the user's action that searches with the default
query. The keyboard does it all: Enter in the field searches,
even while a search runs, the arrows choose a result, Enter continues, Esc closes. Words typed or pasted while
a search runs stay in the field. It says that melodico is not affiliated with
Deezer. "Continua" goes to step 2.

Step 2, "Confronta" (`Review.svelte`), shows the two covers with the switch "Usa la
copertina di Deezer" (on when Deezer has a cover), the modes "Sostituisci con Deezer" and "Completa solo
i campi vuoti" with their hint, and the table "Campo | In libreria | Da Deezer | Risultato" of the
[preview](#preview); a release date reads in words ("15 marzo 2024"). Choosing a mode asks the server for
the table again. The mode chosen takes the focus; "Indietro" goes back to the results with the chosen one
focused, and the choices of the mode and of the cover stay until the panel closes. The row "Brani" gives
the result of the [matches](#matching) with the choices of step 3: "11 file e 14 brani su Deezer: 9
abbinati da soli, 2 da controllare" (and "J senza abbinamento"); it compares the numbers of tracks while
the matches load, or when they fail. When every file has the track of its title and every track a file,
it reads "Tutti e 11 i titoli coincidono" and the button "Importa metadati" (or "Importa metadati e
copertina") imports at once; otherwise "Continua: abbina i brani" goes to step 3.

Step 3, "Abbina i brani" (`Match.svelte`), shows the Deezer album and the table "Tuo
file | Brano di Deezer | Come" of the [matches](#matching): the name and the duration of each file, the
track of Deezer chosen with its duration, and how it was found, with the difference of the durations
("stessa durata", "+3 s"). Above the table: "N di M file abbinati · K da controllare · J senza
abbinamento". A row to check is yellow, a row without a track grey. The menu of each row (`TrackPick.svelte`)
lists every track of Deezer with its duration against the file and "già usato da <file>" for a track
another file has (told apart by its id, so two files of the same name on two discs are two files), then "Non importare il titolo" (the file keeps the title it has). A choice of the user
reads "Scelto da te"; a track goes to one file at most, so choosing a track another file has leaves that
file without one ("Non abbinato"). The choices stay in the browser until the panel closes or another Deezer
album is chosen; "Abbina di nuovo in automatico" drops them. Below the table, "N brani di Deezer non sono
tra i tuoi file: …" names the tracks of Deezer that no file has: they are not added to the library. The
button reads "Importa comunque" while a file is to check or without a track, else "Importa metadati e
copertina" (or "Importa metadati" without the cover of Deezer).
## Preview

Step 2 of the import: `POST /api/albums/{id}/deezer/preview` with
`{"deezer_album_id": 302127, "mode": "replace"}` compares the album `id` of the library with the Deezer
album chosen in step 1, and saves nothing but the [archive](#local-archive). It requires the Admin role and
Music access, like the search.

- **Reads.** The album with its tracks, its artist (`/artist/{id}`) and its cover, through the archive:
  Deezer is asked only for what the archive lacks, so switching the mode asks Deezer nothing.
- **Table.** One row per field, in this order: `title`, `artist` (of the album), `release_date`,
  `label`, `genres` and `track_count`. Each row gives `file` ("In libreria", the current value
  including any previous import), `deezer` ("Da Deezer"), `result` ("Risultato") and `outcome`.
  An empty value is null. Genres are the names in alphabetical order, separated by ", ".
  The Deezer column keeps the original spelling. The result uses the library's display name for
  artists and genres matched by normalized name, just as import does. For example, an existing
  "POP" genre and Deezer's "Pop" count as the same genre and the result reads "POP".
  The date is ISO 8601, the year alone if no date is known. Deezer's `0000-00-00` is empty.
- **Modes.** Each new import replaces all previous overrides. In `replace` mode (default)
  Deezer values override the tags. In `fill` mode they fill only gaps in the tags. The preview
  compares that result with what you see in the library now. When switching modes or editions
  brings a value back from the files, the Result column also shows that value, or "empty".

  | Change from the library now | Outcome |
  | --- | --- |
  | Current value, Deezer and result all agree | `same` ("Uguale") |
  | Current value stays despite a difference with Deezer | `kept` ("Resta il tuo") |
  | Empty field gains a value | `added` ("Aggiunto") |
  | Existing value changes or is removed | `replaced` ("Sostituito") |

  The panel confirms that the metadata is already up to date only after the comparison and
  matching finish, all fields agree and every file matches a Deezer track by title.
  The number of tracks is the number of files whatever the mode: the import never changes the files,
  so it is `same` or `kept`. Step 3 matches the files with the tracks of Deezer.
- **Covers.** `file_cover` and `deezer_cover` give the width and the height of the cover the album has
  now and of the cover of Deezer, read from the header of the image; null without one, or when it cannot
  be read or downloaded (a warning in the log). The panel shows
  the cover of Deezer through `GET /api/deezer/albums/{id}/cover?size=256`. Whether the import uses it ("Usa la
  copertina di Deezer") is the choice of the user, sent with the import.
- **Errors.** `404 not_found` for an album of the library or of Deezer that does not exist;
  `502 deezer_unreachable` and `409 deezer_disabled` as for the search; `422` for a body without
  `deezer_album_id` or with another mode. The artist and the cover are extras: a failure to read either
  one is logged and leaves the table as it is.

## Matching

Step 3 of the import: `POST /api/albums/{id}/deezer/match` with `{"deezer_album_id": 302127}`
matches each present file of the album `id` with a track of the Deezer album, and saves nothing but the
[archive](#local-archive). It requires the Admin role and Music access, like the search. The answer
gives `files`, in the order of the album page, each with `track_id`, `name` (the name of the file),
`duration` (seconds), `deezer_track_id` (null for none) and `method`; and `tracks`, the tracks of
Deezer in their order (`id`, `title`, `duration`, `disc`, `position`), for the choice of the user.

The engine (`melodico_providers::deezer::matching`) compares titles by their words: lower case, letters
and digits, what is in brackets left out ("Halogen (feat. Mira Sol)" is "halogen"). Durations are
whole seconds. It tries these methods in order; each runs on every file still without a track, and on
the tracks no file has yet, before the next one:

| `method` | Label | Rule |
| --- | --- | --- |
| `same_title` | "Stesso titolo" | The title tag of the file equals the title of the track. Between tracks of the same title, the one at the disc and number of the file |
| `file_name` | "Dal nome del file" | The title of the track, 4 letters or more, is among the words of the name of the file; between several, the longest |
| `same_duration` | "Stessa durata" | The only track within 2 s of the file |
| `duration_twin` | "Durata uguale a più brani" | Two free tracks or more within 2 s of the file: the closest pairs first. To check |
| `duration_near` | "Durata vicina" | The closest track within 8 s, or the one track within 2 s that other files want too. To check |
| `none` | "Non abbinato" | No track |

The first three are sure: a file gets its track only when it is the file's one candidate and no other
file has it among its own, so a tie is never matched silently; it goes on to the next methods, and ends
"to check" or without a track. Each track of Deezer goes to one file at most. The order of the files does
not change what the sure methods find; between pairs equally close, the two methods to check give the
track to the file that comes first on the album page. A file without a title tag (its title comes from
its name) skips `same_title`. "Scelto da te" is the choice of the user in the browser.

Errors: `404 not_found` for an album of the library without present files, or an album Deezer does
not have; `502 deezer_unreachable` and `409 deezer_disabled` as for the search; `422` without
`deezer_album_id`.

## Import

Preview and matching return an opaque `revision` for the selected edition and indexed
recordings. Use the same revision for the preview and matches, and include it in the
import request. A missing or stale revision returns `409 comparison_changed`.
Reload the comparison, discard the previous mapping and ask the user to confirm
the new matches. The server checks again in the write transaction.

Step 4: `POST /api/albums/{id}/deezer/import` with
`{"revision": "<revision from preview>", "deezer_album_id": 302127, "mode": "replace", "use_cover": true, "mapping": [{"track_id": 7, "deezer_track_id": 3135556}]}`
writes the Deezer album into the album `id` of the library in one transaction, and answers
`{"deezer_album_id", "title", "cover", "tracks"}`: the Deezer title, whether the cover of Deezer was taken,
and the number of files that took a track. It requires the Admin role and Music access, and sends
`library.changed`. Audio files and embedded tags stay intact. The catalog keeps effective values
in [SQLite](database.md#library). With folder storage for metadata, the server also publishes
[melodico.json](collection/README.md) in the album directory. A complete document combines
the accepted changes with existing values, including tracks left unmatched, and identifies the
source of each field. Previews never publish files. The raw provider response, user identity,
match scores and server paths remain private.

The import commits the pending document before publishing it. Publication uses a private
temporary directory on the same filesystem and verifies the previous file against its original
digest. If the share becomes unavailable, the database retains the changes for a later retry.
Switching to Database disables further publication and leaves existing files intact.

- **Album.** The album takes the result of the [preview](#preview), calculated from the file tags
  and the chosen Deezer edition. This includes title, release date (and year), label, genres (the first one the main
  genre). In `fill` mode, a different artist in the tags takes precedence. When the album takes
  the artist from Deezer, it reuses a library artist with the same normalized name and sets
  `deezer_artist_id` and, if the artist lacks a picture, the Deezer picture (`image_ref`, saved in the
  [archive](#local-archive)).
- **Cover.** With `use_cover`, the Deezer cover from the archive (`cover_source` `deezer`, see
  [scan.md](scan.md#covers)). A cover that cannot be read is logged and the import goes on without it
  (`"cover": false`).
- **Tracks.** `mapping` holds the choice of the user from step 3: each file, at most once, with a
  track of the Deezer album, at most once, or null ("Non importare il titolo"). A file with a track takes
  its title, disc, number and artists: the artist of the track, then its `contributors`, the guests
  named in the title moved to the guests as the scan does ([scan.md](scan.md#artists)). When Deezer
  names no guest for the track (the track list of an album comes without `contributors`, so only the title
  can name one), the file keeps the guests of its tags, after the artist of Deezer. In `fill` mode a
  file keeps each of these values its tags give. The other files keep theirs.
- **Records.** `deezer_imports` keeps the import of each album (mode, `use_cover`, `mapping`, who and
  when) and `track_matches` the match of each file: its `method`, that of the engine when the user left
  its choice, else `manual`, and a `confidence` from 0 to 1 (`same_title` and `manual` 1,
  `file_name` 0.9, `same_duration` 0.8, `duration_twin` 0.5, `duration_near` 0.4). Both are in the
  [export](export.md). A new import of the album replaces the old one whole.

Errors: `404 not_found` for an album of the library or of Deezer that does not exist; `422` for a
file of the mapping that is not a present file of the album, a track that is not of the Deezer album,
or either one twice; `502` and `409` as for the search.

**Undo Deezer import** ("Annulla importazione Deezer"): `POST /api/albums/{id}/deezer/restore` answers 204. Only values still attributed to the import are removed. A later manual correction survives,
including one made by editing the document between scans. Unchanged imported fields return to
their tag values. The server updates the album, tracks, search index and import records together.
Folder storage uses the same publication and recovery rules for undo as for import. The Deezer archive stays, and so do the Deezer id and the picture an artist got: they
change no value of the files. An artist or a genre the import brought and nothing else uses is deleted,
as by a scan. The "Altre azioni" menu of the album page ends with the command, with a confirmation, for
admins with Music access when the album is imported (`deezer_id`), even with Deezer off.

### Saving the selected cover beside the music

With **Covers** set to **Database**, the JPEG stays in the internal archive. With **Music folder**,
the server also saves the confirmed image as `cover.jpg` at the album root, including for a
multi-disc release. The [artist picture](#artist-pictures) is saved separately.
Other folder images, embedded pictures and audio tags are untouched.
Only a previous copy written by this server and still matching its recorded hash can be replaced
or removed on undo. An existing personal `cover.jpg`, even an invalid image, blocks publication.
If metadata stays in the database and an existing album document names a different cover,
melodico reports a conflict and leaves the document and images untouched. Otherwise the
existing reference would take priority over the new image on another server.
The selected image remains available internally. A write failure is recorded separately from
metadata and retried against the original baseline. A conflicting file requires a decision.

When both categories use the music folder, a successful copy adds a relative `cover.path` and
the cover's own UTC `updatedAt` to the album document. Retrying or copying the same image preserves
that date. Saving just a cover with metadata set to Database never creates a JSON file.

## Artist pictures

"Cerca artista" ("Search artist"): the card of an artist without a picture shows the command
to admins with Music access when Deezer is on. It opens a dialog that searches Deezer at once for the
name of the artist; other words search again.

- `POST /api/artists/{id}/deezer/search` with `{"q": "…"}` (empty or absent: the name of the artist,
  at most 200 characters) answers `{"query", "results": [{"id", "name", "albums"}]}`: the artists of
  `/search/artist` in the order of Deezer, only those with a picture. Each one is saved in the
  [archive](#local-archive) (`find_artists`), so its picture can be shown.
- `GET /api/deezer/artists/{id}/picture?size=128` serves the picture of an artist that a search found, as
  for an album found ([images.md](images.md)).
- `PUT /api/artists/{id}/image` with `{"deezer_artist_id": 27}` answers 204: the picture, saved in the
  archive, becomes the image of the artist (`image_ref`), which takes the Deezer id too
  (`deezer_artist_id`), and `library.changed` goes out. `422 no_picture` for a Deezer artist
  without a picture, `404` for an artist that does not exist in the library or on Deezer.

All three require the Admin role and Music access. Errors `502` and `409` follow the same rules as search.

With **Artist photos** set to **Music folder**, choosing a portrait queues
one `artist.jpg` in [the artist directory](collection/README.md#main-artist).
A new picture replaces only an unchanged copy published by this server.
Personal pictures and previous album copies stay intact. The artist profile has
its own destination. Undoing an album import keeps the shared artist picture.

## Local archive

`melodico_providers::deezer::Archive` keeps what melodico downloads from Deezer in `data_dir/deezer`, so a
second import of the same album, or of another album of the same artist, asks Deezer only for what is
missing:

| File | Content | Method |
| --- | --- | --- |
| `albums/{id}.json` | The raw answer of `/album/{id}`, its `tracks` replaced by every page of `/album/{id}/tracks` as `{"data": [...], "total": n}` (every disc) | `album(id)` |
| `artists/{id}.json` | The raw answer of `/artist/{id}`, or the artist as `/search/artist` found it | `artist(id)`, `find_artists(q)` |
| `covers/{album_id}.jpg` | The album cover, `cover_xl` (1000×1000) | `cover(&album)` |
| `artists/{id}.jpg` | The artist picture, `picture_xl` | `picture(&artist)` |

- A saved file is read first; Deezer is called only when the file is missing.
- A track list that ends before its `total` is an error and is not saved: an album is archived whole
  or not at all.
- A file that cannot be read is downloaded again: JSON that does not parse into the models, or an image
  without the JPEG start and end markers. An answer that fails the same checks is not saved.
- Files are written to a temporary file next to them and renamed into place, so a reader never sees
  half a file.
- Images are at most 10 MiB and count in the rate limit like API requests. The image service
 serves them.

## Tests

Tests never call Deezer. `crates/melodico-providers/tests/deezer_client.rs` runs the client against a fake
server (wiremock): quota, not found, timeouts, rate limit and the setting.
`crates/melodico-providers/src/deezer/matching/tests.rs` runs the engine on a full album, files without tags,
durations shared by several tracks, a bonus file and a track only on Deezer.
`crates/melodico-providers/tests/deezer_archive.rs` checks that saved items are not asked again and that damaged files
are downloaded again. `crates/melodico-providers/tests/deezer_models.rs` parses responses of the real API, recorded once in
`crates/melodico-providers/tests/fixtures/deezer/`: an album with two discs, one with a guest, one with several
genres, artists, and empty searches.
Deezer answers in the language of the caller's country, so genre names can change between recordings.
