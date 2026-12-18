# Library API

The REST API of the music library feeds the pages of the web app: albums, artists, tracks,
genres and folders, with what each user did with them. Every route is under `/api` and declared in
`crates/melodico-server/src/routes/library.rs`. Reading needs the music library (`Library::Music`);
changing ratings, favorites and disabled tracks also needs a contributor role
([permissions](permissions.md)). The queries live in `melodico_core::library`.

The library hides what the scan marked missing: missing tracks, and albums without a present track.
The user data (ratings, favorites, plays) are those of the signed-in user.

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

## Albums

`GET /api/library/summary`: `{ albums, artists, tracks, duration_ms }`, the header of the Albums
page. `artists` counts the main artists of at least one album.

`GET /api/albums`: the album grid.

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
`genre` (the most frequent genre of its albums), `album_count`, `track_count`, and the user's
`plays` and `last_played_at` of the tracks where the artist is a main artist, and `added_at`.

`GET /api/artists/{id}`: the page of an artist: `artist` (an item of the list), `featured_count`,
`duration_ms` (the length of its tracks as a main artist),
the user's `rating` and `favorite`, and

- `top_tracks`: "Brani più ascoltati", the 5 tracks of the artist (as main artist or guest) the user
  played most;
- `albums`: "Album nella tua libreria", the albums of the artist as main artist, the newest first;
- `collaborations`: "Collaborazioni", the tracks where the artist is a guest, a main artist on an
  album of another artist, or a main artist with a guest ("Con …"), the newest first;
- `similar`: "Nella tua libreria, stesso genere", up to 12 other main artists whose `genre` is the
  artist's, the most played first, and `similar_count`, all of them.

An artist with no present track or album is `404 not_found`.

## Tracks and genres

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

Filters: `genre` (a genre of the track), `year_from`, `year_to`, `min_rating` (1 to 5; 1 for every
rated track), `favorites=true`, `unplayed=true` (never played by the user), `disabled=true`
(disabled by the user), `quality` (`hires`, `lossless` or `lossy`), `folder` (the tracks below this
folder of the music folder, as `path` of `GET /api/folders`: "Riproduci" of the Folders page).

`GET /api/tracks/{id}/stream`: the original file of the track, with ranges for seeking
([streaming.md](streaming.md)).

