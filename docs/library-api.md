# Library API

The REST API of the music library feeds the pages of the web app: albums, artists, tracks,
genres and folders, with what each user did with them. The routes under `/api` are declared in
`crates/melodico-server/src/routes.rs` and its `library`, `health` and `audiobooks` modules. Reading music
requires the music library (`Library::Music`) and
changing ratings, favorites and disabled tracks also needs a contributor role
([permissions](permissions.md)). The queries live in `melodico_core::library`.

The library hides what the scan marked missing: missing tracks, and albums without a present track.
The user data (ratings, favorites, plays) are those of the signed-in user.

See [Song lyrics](lyrics.md#api) for local reads and optional imports by track ID.


## Lists

The lists are paged with a cursor:

| Parameter | Meaning |
| --- | --- |
| `sort` | The sort; each list has its own, and a default. |
| `order` | `asc` or `desc`; each sort has a default direction. |
| `limit` | Items per page: 100 if absent, at most 500. |
| `cursor` | The `next` of the previous page. |

The answer is `{ "items": [...], "next": "<cursor>" | null, "total": <items of every page> }`. The
list is sorted by its key, then by id, so items added or removed between two pages shift nothing. A
cursor carries its sort and direction: a cursor of another sort, or not a cursor, is
`422 invalid_request`. An unknown parameter value, such as a sort, is `400 bad_request`.

## Library health

The routes in `crates/melodico-server/src/routes/health.rs` require an admin with Music enabled.
They read the catalog without inspecting files, starting a scan or consuming a removal approval.
Successful responses carry `Cache-Control: no-store`.

`GET /api/admin/library/health` returns the report counts. The `missing` count includes each
retained missing track once. A zero count alone says nothing about the volume or the outcome of
a scan. Check the last full scan separately with [`GET /api/library/scan`](scan.md).

`GET /api/admin/library/health/missing` uses the list cursor above and accepts a `limit`
(default 100, clamped to 1 through 100). Tracks are ordered by `missing_since`, then `id`,
both ascending. The response includes `items`, `next`, `total` and the current `missing_days`.
Each item has the track `id`, its `path` relative to the music folder (null for an invalid path)
and two Unix timestamps in seconds. The scanner marked the track missing at `missing_since`.
It can remove the track from `eligible_at` onwards, subject to the [cleanup rules](scan.md).
With zero retention the timestamps coincide. Both the count and the page reflect one database
snapshot. A later request can see a different total or retention setting.

`GET /api/admin/library/health/unreadable` uses the same limits. The `unreadable` summary
and page `total` count saved issues, including skipped names. The page carries `max_details`
(1,000), `items`, `next` and `latest` (null until a music scan completes). Each saved detail
has a relative path if available, a phase, a category and the time it was observed. Raw errors
stay in the server log. The report is excluded from user exports and public job events.

A successful full music scan replaces the report. A successful partial scan replaces the details
of those folders only, retaining the others first. A refusal or cancellation leaves the snapshot
alone. `latest.folders` is null for a full scan, otherwise a sample of up to 20 folder names
out of `folder_count`. The time `checked_at` and exact number of findings `found` refer only
to that scope, including discarded entries. Once the global limit drops details, `truncated`
stays true until a full scan fits. A later partial scan cannot verify unsaved findings elsewhere.

`GET /api/admin/library/health/copies` returns the number of groups (`total`), files
across those groups (`files`) and up to 100 groups ordered by file count and then id, both
descending. The summary fields are `copies` and `copy_files`. Each group uses its lowest
present track id and the title of that track. `GET /api/admin/library/health/copies/{id}`
revalidates that representative, returning 404 when the group no longer exists. It pages
through the files by ascending track id with a default and maximum of 50. Only this detail
response includes relative file paths, with null for an unsafe path. See the [limits of
file matching](scan.md#possible-copies-of-the-same-file).

## Albums

In **Albums**, open **Genre** to see how many albums match each genre. Start typing
a name or use the arrow keys and Enter. Choose **All** at the top to clear the filter.
The address keeps the genre, sort and view. A link to a removed genre shows all albums.

Choose **Sort** → **Favorites first** to bring albums marked with a heart to the top
of the grid or list. Both groups follow your chosen order, including **Recently added**.
Use the heart on an album to move it between groups. In **Title** and **Artist** order,
a letter jumps to the first match outside your favorites, or to a favorite if those are
the only matches. The setting follows your account across devices and starts off.
Listen-only accounts have no favorite controls.

`GET /api/library/summary`: `{ albums, artists, tracks, duration_ms }`, the header of the Albums
page. `artists` counts the main artists of at least one album.

`GET /api/albums` serves the grid and list. Set `favorites_first=true` to group the
signed-in user's favorites before the other matches, including on the first page.
Each group uses the requested sort and direction. Keep this option unchanged across
a cursor chain. With grouping enabled, items include `group_key` for moving an album
after a favorite edit. It holds the sort key as a string, hexadecimal UTF-8 for text
or decimal for numbers. Break ties by id in the same direction as the key.

| Sort | Key | Default direction |
| --- | --- | --- |
| `added` (default) | when the scan added the album | `desc` |
| `title` | title | `asc` |
| `artist` | main artist | `asc` |
| `year` | year | `desc` |
| `plays` | plays of the user | `desc` |
| `rating` | average rating of the tracks by the user | `desc` |

Filters: `genre` (a genre of any of its tracks), `artist` (main artist), `year_from`, `year_to`,
`favorites=true` (the user's favorite albums), `min_rating` (1 to 5, on the average rating of the
tracks). Each item: `id`, `title`, `artist_id`, `artist`, `year`, `cover_hash`, `format`,
`dominant_color`, `ambient_color`, `track_count`, `duration_ms`, `plays`, `track_rating`, `favorite`.
`ambient_color` is `dominant_color` darkened for the "ambient" background behind light text
([images.md](images.md#dominant-color)); the album page has both too.

`GET /api/albums/{id}`: the page of an album: its data, genres (the primary first), folder,
the user's rating of the album (`rating`, the one Subsonic apps set) and the average of the tracks
(`track_rating`, "Media dei brani", over `rated_count` rated tracks), plays and last play, and
`discs`, each with its tracks. A track has its main `artists`, `guests`, `genres` (the main one
first), the `cover_hash` of its album (null without a cover), `quality` (`codec`, `bitrate`, `sample_rate`, `bit_depth`, `lossless`, `hires`) and the
user's `rating`, `favorite`, `disabled`, `plays` and `last_played_at`. An unknown album, or one
without present tracks, is `404 not_found`.

On the album page the column headings and rows follow the same list of visible columns.
When the rating column no longer fits, the stars move below the track title and artists.
Listen-only users see no rating controls at either width.

## Artists

`GET /api/artists`: the main artists of at least one album; an artist who is only a guest is not
listed, but has a page.

| Sort | Key | Default direction |
| --- | --- | --- |
| `name` (default) | name | `asc` |
| `plays` | plays of the user ("I più ascoltati") | `desc` |
| `added` | when the scan found the artist | `desc` |

Filter: `genre` (an album of the artist has the genre). Each item: `id`, `name`, `image`
(the version of its picture for its URL, null without one),
`genre` (the most frequent primary genre of its albums), `album_count`, `track_count` (present tracks
where the artist is a main artist of the track or its album, counted once), and the user's
`plays` and `last_played_at` of the tracks where the artist is a main artist, and `added_at`.

`GET /api/artists/{id}` includes the optional `biography` and ordered `genres` from the
[portable profile](collection/README.md#main-artist). The artist page also returns `artist` (an item of the list), `featured_count`,
`duration_ms` (the length of the tracks in `track_count`), `radio` (whether the artist has a
primary credit on a present track),
the user's `rating` and `favorite`, and

- `top_tracks`: "Brani più ascoltati", up to 5 tracks of the artist (as main artist or guest) the user
  played most;
- `albums`: "Album nella tua libreria", up to 500 albums of the artist as main artist, newest first;
- `collaborations`: "Collaborazioni", up to 500 tracks where the artist is a guest, a main artist on an
  album of another artist, or a main artist with a guest ("Con …"), the newest first;
- `similar`: "Nella tua libreria, stesso genere", up to 12 other main artists whose `genre` is the
  artist's, the most played first, and `similar_count`, all of them.

An artist with no present track or album is `404 not_found`.

## Tracks and genres

Every `Track` includes a `replay_gain` object from the [original file tags](scan.md#tags), even
for playback through a transcode. Its `track_gain` and `album_gain` are in dB relative to −18 LUFS.
Its `track_peak` and `album_peak` are linear peak sample amplitudes (1 is full scale). Each missing
or invalid value is `null`.

`GET /api/tracks`: the tracks; each item is a track as in the album page, with its `album_id`,
`album`, `cover_hash` (that of the album, null without a cover), `year` and `added_at`. One sort per column of the Tracks page:

| Sort | Key | Default direction |
| --- | --- | --- |
| `artist` (default) | main artist of the album, then year, album, disc and number | `asc` |
| `title` | title | `asc` |
| `album` | album, then disc and number | `asc` |
| `genre` | genre of the album | `asc` |
| `year` | year of the track, else of its album | `desc` |
| `added` | when the scan found the track | `desc` |
| `duration` | duration | `desc` |
| `rating` | rating of the user | `desc` |
| `plays` | plays of the user | `desc` |
| `last` | last play of the user | `desc` |
| `quality` | high resolution, then lossless, then lossy, each by bitrate | `desc` |

The Tracks page keeps the direction arrow visible beside each sortable heading. Clicking the same
heading again reverses the order. Plays, year and duration align right with their headings.

`random=true` is "Casuale" of the Tracks page: `limit` tracks drawn from all those the filters keep, not
only from the first ones, without the tracks the user disabled; each request is a new draw. They come in
the order of `sort`, which the queue shows again when shuffle goes off. A draw is one page: `next` is null
and `total` counts its items.

Filters: `genre` (a genre of the track), `year_from`, `year_to`, `min_rating` (1 to 5; 1 for every
rated track), `favorites=true`, `unplayed=true` (never played by the user), `disabled=true`
(disabled by the user), `quality` (`hires`, `lossless` or `lossy`), `folder` (the tracks below this
folder of the music folder, as `path` of `GET /api/folders`: "Riproduci" of the Folders card).

`GET /api/tracks/count` returns just `{ total }` for the same filters and signed-in user.
It requires the Music library. It ignores sort, order, cursor, limit and random. Like a normal
page, it counts each present track once, including a match on a secondary genre.
The Tracks page uses it for the visible counts that the current list, library summary
and genre totals cannot supply. The Favorites figure in the header always covers
the whole library. A favorite, rating or disabled change updates the affected counts
without moving a row in the open table.

`GET /api/tracks/{id}/stream`: the original file with byte ranges for seeking, or a
transcode depending on the requested [streaming options](streaming.md).

`GET /api/tracks/{id}/download` and `GET /api/albums/{id}/download`: the original file of a track,
or a ZIP of an album, to save; they need the permission `download_originals`
([streaming.md](streaming.md#downloads)).

`GET /api/genres`: the genres of the present tracks, by name, each with `album_count`,
`artist_count` and `track_count`: the items the `genre` filter of albums, artists and tracks keeps.

### Track waveform

`GET /api/tracks/{id}/waveform` returns `{"bars": [...]}` with 56 integer RMS levels from 0 to
100, relative to the loudest bar. This endpoint uses the same music library access as streaming,
including listeners. It returns 403 without the Music library and 404 for a missing track.
An unavailable decoder, unreadable audio or a calculation timeout gives 200 with
`{"bars": null}`. The [waveform calculation](streaming.md#track-waveforms) may take longer
than the normal API timeout.

## Folders

`GET /api/folders?path=`: a folder of the music folder (`music_dir`) as the disk has it, for the
Folders card. `path` is relative to the music folder, with `/` between names; empty or absent for
the music folder itself. The answer is `{ path, album, entries }`: `album` (`{ id, title }`) when
the folder is an album, and the subfolders then the files, by name, hidden names left out. Each entry
has `name`, `kind` (`folder`, `audio` for an extension the scan reads, `other`), `size` (bytes:
of the file, or of the present tracks below a folder), `tracks` (1 for the file of a present
track, or the present tracks below a folder), `duration_ms` (of that track, or of the tracks below
the folder; 0 otherwise), `modified` (Unix seconds), `album_id` (the
folder is an album), `track_id` (the file is a present track), `untagged` ("Senza tag": the file
has no title tag, so its title comes from its name, or a track below the folder has none) and
`tags`, the tags the scan read from the file of a track (`title`, `artists`, `album_artists`,
`album`, `track`, `track_total`, `disc`, `disc_total`, `year`, `date`, `genres`,
`compilation`; `null` or empty when the file lacks one), for the "Metadati" panel.

The request never leaves the music folder:

- a path with `..`, `.`, an empty name (`a//b`) or absolute is `400 invalid_path`;
- so is a folder whose real path, links resolved, is outside the music folder;
- an entry that is a link to outside is not listed; a link inside is listed as what it points to.

A folder that does not exist, a file, or a server without `music_dir` is `404 not_found`.

"Riscansiona cartella" is `POST /api/library/scan` with `{"folder": path}`
([scan.md](scan.md#api)). It requires `start_scan`. A subfolder is checked and scanned on its own.
An empty path or a path resolving to the music root starts a full scan.

## Ratings, favorites and disabled tracks

Each user has their own. They change with the music library as a contributor: a listen-only user
gets `403 listener_readonly`. Each answers `204`.

| Request | Body | What it does |
| --- | --- | --- |
| `PUT /api/ratings/{kind}/{id}` | `{"rating": 1..5}` or `{"rating": null}` | Sets or removes the rating |
| `PUT /api/favorites/{kind}/{id}` | none | Adds a favorite |
| `DELETE /api/favorites/{kind}/{id}` | none | Removes it |
| `PUT /api/disabled-tracks/{id}` | none | The track is not played for the user ("Disattiva") |
| `DELETE /api/disabled-tracks/{id}` | none | The track plays again |

`kind` is `track`, `album` or `artist`; another is `400`. A rating out of 1 to 5 is
`422 invalid_request`. Setting something on a track that is missing, an album without present tracks
or an unknown id is `404 not_found`; removing is always `204`.

The rating of an album is the one the user gives it, as Subsonic reads it. The album page shows the
average of the ratings of its tracks apart (`track_rating`, `rated_count`), so one never changes
the other.

Each change sends the event `userdata.changed` to the user's open views only, with `kind`, `id`
and the new `rating`, `favorite` or `disabled` ([architecture.md](architecture.md)).

## Plays

`POST /api/plays` with `{"track_id", "played_at", "listened_ms"}` records a play of the signed-in user:
every user with the music library, a listen-only user too. It answers `204`.

- A play counts once the user listened to half of the track or to 4 minutes, whichever comes first.
  The web player applies the rule ([streaming.md](streaming.md#web-player)); Subsonic `scrobble`
 records through the same service, `melodico_core::library::plays`.
- `played_at` is when the play started, in Unix seconds. More than 60 seconds in the future is
  `422 invalid_request`.
- `listened_ms` is the time actually listened. Negative, or longer than the track by more than
  30 seconds, is `422 invalid_request`. A track of unknown duration (`duration_ms` 0) takes any
  length, and the web player counts it after 4 minutes.
- A missing or unknown track is `404 not_found`.
- The same play (user, track, `played_at`) sent again counts once, so a client can send again a
  play whose answer it lost. It keeps the longer `listened_ms`: the web player sends a play when it
  counts, then again with the time listened after it, so "Questa settimana" adds up the
  whole listening, as for the apps. The web player sends at most the length of the track, even
  after a seek back and listening again.
- The play goes to `plays`; the triggers keep `play_stats` in the same transaction
  ([database.md](database.md#per-user-data)), which gives `plays` and `last_played_at` of the lists.

`DELETE /api/me/plays` clears the signed-in user's music plays (including Subsonic plays),
per-track totals and last play times for playlists in one transaction and returns `204`.
Radio history, audiobook progress, playlists, ratings and favorites stay intact. The user can
do this even without music access.

## Album visits

With Music access, a client can report a mounted detail page with
`POST /api/albums/{id}/opened` or the start of playback with
`POST /api/tracks/{id}/started`. Both accept an empty request and return 204.
Report the actual start, including when playing a playlist. Queue insertion, buffering,
search, stream requests, previews and ordinary metadata reads do not count.
The equivalent Subsonic signal is the final track in a `scrobble` request with
`submission=false`.

These signals can upgrade an older [collection document](collection/README.md)
only if the server has already read it, no conflict or publication is pending,
the administrator selected folder storage for metadata and the previous bytes still
match. A visit never creates a missing document, updates a content date or accepts
user-supplied metadata. A 204 acknowledges the signal independently of file access.

## Now playing

`PUT /api/me/now-playing` with `{"track_id", "state", "position_ms"}` tells the server what the web
player of this session plays. It answers `204`; the same users as for plays may send it.

- `state` is `playing`, `paused` or `stopped`. `stopped` ends the entry of the session and needs no
  `track_id`; the others need a present track (`404 not_found` otherwise) and a `position_ms` of 0 or
  more (`422 invalid_request`).
- The player sends it at each change of the track or of the state, and every 30 seconds while a
  track plays or waits paused ([streaming.md](streaming.md#web-player)).
- The register, `melodico_core::now_playing`, lives in memory: one entry per web session, and one
  per app key that Subsonic `scrobble` with `submission=false` sets (`getNowPlaying` reads it,
  [subsonic.md](subsonic.md#favorites-ratings-and-plays)). An entry without an update for 90 seconds
  ends; an app entry lasts as long as its song, at least 90 seconds, since the apps tell the song
  once, when it starts. A sweep every 5 seconds removes the entries that ended.
- When an entry starts or ends, or its track or state changes, the admins receive
  `nowplaying.changed` with every entry ([architecture.md](architecture.md#events)).
  Settings › Users refreshes the online indicators and count. An update of the position alone
  sends nothing. Other users never receive the event.

## Home

`GET /api/me/home?tz=<IANA zone>` gives the music and radio statistics of the signed-in user
from `melodico_core::home`. Days, weeks and months are those of `tz`, such as
`Europe/Rome`: the web app sends the zone of the browser. A missing `tz` is `400`, an unknown one
`422 invalid_request`. The server uses the system time zone database and, where the system has none
(a container image), the one built into the binary.

When `listening_stats` is off, the week and rhythm use `listening_stats_off_at` as their clock.
Both exclude plays starting at or after that instant. Turning updates back on includes plays
from the intervening time. Monthly statistics and other sections always use current data.

- `rhythm`: minutes listened over the last 8 weeks by local weekday (`heatmap[0]` is Monday) and hour, 7 × 24
  cells rounded after summing milliseconds. `peak` gives the 3 consecutive hours with the most
  listening time before rounding, including windows across midnight. Its fields are
  `start_hour`, `end_hour` (exclusive) and `period` (`morning` 5–11, `afternoon` 12–17,
  `evening` 18–22, `night`, from the middle hour), or null without plays. The earliest window wins
  a tie.
- `week`: the milliseconds listened since Monday 00:00, `days_ms` for each day from Monday, and
  `previous_ms`, those of the week before up to the same point of the week. `change_percent`
  compares the two, rounded; null when the week before has nothing. `day_index` is the local
  weekday of the statistics clock (Monday 0 through Sunday 6). The chart and its accessible list
  end on that day, even when updates have been off for several weeks.
- `artist_of_month` and `album_of_month`: the most played since the first of the month, with
  `plays`, counting only tracks in the library; the artists are the primary artists of the tracks,
  as on the Artists page. A tie goes to the one played last. Null without plays.
- `genres_of_month` counts plays of present tracks with a primary genre this calendar month.
  `plays` includes all those plays. `genres` lists the top five by plays, breaking ties by name,
  each with `id`, `name` and `plays`.
- `library` gives `albums` with present tracks, present `tracks`, their total `duration_ms` and
  `lossless_percent`, the percentage of present tracks that are lossless, rounded half up
  (zero for an empty library).
- `last_radio`: the last station listened, as in `GET /api/radio/history`.
- `recently_added` lists up to five albums added in the last 30 days, newest first. Each has
  at least one present track. These albums and `album_of_month` include the primary `genre` name, `year` and `format`
  (such as `FLAC 24/96` or `mixed`), each null when unknown. They also carry the cover's
  `dominant_color` and the darker `ambient_color` for text backgrounds, as on Albums.
- `playlists` lists the 4 playlists of the user changed last, as in `GET /api/playlists`.
- `welcome.new_albums`: the albums added since the start of the last scan that ended well.

Every user signed in may ask. Without the music library every part but `last_radio` is empty;
without the radio library `last_radio` is null ([permissions.md](permissions.md)).

For accounts with Audiobooks, Home requests `GET /api/audiobooks?sort=home&limit=7`.
The first seven books come from one snapshot. Unfinished listens come first in recent
order, followed by new books in added order and finished listens in recent order.
The resume row shows the book playing
or the most recent book in progress. It gives the chapter number (saved index plus one),
percentage and remaining time at the chosen speed. During playback these values follow the
player's clock. The web app refreshes the list after saving progress. Book progress can move
backwards or skip ahead, so it contributes no minutes to the music heat map or weekly music
total. The music player reads its saved queue separately from `GET /api/me/queue`.

## Mixes

`GET /api/me/mixes?tz=<IANA zone>` gives the mixes of the Home of the signed-in user, and
`GET /api/mixes/{kind}?tz=<IANA zone>` one of them with its `tracks`, as in `GET /api/tracks`, in
the order they play; `melodico_core::mixes`. They need the music library. `tz` works as for the
Home. Everything is local: ratings, plays and genres, no audio analysis and no AI.

- `five_stars` ("Solo 5 stelle"): up to 50 of the tracks the user rated 5.
- `unplayed` ("Mai ascoltati"): 4 albums with no play of the user, each whole, in album order.
- `artist_radio` ("Radio artista"): up to 50 tracks of the seed artist and of the artists close to
  it. `seed` is the artist id; without it, the artist the user played most in the 7 days before
  today (the one played last wins a tie), and `404` without plays. Close artists are main artists
  that share genres with the seed (each shared genre weighs 1) and those the user played within 30
  minutes of a play of the seed (they weigh ln(1 + plays)); the seed weighs as the closest one, at
  least 1. The tracks of an artist share its weight, so an artist with many tracks does not fill
  the radio. The Artist page ("Radio dell’artista") and `getSimilarSongs` of Subsonic play it.

A mix is a weighted random draw without repeats, with dice made of the local date, the user, the
mix and the seed: it stays the same all day and changes the next. Plays and ratings count only up
to the start of the local day, so listening to a mix or rating a track does not change it: a track
rated 5 today joins "Solo 5 stelle" tomorrow; rating it 5 again keeps it. A track whose 5 is taken
away or changed today leaves it at once. Disabled and missing tracks are never in a mix; disabling a
track today takes only that track out of the radio.

Each mix gives `kind`, `artist` (the seed of the radio, else null), `track_count` and `covers`, the
albums of its first tracks, up to 4, each once. Each cover gives `album_id`, `cover_hash`,
`dominant_color` and `ambient_color`. Both colors are `#rrggbb` or null, as on Albums.
The list leaves out mixes without tracks. Its first mix is the featured one, which rotates every day.
A `seed` for another mix than `artist_radio` is `422 invalid_request`, an unknown artist `404`.

## Audiobooks

Every route below needs a session and the Audiobooks library. A user with only that library
can play and resume books. Missing books return 404. The music queue stays independent.

- `GET /api/audiobooks` returns `items` and `total`. Filter with `status` (not_started, in_progress,
  finished), `q` (title, authors, narrators, series or genre) and `narrator` (exact name).
  `author_id` selects books crediting a stable author ID in any position. `related_to` takes
  a book ID and returns books in its exact nonempty series or crediting its first author,
  including the source itself if either applies. Each book appears once. A missing source
  matches nothing. Both filters narrow the other query parameters.
  Sort by `title` (default), `author`, `added`, `duration`, `recent` (last progress update first)
  or `home` (the [Home](#home) listening groups).
  The final tie-breaker is ascending book ID. The count and page share a database snapshot and filters,
  including literal, case-insensitive Unicode search. Use `offset` and `limit` (1 to 200, default 50).
  To resume, ask for
  `?status=in_progress&sort=recent&limit=1`. Each card includes `author_ids`, the stable IDs in
  the same order as the names in `authors`. Both arrays are empty for an uncredited book.
- `GET /api/audiobooks/{id}` returns the same card as `book`, its ordered `files` and `chapters`,
  and `folder`, the directory of the first file relative to the audiobook root (empty at the root).
  The optional `import` gives provider, work_id, work_title, edition_id, mode, use_cover, imported_at
  and fetched_at. The ids are provider ids and both times are Unix seconds. The `use_cover` flag
  records the saved choice, retained when no cover is offered. The `cover_imported` flag reports
  whether the current cover came from Open Library, including a cover kept from an earlier import.
  File names are basenames. File order and chapter index start at zero. At a chapter boundary,
  take the new chapter. Seek in its `file_id` at `position_ms - start_ms + file_offset_ms`.
- Both list and detail include the current user's `favorite` flag and `rating` (1 to 5 stars or null).
  PUT or DELETE `/api/audiobooks/{id}/favorite` sets or clears the flag (204, idempotent).
  `PUT /api/audiobooks/{id}/rating` sets or changes the rating with `{"rating":4}` and clears it
  with `{"rating":null}` (204). A missing field or a value other than null or an integer from 1 to 5
  returns 422 `invalid_request`. For both actions, listen-only accounts get 403 `listener_readonly`
  and accounts without Audiobooks get 403 `forbidden_library`. Only this user's sessions receive
  `userdata.changed` with `kind` = `audiobook`, `id` and the new `favorite` or `rating` value.
- `GET /api/audiobooks/{id}/download` requires `download_originals` (403 `forbidden_permission`).
  It sends the original file or a streaming [ZIP in playback order](streaming.md#downloads).
  Without a configured audiobook folder it returns 404.
- `GET /api/audiobooks/{id}/cover?size=256` serves WebP at the usual [image sizes](images.md).
  An imported cover takes precedence over the file cover, including in Subsonic. The card reports its hash.
  List and detail cards include the cover's `dominant_color` and its `ambient_color` variant,
  darkened as needed for light text. Both follow the active cover, including after an import.
  They are `#rrggbb` strings or null if the active cover has no stored color.
- `GET /api/audiobooks/{id}/files/{file_id}/stream` uses the music [quality and seek
  parameters](streaming.md). Ask with HEAD for the stream profile. Originals support byte ranges.
  The server checks `unplayable` against each file's scanned codec, using the extension only
  when the codec is unknown. For a transcode, `offset` is in file seconds. Bitrates are unknown,
  so a cap requires ffmpeg.
  Both readers use a file opened beneath the audiobook root without following symlinks.
  Transcoding uses ffmpeg's seekable `fd:` input.
- `PUT /api/audiobooks/{id}/progress` accepts `{"position_ms":5500}` from the start of the book.
  With no saved position a book is unstarted. Saving the end always marks the book finished.
  Zero starts or restarts the book. With `book_auto_finish` enabled (the default), books longer
  than 120,000 ms also finish when a positive position leaves less than 120,000 ms to play.
  Shorter books and books of exactly two minutes stay in progress until the end so listeners
  can resume them. The same rules apply to Subsonic bookmarks. The server preserves the
  actual position, derives the chapter index
  and records start and update times in Unix seconds. With several devices the last one where the
  user chose a point counts, including a rewind.
  Send the file that plays and the point in it too, `"file":{"id":12,"position_ms":915000}`. The server
  then counts from the start this file has in the book now, so the place stays right when a scan finds
  or loses files before it during playback. Without `file`, or if the book no longer has it or it ends
  before that point, `position_ms` counts.
  While files of the book are missing, a position past its present end reads as that end. It
  is back [with the files](scan.md#audiobook-catalog), even after a save of that end, which
  marks the book finished. If `position_ms` equals `duration_ms` and `finished` is false, a
  client should neither resume from there nor save that position.
  Clients can include `"order":{"client_id":42,"sequence":1,"automatic":true}`. Pick a random
  integer for each page and increment the sequence for every save. For the eight most recently
  active pages per user and book, repeats and lower sequences return current progress without
  changing it, even if a different device has saved since then. This keeps a slow
  request from undoing a later pause sent while the page closes.
  Set `automatic` on a save the user did not ask for: a timer, a pause, a page hidden or closed.
  Leave it out for Play, a jump or a book marked as finished, so this page becomes the last one used.
  Requests for a book are handled one at a time, in the order they arrive:

  | Save | Answer |
  | --- | --- |
  | `automatic`, after a change by another page, by a client without `order`, by a Subsonic app or by a reset | 204, nothing changes: the user went on there, so stop playback without saving |
  | A `sequence` this page already sent, or a lower one | 200 with the current progress, nothing changes |
  | Any other, with or without `order` | 200, saved, also at an earlier position |

  Send every 15 seconds of playback and on pause. On pagehide use a same-origin PUT with
  `fetch` and `keepalive` for unsaved playback only. Opening a page never writes a position.
  [Audiobook playback](streaming.md#audiobook-playback) lists what the web player sends.
- `DELETE /api/audiobooks/{id}/progress` clears only this listener's position (204), including
  for listen-only accounts. The book returns to `not_started` with null progress. Bookmarks and
  save sequence numbers remain. A repeat or older save returns 404 while the position is absent,
  and an `automatic` one returns 204. A choice of the user with a higher sequence starts a new listen.

### Audiobook authors

`GET /api/audiobooks/authors` returns `items` in ID order, one entry per author credited on at
least one present book. Each has an integer `id`, a display `name`, the original `tag_name`,
an optional `sort_name` and an `image` (the portrait's SHA-256 or null). ASCII case variants
share an ID. All author routes require a session (401 `unauthorized`) and access to Audiobooks
(403 `forbidden_library`).
An unknown author or one without a present book returns 404 `not_found` on detail routes.

- `GET /api/audiobooks/authors/{id}/similar` returns an array in author ID order, empty
  for an unknown author or no matches. Each other author sharing a nonempty genre has
  an `id`, display `name`, `sort_name`, `image` and `count` of distinct books in those genres.
  The `titles` of all their available books include only `title`, `series`, `series_index` and
  `year`. The app uses those fields to choose the first title for the portrait in the
  listener's language, including books outside the shared genres.
- `GET /api/audiobooks/authors/{id}` adds the local plain-text biography `bio` (null if unavailable)
  and `linked`, which indicates whether the library has a catalog record for this author.
- `GET /api/audiobooks/authors/{id}/metadata` reads that saved record without contacting
  [Open Library](openlibrary.md#authors). It returns 404 if the author has no link.
- `PATCH /api/audiobooks/authors/{id}` requires the Admin role and Audiobooks access (403 `forbidden` or `forbidden_library`).
  Send `name`, `sort_name` or both. An omitted or null field stays unchanged. After trimming,
  an empty string restores the tag name or automatic sorting by surname. Unknown fields and
  names longer than 200 characters return 422 `invalid_request`. Success returns the updated
  detail (200) and emits `library.changed`. The book credits and their IDs stay unchanged.
- `GET /api/audiobooks/authors/{id}/image?size=256&v=<image>` returns a WebP portrait.
  The [image sizes and caching rules](images.md#endpoint) apply. A missing photo returns
  404 `not_found` and an invalid size returns 400 `bad_request`.
- `PUT /api/audiobooks/authors/{id}/image` accepts a raw JPEG, PNG or WebP up to 10 MiB.
  Larger bodies return 413 `payload_too_large` and unsupported or invalid images return
  422 `invalid_image`.
- `DELETE /api/audiobooks/authors/{id}/image` clears the portrait even if already absent.
  Both writes require the Admin role and Audiobooks access (403 `forbidden` or `forbidden_library`), respond with 204 and
  emit `library.changed`.

### Audiobook bookmarks

A bookmark belongs to one user and book. It leaves the resume position unchanged. As with that
position, one past the present end of the book reads as that end.

- `GET /api/audiobooks/bookmarks` returns the signed-in user's six newest bookmarks across
  available books, ordered by `created_at` and then `id`, both descending. Each bookmark includes
  `book_id` and `book_title`. An empty list means no bookmarks on available books.
- `GET /api/audiobooks/{id}/bookmarks` lists the user's bookmarks by position and then id.
- POST to that URL with `position_ms` from the start of the book and an optional `note`.
  The 201 response includes `id`, `position_ms`, `chapter_idx`, `note` and `created_at` (Unix seconds).
  Display the zero-based chapter index plus one. Empty or whitespace-only notes become null.
- `PATCH /api/audiobooks/{id}/bookmarks/{bookmark_id}` takes only `note`, including null to clear
  it, and returns the updated bookmark. DELETE at the same URL returns 204. Both return 404
  for a bookmark in another book or belonging to someone else.

## Audiobook library

The web app shows Audiobooks for accounts with that library enabled, independently of Music.
The page reads the catalogue in groups of 200. When the last view using a pending query
closes or the account changes, the app cancels the current request and discards the partial
result. A scan or library update also restarts an active first read. Each request uses
a separate read transaction. If a page reports a new total or repeats a book ID, the app
restarts once from the first page before reporting an inconsistent read. These checks
also apply to selections. Only complete results enter the cache.

The catalogue summary counts all books, chapters, hours
and distinct authors. As you scroll, the heading keeps those totals and the active filter in view.
Search titles, authors, narrators and series, or filter by listening status or series. Filter counts
always cover the full library. Series groups volumes by series and number.

Recently played puts the current book first, then books in progress, then other books in order of
last listen or addition. Other orders are recently added, title, first author and duration.
The A–Z index switches to title order and jumps to a book. Both title order and the index ignore
the initial Italian articles Il, Lo, La, Le, Gli, I and L’. The address keeps the sort, filter and
view. Small, medium and large portrait covers share the size preference with Albums.
List view shows title, author, narrator, chapter count, duration and listening progress beside
a play button. The account remembers the view between visits.
Open a title or cover for details, or press play to listen without leaving the list.
Follow an author credit on a card, in a row or on the book page to browse that author's
books. The book menu offers the same navigation, with a choice for each coauthor.
The heart toggles a personal favorite. More actions on a cover or the context menu of a row
lets you mark a book finished, reset it to not started or download it with permission.

### Browsing authors

The Authors page matches the IDs from `GET /api/audiobooks/authors` to the same paged catalogue.
It orders names by surname, listening time or last addition. A finished book contributes its full
duration, an unfinished one its saved position. Each coauthor receives credit, while the library
totals count every book once.

On Authors, Ctrl+K (⌘K on Mac) focuses the search field. It matches the display name, the original
tag name or any book title, ignoring case and accents. The genre filter and search narrow the
results together. Summary counts always cover the library. Leaving the page clears the search.

A single author page reads that author's books and the shared genre counts on entry.
Progress saved on another device sends no event. Reloading these books keeps the play
button and statistics current. A book page reads related titles for its series and
first author. It can reuse a complete catalogue cached for less than 30 seconds unless
an event has invalidated it. It looks up the source book there by ID so a recent scan
can change the series or credits. Selections have separate cache keys and cannot
replace the complete list.

### Book details and folders

Open a book to see its cover, authors, narrators, format, series and listening progress. The
background follows the cover color when the ambient preference is on. The plot comes from the
book description. Choose **Read more** to expand a long plot. Below it you can rate the book.
Choose the same star again to clear your rating. Listen-only accounts see neither ratings nor
the favorite button.

The progress bar marks chapter boundaries. The time left reflects your playback speed. Start
or resume playback, pause, or choose **From the beginning** to restart a book in progress.
The menu lets you mark a book as finished, reset progress or mark a finished book as not
started. Playing a finished book again starts at zero. Admins can choose **Open folder**
in the menu to browse the book's files.

The chapter list shows up to 12 chapters. For a book in progress it starts two chapters
before the current one. Either **Show** button reveals the entire list. Numbered placeholders
like “Track 09” use the localized chapter number. A single part appears as **Whole book**.
Select the current chapter to resume or pause. **Restart** plays it from its beginning.
Selecting another chapter starts it at the beginning. If you already had a saved or live
position, **Go back** restores it after a jump.

If files of the book are missing and your place was in them, the page says that the book ends
here and that your place is kept. **Resume** and a bookmark in the missing part play nothing
then, and **Go back** stops the chapter you jumped to. Your place moves only when you listen
from another point, a few seconds after you start, once **Go back** is gone. If you close the
book before that, your place stays.

On the **Bookmarks** tab, **New bookmark** saves your place immediately. It uses the live
position when the player has this book open and the saved position otherwise. Bookmarks
appear in listening order with the time within the chapter. Select a row to listen from
that point. Use **Edit note** to add or change a note, or **Delete bookmark** to remove it.

Details lists the available format, total length, chapter count, narrators, year, genre and
series. Follow the series link to see volumes in order, with unnumbered titles last. The
current volume is highlighted. Below the series you can find other books by the first
author, including collaborations. A book outside a series can also show other titles by
the same author.

For admins, the book's folder link opens its directory under **Library management** in Settings,
including for a book stored at the root. Both folder APIs still require the corresponding library
grant, independently of the web app's admin controls.

`GET /api/folders/audiobooks?path=` accepts a path relative to `audiobooks_dir`. Omit the path or
leave it empty to list the root. The response has one array, `entries`, with immediate subfolders
first, then files, each group sorted by name. Hidden entries and links outside the root are excluded.

- `name` is the file or directory name. `kind` is `folder`, `audio` or `other` (for example, cover art).
- `size` is the file size in bytes, zero for directories. `modified` is the last modification time
  in Unix seconds or null when unavailable.
- For a file in a scanned book, `book_id` and `title` identify the book and `duration_ms` is the
  file's duration. Other entries have null book fields and zero duration. Directories have no totals.

A missing directory or unconfigured root returns `404 not_found`. An invalid path, including one
that escapes the root, returns `400 invalid_path`.
