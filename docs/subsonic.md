# Subsonic API

The apps (Substreamer, Symfonium, Feishin) use the Subsonic 1.16.1 API with the OpenSubsonic additions at
`/rest`. The code is in
`crates/melodico-server/src/subsonic.rs` and the modules under `crates/melodico-server/src/subsonic/`.

## Connecting an app

1. In the web app, open **Settings › Preferences › Keys for the apps** and create a key with
   the name of the device. The key is shown once.
2. In the app, add a Subsonic server (OpenSubsonic where the app offers it) with the address of
   melodico (`public_url`, without `/rest`), the username, and the key as the password.
3. A user needs the permission `app_access` for keys and access to each library they use.

Apps that offer a key (`apiKey`) use it alone; the others send the key as the password, as a salted
token or in clear. The password of the account never works on `/rest`.

## Routes and parameters

- Each method answers at `/rest/{method}` and `/rest/{method}.view`, for example `/rest/ping.view`.
- `GET` with the parameters in the query, or `POST` with the parameters in an
  `application/x-www-form-urlencoded` body (the extension `formPost`). The query and the form are read
  together.
- `/rest` uses no cookie, so it has no CSRF check. Its requests have the 30 s limit and the 1 MiB body
  limit of the API. Reading a form body has both limits even for `stream` and `download`, which
  otherwise have no API timeout.
- The logs show the path of a request, never its query or its body, where the apps send their
  credentials.

| Parameter | Meaning |
| --- | --- |
| `c` | The app, for example `Substreamer`. Required. |
| `v` | The version of the API the app speaks, for example `1.16.1`. Required. Major `0`: error 20; major above `1` or `1.17` and newer: error 30. |
| `f` | `xml` (the default) or `json`. Any other value gives XML. |

## Sign-in

Apps sign in with the key of the app ([auth.md](auth.md), "Keys for the apps"), never with the account
password and never with a cookie (`crate::subsonic::auth`, which calls `melodico_server::app_auth`):

| Parameters | Mechanism |
| --- | --- |
| `apiKey` | The key (OpenSubsonic `apiKeyAuthentication`). `u`, `p`, `t` or `s` with it: error 43. |
| `u`, `t`, `s` | `t` is the hex MD5 of the key followed by the salt `s`. |
| `u`, `p` | The key, in clear or as `enc:` and its hex. |

- `p` with `t` or `s` is error 43. Without `apiKey` and `u`, or without `p` and `t`, or `t`
  without `s`: error 10.
- A wrong `apiKey`, revoked or of a disabled user, is error 44; wrong `u` credentials are error 40.
- A right key of a user without the permission `app_access` is error 50.
- Wrong credentials count towards the limits of the apps, apart from those of the web sign-in: an
  address with too many failures gets HTTP 429 with `Retry-After` and error 0, but a right key always
  passes.
- The server records the parameter `c` and the address of the app with the key at most once a
  minute. The lists of keys and devices show this information.

## Answers

The API envelope is a `subsonic-response` with `status` (`ok` or `failed`), `version` `1.16.1`, `type`
`melodico`, `serverVersion` (the version of melodico) and `openSubsonic` `true`.

- XML: `text/xml; charset=utf-8`, the namespace `http://subsonic.org/restapi`; scalar fields are
  attributes, lists are repeated elements.
- JSON: `application/json`, `{"subsonic-response": {...}}`; lists are always arrays.

A method builds its answer once, as JSON (`subsonic::response::Payload`), and `subsonic::response`
writes it in either format: in XML a scalar field is an attribute, the field `value` is the text of its
element, an object is a child element and an array gives one child element per item.

## Methods