`GET /api/tracks/{id}/download` and `GET /api/albums/{id}/download`: the original file of a track,
or a ZIP of an album, to save; they need the permission `download_originals`
([streaming.md](streaming.md#downloads)).

`GET /api/genres`: the genres of the present tracks, by name, each with `album_count`,
`artist_count` and `track_count`: the items the `genre` filter of albums, artists and tracks keeps.

## Folders

`GET /api/folders?path=`: a folder of the music folder (`music_dir`) as the disk has it, for the
Folders page. `path` is relative to the music folder, with `/` between names; empty or absent for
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
([scan.md](scan.md#api)): the same checks of `path`, then a scan of that folder only.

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
  `nowplaying.changed` with every entry ([architecture.md](architecture.md#events)): the Users page
  shows who is connected and playing. An update of the position alone sends nothing. Other users
  never receive it.

## Home

`GET /api/me/home?tz=<IANA zone>` gives the music and radio statistics of the signed-in user
from `melodico_core::home`. Days, weeks and months are those of `tz`, such as
`Europe/Rome`: the web app sends the zone of the browser. A missing `tz` is `400`, an unknown one
`422 invalid_request`. The server uses the system time zone database and, where the system has none
(a container image), the one built into the binary.

- `rhythm`: the plays of the last 8 weeks by local weekday (`heatmap[0]` is Monday) and hour, 7 × 24
  counts, and `peak`, the 3 hours in a row (across midnight too) with the most plays:
  `start_hour`, `end_hour` (exclusive) and `period` (`morning` 5–11, `afternoon` 12–17,
  `evening` 18–22, `night`, from the middle hour), or null without plays. The earliest window wins
  a tie.
- `week`: the milliseconds listened since Monday 00:00, `days_ms` for each day from Monday, and
  `previous_ms`, those of the week before up to the same point of the week. `change_percent`
  compares the two, rounded; null when the week before has nothing.
- `artist_of_month` and `album_of_month`: the most played since the first of the month, with
  `plays`, counting only tracks in the library; the artists are the primary artists of the tracks,
  as on the Artists page. A tie goes to the one played last. Null without plays.
- `resume`: the album of the current track of the user's saved queue (`GET /api/me/queue`), with
  that track (`track_id`, `track_number` in the order of the album page) and `percent`, the time
  of the album listened up to the position in that track. Null without a queue, when the
  queue does not hold every present track of the album in album order around that track (a
  track played alone, or the album shuffled, is no album to resume), and when the last track of
  the album played to within 5 s of its end.
- `last_radio`: the last station listened, as in `GET /api/radio/history`.
- `recently_added`: the 5 albums with tracks added last; `playlists`: the 4 playlists of the user
  changed last, as in `GET /api/playlists`.
- `welcome.new_albums`: the albums added since the start of the last scan that ended well.

Every user signed in may ask. Without the music library every part but `last_radio` is empty;
without the radio library `last_radio` is null ([permissions.md](permissions.md)).

For accounts with Audiobooks, Home also reads
`GET /api/audiobooks?status=in_progress&sort=recent&limit=1`. Its total counts unfinished books
the user has started. The first result supplies the latest book, authors, optional narrators,
chapter number (saved index plus one), percentage and remaining content time (duration minus
absolute position). During playback these values follow the player's clock. The web app refreshes
the query after saving progress. The album and book can both be resumed. Book progress is a
position that can move backwards or skip ahead, so it contributes no plays to the music heat map
or minutes to the weekly music total.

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
albums of its first tracks (`album_id`, `cover_hash`), up to 4, each once. The list leaves out a
mix without tracks; its first mix is the featured one, which rotates every day. A `seed` for
another mix than `artist_radio` is `422 invalid_request`, an unknown artist `404`.

## Audiobooks

Every route below needs a session and the Audiobooks library. A user with only that library
can play and resume books. Missing books return 404. The music queue stays independent.

- `GET /api/audiobooks` returns `items` and `total`. Filter with `status` (not_started, in_progress,
  finished), `q` (title, authors, narrators, series or genre) and `narrator` (exact name).
  Sort by `title` (default), `author`, `added`, `duration` or `recent` (last progress update first).
  Use `offset` and `limit` (1 to 200, default 50). To resume, ask for
  `?status=in_progress&sort=recent&limit=1`.
- `GET /api/audiobooks/{id}` returns the same card as `book`, its ordered `files` and `chapters`,
  and `folder`, the directory of the first file relative to the audiobook root (empty at the root).
  File names are basenames. File order and chapter index start at zero. At a chapter boundary,
  take the new chapter. Seek in its `file_id` at `position_ms - start_ms + file_offset_ms`.
- `GET /api/audiobooks/{id}/cover?size=256` serves WebP at the usual [image sizes](images.md).
- `GET /api/audiobooks/{id}/files/{file_id}/stream` uses the music [quality and seek
  parameters](streaming.md). Ask with HEAD for the stream profile. Originals support byte ranges.
  The server checks `unplayable` against each file's scanned codec, using the extension only
  when the codec is unknown. For a transcode, `offset` is in file seconds. Bitrates are unknown,
  so a cap requires ffmpeg.
  Both readers use a file opened beneath the audiobook root without following symlinks.
  Transcoding uses ffmpeg's seekable `fd:` input.
- `PUT /api/audiobooks/{id}/progress` accepts `{"position_ms":5500}` from the start of the book.
  With no saved position a book is unstarted. Zero starts or restarts it. Its duration marks
  it finished. Other valid positions are in progress. The server derives the chapter index
  and records start and update times in Unix seconds. The last write wins, including a rewind.
  Clients can include `"order":{"client_id":42,"sequence":1}`. Pick a random integer for each
  page and increment the sequence for every save. For the eight most recently active pages
  per user and book, repeats and lower sequences return current progress without changing it,
  even if a different device has saved since then. This keeps a slow
  request from undoing a later pause sent while the page closes.
  Send every 15 seconds of playback and on pause. On pagehide use a same-origin PUT with
  `fetch` and `keepalive` for unsaved playback only. Opening a page never writes a position.

### Audiobook bookmarks

A bookmark belongs to one user and book. It leaves the resume position unchanged.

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
The library searches titles, authors, narrators and series, and filters books by listening status
or series. It reads the catalogue in pages of 200 for totals and ordering. The featured book is
the current player selection, otherwise the most recently played unfinished book. With no such
progress the page offers a new book. The bookmarks tab shows positions in the featured book.
Recent bookmarks across the library open their respective books at the saved position.

### Book details and folders

Open a book for its chapters, notes, files and related titles. The bookmark dialog captures the
position when it opens so playback can continue while you write. A saved bookmark starts the book
at that position. The menu can mark a book finished. Playing it again starts at zero.

Folders has separate roots for Music and Audiobooks. When both are available, the root links
switch libraries. Signed-in clients check `features.audiobooks` in the server info for a configured
root in addition to the user’s permission. The book's folder link selects Audiobooks directly, including for a book stored
at the root. `GET /api/folders/audiobooks?path=` requires the Audiobooks library and accepts a
path relative to `audiobooks_dir`. The response contains immediate subfolder names in `folders`
and indexed, present files in `files`, each with `name`, `book_id`, `title` and `duration_ms`.
Hidden entries and links outside that root are excluded. The music endpoint retains its own grant.