| Method | Answer |
| --- | --- |
| `ping` | Nothing but the envelope: the sign-in works. |
| `getLicense` | `license` with `valid` `true`. |
| `getOpenSubsonicExtensions` | `apiKeyAuthentication`, `formPost`, `indexBasedQueue`, `songLyrics` and `transcodeOffset`, each in version 1. Public: it needs no sign-in, `c` or `v`. |
| `getLyricsBySongId` | Song `id` with music access. `lyricsList.structuredLyrics` holds [local lyrics](lyrics.md) with language `und` and line starts in milliseconds when synced. An empty list means no text is available. No online lookup. |
| `getMusicFolders` | Only the enabled folders, `1` "Musica" and `2` "Audiolibri". |
| `getBookmarks`, `createBookmark`, `deleteBookmark` | Read, update or clear audiobook progress ([Audiobooks](#audiobooks)). |
| `getUser` | The user `username`: one's own, or anyone's for an admin; another user is error 50 for others, an unknown user error 70 for an admin. |
| `stream` | The track or audiobook file `id` within the user's maximum quality ([Streams and downloads](#streams-and-downloads)). |
| `download` | The original file of the track `id`, or the ZIP of the album `al-…` ([Streams and downloads](#streams-and-downloads)). |
| `hls.m3u8` | Error 0: HLS is not supported, the apps play with `stream`. |
| `getCoverArt` | The image of `id` as a JPEG ([Covers](#covers)). |
| `getAvatar` | Error 0: avatars are not supported. |
| `getIndexes` | `indexes`: `lastModified` (Unix ms of the last change of an album or artist, or of the end of the last scan), `ignoredArticles`, and `index`: the main artists (those with an album) by letter. With `ifModifiedSince` not older than `lastModified`, `index` is empty. |
| `getArtists` | `artists`: `ignoredArticles` and the same `index`, of `ArtistID3`. |
| `getArtist` | The artist `id` and its albums (`album`, `AlbumID3`). A guest is found, with no album. |
| `getMusicDirectory` | `directory` `id`: for an artist its albums as folders, for an album its songs. |
| `getGenres` | Each genre of the present tracks: the name as text, `songCount` and `albumCount`. |
| `getAlbum` | The album `id` (`AlbumID3`) and its songs (`song`). |
| `getSong` | The song `id`. |
| `getAlbumList`, `getAlbumList2` | `albumList` (folders) or `albumList2` (`AlbumID3`): `size` albums (10, at most 500) after `offset`, by `type` (below). |
| `getRandomSongs` | `randomSongs`: `size` random songs (10, at most 500), of `genre`, `fromYear` and `toYear` when given. |
| `getSongsByGenre` | `songsByGenre`: `count` songs (10, at most 500) of `genre` after `offset`, by id. |
| `getStarred`, `getStarred2` | `starred` or `starred2`: the favorite artists, albums and songs of the user, the latest first. |
| `getTopSongs` | `topSongs`: the songs of the artist named `artist` that the user played most, `count` (50) of them. None before a play. |
| `getArtistInfo`, `getArtistInfo2` | `artistInfo` or `artistInfo2`: the artist profile’s `biography` (empty when unavailable), the image of the artist when it has one, and up to `count` (20) `similarArtist`. |
| `getAlbumInfo`, `getAlbumInfo2` | `albumInfo`: empty `notes` and the cover of the album when it has one. |
| `getSimilarSongs`, `getSimilarSongs2` | `similarSongs` or `similarSongs2`: `count` (50) songs of the artist radio of the song, album or artist `id` (below). |
| `search2`, `search3` | `searchResult2` (folders) or `searchResult3` (ID3): the artists, albums and songs that hold `query` (below). |
| `getPlaylists` | `playlists`: the playlists of the user and those shared by others, the last changed first ([Playlists](#playlists)). |
| `getPlaylist` | `playlist` `id` with its songs (`entry`); a smart playlist computed now. |
| `createPlaylist` | A new playlist `name` with the songs `songId`, or the songs of the playlist `playlistId` replaced: the `playlist` with its songs. |
| `updatePlaylist` | Changes the playlist `playlistId`: `name`, `comment`, `public`, `songIdToAdd`, `songIndexToRemove`. |
| `deletePlaylist` | Deletes the playlist `id`. |
| `star`, `unstar` | The songs, albums and artists of `id`, `albumId` and `artistId` become favorites, or stop being favorites ([Favorites, ratings and plays](#favorites-ratings-and-plays)). |
| `setRating` | The rating `rating` (1-5) of the song, album or artist `id`; `0` removes it. |
| `scrobble` | A play of each song `id` at its `time`; with `submission=false`, the song that plays now. |
| `getNowPlaying` | `nowPlaying`: the songs that play now on the devices of the user, of every user for an admin. |
| `getPlayQueue`, `getPlayQueueByIndex` | `playQueue` or `playQueueByIndex`: the queue of the user, that of the web app ([Queue](#queue)). |
| `savePlayQueue`, `savePlayQueueByIndex` | Replaces the queue with the songs `id`, the current one (`current` or `currentIndex`) and `position`. |
| `getScanStatus` | `scanStatus`: `scanning`, and `count`, the files of the running scan, else of the last one ([Scan](#scan)). |
| `startScan` | Starts a scan of the configured music and audiobook folders unless one is running. Returns `scanStatus`. |
| `getInternetRadioStations` | `internetRadioStations`: the favorite stations of the user, then the published personal stations, each with a signed `streamUrl` ([Internet radio](#internet-radio)). |
| `createInternetRadioStation`, `updateInternetRadioStation`, `deleteInternetRadioStation` | Error 50: the stations are managed in the web app. |
| any other | Error 0: not supported. |

The library methods check the selected library on every request. Access without the library
returns error 50. Browsing without a folder selection defaults to music.

### Audiobooks

Use `musicFolderId=2` for `getIndexes`, `getArtists`, `search2`, `search3`, `getAlbumList` or
`getAlbumList2`. Album lists support newest, alphabeticalByName, alphabeticalByArtist and byGenre.
Other list types give an empty list for audiobooks. `getMusicDirectory` with `id=2` lists the books.
The first author groups books like an artist. Open an author with `getArtist` or
`getMusicDirectory`, a book with `getAlbum` or `getMusicDirectory`. A file appears as one
song of type `audiobook`, including a whole M4B with internal chapters. Use the file id for
`getSong` and `stream`. The usual quality limits, ranges and `timeOffset` apply. Either the book
or file id works for `getCoverArt`. A folder selection cannot override an id from the other library.

Each book with progress has one entry in `getBookmarks`. Its `position` and the `position`
sent to `createBookmark` are milliseconds within the file named by `entry.id` and `id`,
respectively. The song field `bookmarkPosition` is in whole seconds. A write moves the same
resume position as the [web player](library-api.md#audiobooks) and always counts, also at an earlier
point. A browser still playing the book then pauses at its next save. When a write crosses to another
file the entry follows it. `deleteBookmark` clears progress only if the given file still holds
that position. While files of a book are missing, a position in them shows at the end of the
last file. An app that opens it has nothing left to play, so deleting that entry or saving the
same end again changes nothing: the position is back [with the files](scan.md#audiobook-catalog).
The web player's personal notes are separate and stay private.

### Folders and indexes

An album is a folder, so `getIndexes` and `getMusicDirectory`
show three levels: the main artists, their albums, the songs of an album (by disc, then track). An album
folder has its artist as `parent`, a song its album.

The indexes list only main artists, never guests (`feat.`). An artist sorts by its name folded (no case,
no accents) without a leading article of `ignoredArticles`, then goes under the first letter of that
name, upper case, or under `#` when the name does not start with a letter: "The Beatles" is under "B".
`ignoredArticles` is [`subsonic.ignored_articles`](configuration.md#subsonicignored_articles).

### Songs, albums and artists

Every song, album and artist carries what the user has done with it: `starred` (when it became a
favorite), `userRating` (1-5), and for songs and albums `playCount` and `played` (the last play).
Dates are ISO 8601 in UTC. A field without a value is left out.

A song (`Child`) has the fields of Subsonic 1.16.1 and those of OpenSubsonic:

| Field | Value |
| --- | --- |
| `id`, `parent`, `albumId`, `artistId` | `tr-N`, the album `al-N` twice, the first main artist |
| `title`, `album`, `track`, `discNumber`, `year`, `genre` | From the tags; `genre` is the first genre |
| `artist`, `displayArtist` | The main artists, then `feat.` and the guests: "Miles Davis feat. John Coltrane" |
| `artists` | The main artists and the guests, `{id, name}` |
| `albumArtists`, `displayAlbumArtist` | The artist of the album |
| `genres` | Every genre, `{name}` |
| `duration`, `bitRate`, `size` | Seconds, kbit/s, bytes |
| `bitDepth`, `samplingRate`, `channelCount` | Of the original file |
| `suffix`, `contentType`, `path` | The extension, the MIME type of the container, the path in the library |
| `coverArt` | `al-N` when the album has a cover |
| `created` | When the scanner found it |
| `type`, `mediaType`, `isDir`, `isVideo` | `music`, `song`, `false`, `false` |

An album has `id`, `name` (`AlbumID3`) or `title` and `isDir` (folder), `artist`, `artistId`,
`artists`, `displayArtist`, `year`, `genre`, `genres`, `songCount`, `duration`, `created`,
`coverArt` and `isCompilation`. An artist has `id`, `name`, `albumCount` and `coverArt`.

The roles of `getUser` come from the rights of the user ([permissions.md](permissions.md)):

| Role | Value |
| --- | --- |
| `adminRole`, `settingsRole` | An admin |
| `streamRole`, `scrobblingEnabled` | Always |
| `downloadRole` | The permission `download_originals` |
| `coverArtRole` | An admin with Music or Audiobooks access |
| `playlistRole`, `commentRole` | Not a listener (the role contributes) |
| `uploadRole`, `podcastRole`, `jukeboxRole`, `shareRole`, `videoConversionRole` | Never |

`folder` lists the folders of `getMusicFolders`; `email` is there when the user has one.

### Lists

The music library supports these types of `getAlbumList` and `getAlbumList2` for albums with a present track.

| Type | Order |
| --- | --- |
| `random` | Random |
| `newest` | The latest added first |
| `highest` | The albums the user rated, the best first |
| `frequent` | The albums the user played, the most played first |
| `recent` | The albums the user played, the last played first |
| `alphabeticalByName` | By title |
| `alphabeticalByArtist` | By artist, then title |
| `starred` | The favorite albums of the user, the latest first |
| `byYear` | The years from `fromYear` to `toYear`, both required; descending when `fromYear` is the later |
| `byGenre` | The albums with a song of `genre` (required), by title |

Another type is error 0, a missing `type`, `fromYear`, `toYear` or `genre` error 10. Names of genres
and artists match without case. `getRandomSongs` and `getSimilarSongs` skip the songs the user
disabled.

Similar artists are the main artists that share the most genres with the artist. Similar songs are
those of the artist radio of the mixes ([library-api.md](library-api.md), "Mixes") of the main artist
of the song, of the album (the one of most of its songs) or of the artist, drawn for the day in UTC,
as the apps send no time zone; a song is never similar to itself.
Biographies come from local artist profiles. Album notes are empty. The images of `getArtistInfo` and `getAlbumInfo` are URLs of
`getCoverArt` in three sizes (300, 600 and 1200 pixels), signed in with the credentials of the request,
at `public_url`, else at the `Host` of the request over HTTP. In XML their fields are child elements
with text, in the order of the schema of Subsonic.

### Search

`search2` and `search3` search as the web app does ([search.md](search.md)): the names that hold
`query`, whatever the case and the accents, the best match first (the whole name, its start, elsewhere),
then by name and id. Each kind has its count and offset: `artistCount`, `albumCount` and `songCount`
(20 each, at most 10,000), `artistOffset`, `albumOffset` and `songOffset` (0). A count of 0 skips the
kind. Artists are those the library shows, guests included.

The apps copy the library with an empty query: no `query`, an empty one, or `""` (quotes and spaces
around the query are dropped). It gives every artist, album and song by id, which never changes, so the
pages neither repeat nor skip an item while the library stays the same.

### Playlists

The playlists are those of the web app ([playlists.md](playlists.md)): an app sees the playlists of
its user and those that other users share; `username` of `getPlaylists` is ignored. A playlist
(`Playlist`) has:

| Field | Value |
| --- | --- |
| `id`, `name`, `owner` | `pl-N`, its name, the username of its owner |
| `comment` | The description; "Smart" for a smart playlist |
| `public` | Shared with every user |
| `songCount`, `duration` | Its songs and their length in seconds. `getPlaylists` counts the whole playlist, as the web app does: the tracks missing from the library of a manual playlist, every match of a smart one; `getPlaylist` counts the songs it gives |
| `created`, `changed` | ISO 8601 in UTC |
| `coverArt` | `pl-N` when it has a cover |
| `readonly` | `true` for a smart playlist and for a playlist of another user |

`getPlaylist` lists the available songs in order (`entry`, as `Child`), a song as many times as
it is there; a track missing from the library is left out. A smart playlist is computed when it is
read, with the ratings, plays and favorites of its owner ([smart-playlists.md](smart-playlists.md)),
and gives its first 5,000 songs: one without a limit can hold the whole library.

The changes are those of the owner in the web app, and need what they need there:

- `createPlaylist`, `updatePlaylist` and `deletePlaylist` need a contributor (not a listener) of the
  music library: else error 50.
- A playlist of another user, shared, and a smart playlist, also one's own, are read-only: changing,
  replacing or deleting it is error 50. A playlist the user does not see is error 70.
- `public` (`true` or `false`) needs the permission `share_playlists` (else error 50).
- `songIndexToRemove` counts from 0 the songs of `getPlaylist`, so a missing track is not counted;
  the indexes may come in any order, each once. `songIdToAdd` adds at the end, after the removals.
  One change applies all the parameters or none: an index out of range is error 0, a song that is
  not in the library error 70.
- `createPlaylist` with `playlistId` replaces every song, `songId` in that order; without
  `songId` it empties the playlist. A `name` with it is ignored.
- Each change updates the web app at once (`playlist.changed`) and makes the collage again.

### Favorites, ratings and plays

Favorites, ratings and plays are those of the web app: the apps change them through the same
services (`melodico_core::library::user_data` and `plays`), so a rating given in an app shows in the
web app and the other way round. Each change of a favorite or a rating sends `userdata.changed` to
the open views of the user, as the web app does ([library-api.md](library-api.md)).

- `star`, `unstar` and `setRating` need a contributor (not a listener) of the music library: else
  error 50. Their ids are songs `tr-…`, albums `al-…` and artists `ar-…`; another id, a song
  missing from the library or an album without songs is error 70. `star` and `unstar` take
  `id`, `albumId` and `artistId` many times, at least one of them (else error 10).
- `setRating` with a rating above 5, or not a number, is error 0.
- `scrobble` is for every user with the music library, a listener too. With `submission` (the
  default) each song `id` is a play ([library-api.md](library-api.md#plays)): `time`, Unix
  milliseconds, is when it played (now without it), the time listened is the length of the song, and
  the client is the parameter `c`. The same play sent again counts once. With `submission=false`
  the last song `id` plays now on the key of the app, and nothing is recorded.
- `getNowPlaying` shows the register of the web app ([library-api.md](library-api.md#now-playing)):
  one entry per web session or app key. A web entry lasts until 90 seconds without an update; an app
  entry lasts as long as its song, at least 90 seconds, since an app tells the song once, when it
  starts, and sends no heartbeat. Each entry is the song
  (`Child`) with `username`, `minutesAgo` since the last update, `playerName` (the client) and
  `playerId`, its place in the list: the register has no number for a device.

### Queue

The queue is the one the web player keeps on the server ([streaming.md](streaming.md#queue)): a queue
saved in an app comes back in the browser, and the other way round. A save of an app always counts: a
browser still playing its own queue leaves that of the app as it is, until the user plays or changes
something there. The methods need the music library (else error 50), a listener's too.

- `getPlayQueue` gives `playQueue`: `entry`, the songs (`Child`) still in the library, in order;
  `current`, the song that plays; `position` in it, in milliseconds; `username`; `changed`, when
  it was saved; `changedBy`, the client that saved it (`c`, or "melodico web"). Before any client
  saves a queue the answer has no `playQueue`.
- `savePlayQueue` takes the songs `id`, repeated, in order, `current` (one of them, required with
  songs) and `position` (0 without it). `current` outside the songs, or missing, is error 10; an id
  that is not a song error 70; a negative `position` error 0. No `id` empties the queue.
- A song can be in the queue twice, which `current` cannot tell apart (the first one plays). The
  extension `indexBasedQueue` does: `savePlayQueueByIndex` takes `currentIndex` from 0 instead of
  `current` (outside the songs, or missing: error 10), and `getPlayQueueByIndex` gives
  `playQueueByIndex` with `currentIndex`.

### Scan

`getScanStatus` and `startScan` show and start the scan of the web app ([scan.md](scan.md)).
`getScanStatus` is for every user. `startScan` needs the permission `start_scan` (else error 50); while
a scan runs it starts none and gives the status of that one.

### Internet radio

`getInternetRadioStations` needs the Radio library (else error 50). It gives the favorite stations of
the user, in their order, then the personal stations an admin published ([radio.md](radio.md)), each
once. A station (`internetRadioStation`) has `id` (the uuid of radio-browser, or the random uuid of a personal
station), `name`, `streamUrl` and, when it has one, `homePageUrl`.

`streamUrl` is `{base}/rest/radio/{key}/{station}?sig={signature}`, where `base` is `public_url`, else
`http://` and the `Host` of the request, and `key` the id of the app key that signed in. The signature
is the HMAC-SHA256 of the station id, in hex, with a key derived from the app key (HMAC-SHA256 of the
app key and `melodico signed address v1`): the address holds neither the app key nor a password, and an
app opens it without signing in, as players open a stream.

The address plays the station through the server as the web player does ([radio.md](radio.md)): the
same stream limit, history and title events, and no API timeout. It answers 403 when `sig` is missing
or is not that of the station with that key, when the key is revoked or unknown, or when its user is
disabled or has lost the apps or the Radio library. Revoking the key in the web app stops every address
it signed. Creating, changing or deleting a station from an app is error 50.

## Ids

| Id | Names |
| --- | --- |
| `tr-42` | The track 42 |
| `al-42` | The album 42 and its folder |
| `ar-42` | The artist 42 |
| `pl-42` | The playlist 42 |
| `ba-42` | The author group whose first present book has id 42 |
| `ab-42` | Audiobook 42 |
| `bf-42` | Audiobook file 42 |

The audiobook root also accepts `id=2` in `getMusicDirectory`. Unrecognized library ids such as
`42`, `al-` or `xy-1` give error 70.

## Streams and downloads

`stream` and `download` send the file itself; an error is an answer in the envelope, as for the
other methods. They share the code of the web player and of the downloads
([streaming.md](streaming.md)): ranges, `ETag`, the transcode slots (HTTP 503 with `Retry-After`
when every slot is taken) and the end of ffmpeg with the app. A `HEAD` of `stream` gives the
headers without starting a transcode. They have no API timeout: a stream ends when the app leaves or
the server stops. Music streams and downloads need the music library. Streaming an audiobook file
requires Audiobooks instead. Missing library access gives error 50.

`stream` takes:

| Parameter | Meaning |
| --- | --- |
| `id` | The track `tr-…` or audiobook file `bf-…`. Required (error 10); a missing or unknown track, or an id of another kind, is error 70. |
| `maxBitRate` | The highest bit rate the app wants, in kbit/s; `0` for no limit. Not a number: error 0. |
| `format` | `mp3`, `opus` (in Ogg) or `raw`, the original file. Any other value, as `flac`, leaves the choice to the server. |
| `timeOffset` | Where a transcode starts, in seconds (the extension `transcodeOffset`); the original file ignores it, the app seeks there with `Range`. A nonnumeric value or a negative or nonfinite transcode offset gives error 0. |
| `estimateContentLength` | `true`: a transcode in MP3 has a `Content-Length`, its bit rate times the time left and half a second more, so the end is not cut, and exactly that many bytes, padded with zeros. One in Opus never has it: its bit rate varies and can be twice the nominal one. |

The [quality policy](streaming.md#quality-policy) decides what plays from `maxBitRate` and
`format`: the app can lower the user's maximum quality, never raise it. `format=raw` from a user
whose maximum quality is not `original` is error 50; a maximum that needs a transcode on a server
without ffmpeg is error 0. `X-Melodico-Stream` tells what plays, as on the web.

`download` needs the permission `download_originals` (else error 50). Its `id` is a track `tr-…`, sent
as `GET /api/tracks/{id}/download` sends it, or an album `al-…`, sent as the ZIP of
`GET /api/albums/{id}/download`. Another id, or an unknown one, is error 70.

## Covers

`getCoverArt` sends a JPEG (`image/jpeg`, quality 85) of the [image service](images.md), which keeps
it in its cache on disk. Music images need the music library. Book covers need Audiobooks. Missing
library access gives error 50.

| `id` | Image |
| --- | --- |
| `ab-…`, `bf-…` | The current audiobook cover, including any imported cover |
| `al-…` | The current album cover, including any imported cover |
| `tr-…` | The cover of the album of the track |
| `ar-…` | The picture of the artist when it has one (`artists.image_ref` not null, as `coverArt` says): `artists/{image_ref}.jpg` in the [Deezer archive](deezer.md#local-archive), read and never downloaded |
| `pl-…` | The cover of a playlist the user sees: its collage or the uploaded or generated image chosen for it ([playlists.md](playlists.md#covers)) |

`size` is the longest side the app wants: melodico sends the smallest size of the service (64, 128,
256, 512 or 1024) that is at least as large, else 1024; without `size`, or with `0`, 1024. An
image smaller than the size keeps its size. `size` that is not a number is error 0.

The answer has `ETag: "<hash of the source>-<size>"` and `Cache-Control: private, no-cache`: the URL
holds the credentials of the app, and a new scan can change the cover. An `If-None-Match` with the
`ETag` gets 304. An id without an image (an album without a cover, an artist without a picture, a
playlist without a cover or that the user does not see, an unknown id) is error 70.

## Errors

Subsonic errors normally return HTTP 200 with `status` `failed` and `error` `{code, message}`:

| Code | Meaning |
| --- | --- |
| 0 | Generic error: an unknown method, a version that is not a version, a failure of the server |
| 10 | A required parameter is missing |
| 20 | Incompatible version: the app must upgrade |
| 30 | Incompatible version: the server must upgrade |
| 40 | Wrong username or password |
| 41 | Token authentication not supported (never sent by melodico) |
| 42 | Authentication mechanism not supported (never sent by melodico) |
| 43 | Conflicting authentication mechanisms |
| 44 | Invalid API key |
| 50 | The user may not do this |
| 70 | Not found |

## Apps tested

The suites `crates/melodico-server/tests/subsonic_app_*.rs` replay what each reference app asks, on the
library of the tests, and check every JSON answer against the OpenSubsonic schemas of its method
(`tests/fixtures/opensubsonic`, Apache 2.0, from the OpenSubsonic repository). They run with the other
tests of the workspace.

| App | Sign-in | What the suite replays |
| --- | --- | --- |
| Substreamer (Android) | `u`, `t`, `s`: the key as the password of a salted token | `ping`, `getMusicFolders`, `getIndexes` (again with `ifModifiedSince`, and in XML), `getMusicDirectory` of an artist and of an album, `getAlbumList2` (`newest`, `recent`), `stream`, `scrobble` (now playing, then the play), `getNowPlaying`, `star`, `getStarred2` |
| Symfonium (Android) | `apiKey` | The library copied with `search3` and the empty query `""`, by pages of 1 and of 500; `getAlbumList2` page by page; `getCoverArt` at 128 and 500 pixels and without `size`; `scrobble` of the song that plays and `getNowPlaying`, then the play sent twice (one play); `getSong`; `savePlayQueue` and `getPlayQueue` |
| Feishin (desktop) | `u`, `t`, `s` with a salt of 12 characters, `v=1.13.0` | `getOpenSubsonicExtensions`, then every method posted as a form (`formPost`): `getArtists`, `getArtist`, `getAlbum`, `search3` as it counts the songs, `createPlaylist`, `getPlaylists`, `updatePlaylist`, `getPlaylist`, `star`, `unstar`, `setRating`, `getStarred`, `scrobble`; `stream` with and without `format` and `maxBitRate`, and `getCoverArt` with `size`, as URLs |

Feishin is open source: its suite follows its code (`src/renderer/api/subsonic`). Substreamer and
Symfonium are not: their suites follow the methods they are known to use.

## Known limits

- Audiobook bookmarks represent resume positions. Subsonic has no access to the web notes.
- No HLS (`hls.m3u8`), no avatars, no album notes. Lyrics use `songLyrics` v1 only.
- Radio stations are read-only in apps. Changes return error 50.
- Podcasts, shares, chat, jukebox, video and user management methods return error 0.
- `stream` transcodes to MP3 or Opus only; the extension `transcoding` (`getTranscodeDecision`,
  `getTranscodeStream`) is not there, so Feishin plays the original file or asks for `format` and
  `maxBitRate` itself.
- Smart playlists are read-only, and so are the playlists other users share.
- The account password never signs in: an app must take the key as its password.
