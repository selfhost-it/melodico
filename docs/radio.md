# Radio

The radio plays the stations of [radio-browser](https://www.radio-browser.info), a public catalog of
about 50,000 working stations. melodico updates its local copy every week or when an admin asks.
It also reports [station starts](#streams) to radio-browser.

## radio-browser client

`melodico_providers::radio_browser`:

- **Servers.** The addresses of `all.api.radio-browser.info` (A and AAAA), then their names by reverse
  DNS, in random order, as radio-browser asks. Names outside `radio-browser.info` are ignored. When the
  DNS gives none, a fixed list serves (`de1`, `de2`, `fi1`). Requests go to `https://<name>/`. The key
  `radio_browser.servers` gives a list in place of the DNS ([configuration.md](configuration.md)).
- **Next server.** A server that cannot be reached, times out or answers with a 5xx passes the request to
  the next one; the server that answered is asked first next time. A 4xx ends the request.
- **Timeouts.** 10 s to connect, 30 s without data, 3 minutes per request.
- **User-Agent.** `melodico/<version>`.
- **TLS.** rustls with the `ring` provider and the system's certificates. reqwest's default provider,
  aws-lc, carries the OpenSSL license, which `cargo deny` refuses.

## Catalog update

The job `radio_catalog` updates the catalog:

- every Sunday at 05:00 by default (setting `schedule.radio`, see [architecture.md](architecture.md#jobs));
- when an admin asks: `POST /api/admin/radio/catalog` ("Aggiorna ora"), 202 with `{"job_id": …}`, 409
  `job_running` while an update runs. Progress comes as `job.progress` events: the message ("N
  stations"), the percent counted on the size of the previous catalog, and the counters `stations` and
  `skipped`. `GET /api/admin/radio/catalog` tells the update running now, the weekly one too:
  `{"running": {"id", "percent", "counters"}}`, or `{"running": null}`. The Radio page has the button
  for it (see [Radio page](#radio-page)).

Steps:

1. `GET /json/stations?hidebroken=true&limit=1000&offset=…`, page after page, until a page is shorter
   than the limit.
2. Each page goes, as received, into `{data_dir}/radio/catalog-YYYYMMDD.json.zst` (UTC date): one JSON
   array compressed with zstd. Only the latest file is kept: the previous one goes once the new
   catalog has replaced the old one in the database (step 3).
3. Each page goes into a new table, `radio_stations_new`. When the download is complete, that table
   replaces `radio_stations` in one transaction. Until then the radio works on the old catalog; a failed
   or cancelled update leaves it as it was. An answer with no station, or with fewer than half of the
   stations of the old catalog (a server that is resyncing), fails the update too.

The job checks for cancellation before committing the new catalog, including
after computing coordinates. It installs the compressed file before commit.
A same-day refresh keeps a temporary hard link to its predecessor for rollback.
An installation error aborts the database swap. Cleanup errors after commit
are logged and can leave older files behind. The database and filesystem
have no shared crash transaction.

Skipped stations: HLS streams (`hls = 1`, not played in the MVP), stations whose last check failed,
stations without an id or a URL. A station listed twice keeps its first row.

Memory stays near that of one page (about 1 MB of JSON): 50,000 stations raise the peak RSS by about
18 MiB. An answer over 8 MiB is refused, and the next server is asked.

## Tables

`radio_stations` holds the stations: `uuid` (the `stationuuid` of radio-browser), `name`, `url`,
`url_resolved`, `homepage`, `favicon`, `countrycode` (ISO 3166-1 alpha-2, upper case), `country`,
`state`, `language`, `tags`, `codec`, `bitrate`, `geo_lat`, `geo_long`, `votes`, `clickcount`,
`lastcheckok` and `place`. Each update replaces the table whole, so no other table may reference it
with a foreign key: refer to a station by its `uuid`.

`radio_places` holds where each place stands on the map: `countrycode`, `place` (`NULL` for the
country alone), `lat` and `long`. The same transaction that swaps in a new catalog fills it again: a
place stands at the mean of its stations in the cell of 1 degree of latitude and longitude that holds
most of them, and the country alone takes that cell among all the stations of the country. A place
whose stations have no coordinates has no row.

`place` is the city or region of the station on the map:

- the `state` of radio-browser, normalized: spaces collapsed, and words capitalized when the text is
  all lower or all upper case ("milano" and "MILANO" are "Milano"); a state that only repeats the
  country is no place;
- else, for a station with coordinates, the most common place of the stations of its country in the same
  cell of 1 degree of latitude and longitude;
- else `NULL`: the station belongs to its country only. Stations without coordinates and without a
  state are there.

Coordinates out of range count as none.

`radio_countries` gives the continent of each country (`countrycode` → `continent`: `AF`, `AN`,
`AS`, `EU`, `NA`, `OC`, `SA`), for the 249 ISO codes and `XK` (Kosovo). It never changes.

## Logos

`GET /api/radio/stations/{id}/logo` (`id` is the station's `uuid`, for a user with the Radio
library, else 403 `forbidden_library`; 404 `not_found` for a station the catalog lacks) gives the logo of a station. The logo is an external URL
(`favicon`): loaded by the browser it would show the listener's IP to the station and break the CSP. So
the server downloads it the first time someone looks at the station:

- through the SSRF protection below, with 15 s at most;
- only an answer with an `image/*` or `application/octet-stream` type, or none, of at most 1 MiB;
- decoded as PNG, JPEG, GIF, WebP, ICO or BMP, at most 2048 pixels a side, and re-encoded as a PNG of at
  most 128 pixels a side: nothing but the pixels reaches the browser. SVG logos are not taken.

The PNG goes to `{data_dir}/cache/images/radio/<SHA-256 of the URL>.png` and is served with
`Cache-Control: private, max-age=86400`. A station whose logo changes URL gets the new one.

A station without a logo, or whose logo cannot be had, gets a placeholder: an SVG of its initials (the
first letter of the first two words) on a color of the radio palette, chosen by the name, with
`max-age=3600`. A logo that failed leaves a `.failed` file next to the cache and is not tried again for
24 hours.

At most 4 logos are decoded at once, whatever the number of requests: a decode takes at most 32 MiB
(2048 pixels a side, 16 bits a channel), so the decodes never hold much more than 128 MiB. Downloads are not
limited in number, as each holds at most 1 MiB: a slow or dead host delays only its own logo. Requests
for the same logo wait for the first download and then read the cache. A download goes on to its end
and caches its result even when its request is dropped (the client goes away, or the API times out), so
dropped requests neither start more decodes nor download the same logo again.

## Streams

`GET /api/radio/stations/{id}/stream` (for a user with the Radio library, else 403
`forbidden_library`; 404 `not_found` for a station the catalog lacks) plays a station through the
server (`melodico_media::radio`): the station never sees the listener's IP, HTTPS pages can play HTTP
stations, and the server reads the title on air.

- The server asks for the station's `url_resolved`, else its `url`, through the SSRF protection
  below, with `Icy-MetaData: 1`.
- A playlist leads to its first stream: an answer of a playlist type (`audio/x-scpls`,
  `audio/x-mpegurl`, `application/vnd.apple.mpegurl`…), or one that is not audio from a URL ending in
  `.pls`, `.m3u` or `.m3u8`. At most 64 KiB; the first `FileN` of a PLS, the first URL of an M3U,
  relative to the playlist. An M3U8 of HLS (`#EXT-X-` lines) is refused, as is a playlist that leads to
  another.
- Only audio reaches the listener: an answer of type `audio/*` or `application/ogg`, sent with that
  type alone (lower case, no parameters, never the station's header), or without a type, sent as
  `application/octet-stream`. Any other type is refused, a list such as `audio/mpeg, text/html`
  included (browsers would read its last type), so a station cannot serve a page from melodico's
  origin. `Cache-Control: no-store`.
- With `icy-metaint`, the blocks of ICY metadata are taken out of the audio. Each `StreamTitle` that
  changes goes to the listener as the event `radio.title` `{"station_id", "title"}` (UTF-8, else
  Latin-1), as soon as its block arrives.
- The stream ends when the listener leaves (the connection to the station closes with it), when the
  station ends it or sends nothing for 15 seconds, or when the server shuts down.
- At most `radio.max_streams` streams play at once (a setting, default 20): one more gets 503
  `too_many_streams`. A station that cannot be played gets 502 `station_unavailable`; the reason
  goes to the logs.
- Each start adds a row to `radio_history` (see [Personal stations, favorites and
  history](#personal-stations-favorites-and-history)).
- Each start of a station of the catalog counts a click on radio-browser (`/json/url/{uuid}`), in the background, at most once an
  hour for each user and station: radio-browser ranks stations by their clicks.

Shoutcast v1 servers answer `ICY 200 OK` instead of an HTTP status line, which the HTTP client
refuses. Over `http`, such a stream is asked again on a plain connection (HTTP/1.0 request, same
SSRF checks, the address resolved and checked again) and read the same way: its headers give the
type and `icy-metaint`. Any other `ICY` status fails.

## SSRF protection

`melodico_media::outbound` makes the connections to the URLs of stations: logos, streams and playlists.
A station's URL comes from radio-browser, so anyone may have written it.

- Only `http` and `https`.
- melodico resolves each name itself and keeps only public addresses: no loopback, private (RFC 1918),
  link-local (cloud metadata at `169.254.169.254` included), CGNAT `100.64.0.0/10`, IETF protocol
  assignments `192.0.0.0/24`, benchmarking `198.18.0.0/15` (where fake-IP DNS proxies answer), ULA
  `fc00::/7`, site-local `fec0::/10`, multicast, unspecified, broadcast, reserved, documentation, or
  IPv6 addresses that carry an IPv4 one (mapped, compatible, NAT64, 6to4 `2002::/16`, Teredo
  `2001::/32`). A name
  without a public address fails. The connection goes to the addresses checked, so a DNS answer that
  changes in between (rebinding) does not matter.
- A URL whose host is an address is checked the same way before the request.
- Every redirect is checked again; at most 5.
- The plain connection for Shoutcast v1 (`Outbound::connect`) resolves and checks the same way.
- No proxy from the environment: it would connect in place of the checked address.
- Personal stations of an admin may use the local network (a home Icecast, say): their client
  (`Outbound::new(true)`, `Streams::open` with `local`) skips these checks. The exception belongs to
  the station, not to the listener: anyone plays a published station of an admin without the checks,
  and an admin who plays a station of the catalog, or of a user, gets them. A station counts as an
  admin's while its owner is an admin.
- Tests: a redirect to `127.0.0.1`, `localhost` or `[::1]`; names that resolve to `10.x`,
  `192.168.x`, `169.254.169.254`, CGNAT or ULA addresses (a fake DNS); rebinding, where a DNS gives a
  checked address first and a private one next (one lookup, the connection to the checked address);
  a playlist that leads to loopback; a station of the catalog on `127.0.0.1` or redirected there (502);
  the local station of an admin played.

## Personal stations, favorites and history

Each listener has a history. Contributors can keep favorites and add stations by hand. One id names a
station everywhere (`/api/radio/stations/{id}/…`, favorites, history): the `uuid` of radio-browser
for the catalog, a random uuid (version 4) for a personal station.

**Personal stations** (`radio_custom_stations`: `id`, `owner_id`, `name`, `url`, `homepage`,
`logo`, `published`, `created_at`) are visible to their owner only, until an admin publishes them:
then every user with the Radio library sees and plays them. The owner changes and deletes them; a
change makes the station private again, until the admin publishes it anew. The admin publishes and
unpublishes. Deleting one, or its owner, deletes the favorites and the history that name it (a
trigger).

- A station comes from a URL, or from an M3U or PLS file the user uploads (its text, as `playlist`):
  the first absolute `http` or `https` entry is taken.
- Before it is kept, the stream is tried as the radio would play it (`Streams::open`): it must
  answer with audio. A user's station reaches public addresses only (SSRF protection); an admin's
  may use the local network. A new URL is tried again; a station whose URL stays is not.
- HLS is refused with `hls_not_supported` and a message that says so: a URL that answers with an
  HLS playlist, directly or through the first entry of an M3U or PLS, or an uploaded M3U8 of HLS.
- `name`: 1 to 200 characters; `url`, `homepage` and `logo`: `http` or `https` URLs of at most
  2048 bytes each (the last two may be empty). The logo is loaded by the server, as those of the catalog.
- Other users never see the URL and the logo URL of a station: only its owner and the admin do.

**Favorites** (`radio_favorites`: `user_id`, `station`, `position`, `created_at`) keep the user's
order. A favorite the user cannot see now (a station out of the catalog since the last update, or
no longer published) stays, but is not listed: it comes back with its station. A listen-only user
cannot change favorites or add stations (403 `listener_readonly`).

**History** (`radio_history`: `user_id`, `station`, `started_at`): one row each time a stream
starts, for "Ultima radio" and the stations never heard. It replaces `radio_listens`,
whose rows it took over (migration `0010_radio_personal`).

The `/api/radio` routes require the Radio library. Testing a station, changing a station or
editing favorites also requires a contributor role. The `/api/admin/radio` routes require an
admin and work even without Radio access.
Stream tests on their own or during a save share the playback limit (503 `too_many_streams`).

| Route | What it does |
| --- | --- |
| `GET /api/radio/custom-stations` | The user's stations and the published ones: `id`, `name`, `homepage`, `published`, `mine`, `created_at`; `url` and `logo` for the owner |
| `POST /api/radio/custom-stations` | `{"name", "url" or "playlist", "homepage"?, "logo"?}`: 201 with the station; 422 `invalid_request`, `hls_not_supported` or `station_unavailable` (reason shown to admins only) |
| `POST /api/radio/custom-stations/test` | `{"url" or "playlist"}`: tries the stream, `{"url", "content_type"}` or the errors above |
| `PUT /api/radio/custom-stations/{id}` | Changes a station of the user, same body as `POST`, and makes it private again; 404 for any other station |
| `DELETE /api/radio/custom-stations/{id}` | Deletes a station of the user: 204, or 404 |
| `GET /api/admin/radio/custom-stations` | Admin: every personal station, with `owner_id` and `url` |
| `PUT /api/admin/radio/custom-stations/{id}` | Admin: `{"published": true}` or `false`: 204, or 404 |
| `GET /api/radio/favorites` | The favorites in order: `id`, `name`, `homepage`, `countrycode`, `place`, `tags`, `codec`, `bitrate`, `custom` |
| `PUT /api/radio/favorites/{id}` | Adds a station at the end (one already there stays): 204, or 404 for a station the user cannot see |
| `DELETE /api/radio/favorites/{id}` | Takes it out: 204 |
| `PUT /api/radio/favorites` | `{"stations": [ids]}`: those first, in that order, the others after them as they were; 422 for an id that is not a favorite or comes twice |
| `GET /api/radio/history` | The last 50 starts, latest first: the fields of a favorite and `started_at` |

A personal station plays and shows its logo through the routes of the catalog
(`/api/radio/stations/{id}/stream` and `/logo`), for the users who can see it; it counts no click on
radio-browser.

## Radio page

On a map up to 640 px wide, the shuffle button and the hint sit below the drawing so that all markers remain reachable.

The page `/radio` browses the catalog in one card: a bar with the place chosen, a map, and the stations of
that place. The place has three levels, continent, country and place, and the map and the bar always show
the same one. The map is drawn in the browser with `d3-geo` (projection Natural Earth) from the countries
of `world-atlas` 110m (TopoJSON, through `topojson-client`), bundled with the app: no CDN, no tile server.
Antarctica is left out.

- **Map.** The markers are the choices of the next level: the continents with stations, at fixed points
  (`web/src/lib/radio/geo.ts`), then the countries of the continent, then the places of the country. The
  view frames them, and the places of a country with room for the labels at its sides. A place stands at
  the mean of its stations in the cell of 1 degree of latitude and longitude that holds most of them, so a
  few stations with coordinates far away do not move it out of its country; a country takes that cell among
  all its stations. Each update of the catalog works these out once ([`radio_places`](#tables)).
  A label that would cover the label of a place with more stations shows only at a closer zoom; the
  place chosen always shows. Close enough, such a label stands above or below its point, at most half
  a degree away: two regions can be at nearly the same point. The closest zoom is 240 px a degree of
  latitude on any screen. Countries and places without coordinates are in the bar only, and the bar holds
  every choice of the map. A place chosen comes to the middle, at the zoom of the map or of its country,
  whichever is closer.
- **Place bar** (`web/src/lib/radio/PlaceBar.svelte`). Above the map, one selector per level: each lists the
  places of its level with their stations, the most first, after "Tutti i continenti", "Tutti i paesi" or
  "Tutti i luoghi". A choice clears the levels below it. The last selector lists the 60 places of the
  country with the most stations, and the place chosen when it has fewer; "Tutti i luoghi" also holds the
  stations without a place, which are no entry of their own. On the right, the total counts all the
  stations of the place, heard or not: "363 stazioni in Italia". It is the title of the stations below.
  With a new catalog the place chosen takes its new total; one that left the catalog gives way to its
  country, and a country to its continent.
- **Stations.** Those never heard in the place, the most voted first, with chips of their genres (the first
  tag). The line above them counts them; the server sends 60 at most, and with that many the line says they
  are the 60 most voted, or how many of those 60 have the genre chosen. A station that plays leaves the count
  at once, and the list when it next loads: until then its row stays, with its stop button.
- **Size.** The map is as wide as the page and at most 600 px high; on a wider page the drawing stands
  in the middle.
- **Zoom and move** (`web/src/lib/radio/MapControls.svelte`). Over the map the wheel and the trackpad
  scroll the page, and a pinch zooms the page of the browser, as elsewhere. "Ingrandisci la mappa"
  zooms 1.5 times, around the place chosen or else the middle; "Riduci lo zoom" zooms back to the view
  of the place chosen, then goes up one level, so the map never shows less than the bar says. An arrow on
  each side moves the view by a third, and is off at the edge of the drawing. "Torna alla vista del mondo"
  goes back to the world. A drag moves the map too; on a touch screen a finger that goes up or down scrolls
  the page. On a map up to 640 px wide the buttons stand below it, where they cover no place.
- **Search.** One field finds places and stations. A button opens the place on the map and in the bar; the
  stations of a country without a place open the country.
- **Favorites.** "Le tue preferite" lists them in order; "Gestisci" opens a dialog to move them up
  and down, remove them, and add or change personal stations (an admin also publishes them). A new
  personal station joins the favorites. The listener role sees no favorites.
- **Aggiorna ora.** An admin sees the button next to the size of the catalog, and in its empty state
  "Nessuna stazione nel catalogo"; other users see none. It starts the update
  (`POST /api/admin/radio/catalog`) and shows its progress from the `job.progress` events: the
  stations downloaded so far and the percent, which stays at 0 on an empty catalog. The button stays
  disabled while an update runs, the weekly one too: a page opened during an update, or reconnected to
  the events, asks `GET /api/admin/radio/catalog` for it, as the next `job.progress` may be tens of
  seconds away. The server refuses a second update (409), and the page then asks for the one running. The
  page works on the old catalog meanwhile, and loads the stations again when `job.finished` says the
  update is done. A failed update (radio-browser out of reach, too few stations) shows an error next to
  the button and leaves the catalog as it was.
- **Sorprendimi.** Plays `GET /api/radio/surprise` and opens its place on the map and in the bar, or its
  country when the station has no place.
- **Listening.** A station plays in an audio element of its own (`web/src/lib/radio/listen.svelte.ts`),
  outside the play queue: a station pauses the music, and the music stops the station. A stream that
  fails, or that the station or the server ends, is off air and shows a toast; the server's error code
  (`hls_not_supported`, `station_unavailable`) tells why a personal station is refused.
- **Player.** The top-bar pill shows the station logo, the track on air from `radio.title` and
  the station name. Without a title it shows the station and its location, if known. A pulsing red
  dot and "Diretta" turn into a gray dot and "Ferma" when stopped. The last title stays on the
  stopped pill until restart. Its only playback button stops the stream or starts it live again.
  There is no progress bar or seeking. Previous and next
  (panel buttons, Shift+arrows and media keys) cycle through the list in its order when playback
  started, whether from favorites, a place on the map or search results. A station started on its
  own outside that list uses favorites. While favorites or a surprise station load, only the
  latest selection can change the station. Stop, selecting a station, starting music or an audiobook,
  and signing out all cancel the pending change. If favorites are empty or unavailable,
  the station stays as it was. The volume is shared with music. The Media
  Session shows the title on air, the station and its logo. Stopping the stream brings back
  the paused music queue at its previous position. If the full player is open, the station
  stays visible until you close the panel.
- **Full player.** Click the pill or press Enter or Space on it to open the panel below it.
  With ambient backgrounds enabled, its color comes from the logo or the initials
  ([player colors](streaming.md#player-island)). The panel shows the song on air, or a
  note when the stream tells none, and the listening time beside a dashed line. Controls include
  a favorite heart (except for listeners), previous, stop or play, next and volume with a percentage.
  The station details show place and country, genre and format. "Artist - Track" appears on two
  lines. Stopping the stream keeps the last song, artist, station and elapsed listening time
  in the panel. If there was no title, the panel explains how to restart the stream.
  The pin opens the place of the station on the map (`/radio?country=IT&place=Roma`),
  also when it is not among the places the map draws, and the last icon the site of the station in a
  new tab; each shows only when the station has one.

API (every route requires the Radio library):

| Route | What it does |
| --- | --- |
| `GET /api/radio/overview` | `{"stations", "countries", "continents": [{"code", "stations", "countries": [{"countrycode", "lat", "long", "stations"}]}]}`, the continents and their countries with the most stations first; a country counts all its stations, with a place or without, and `lat` and `long` are null without coordinates |
| `GET /api/radio/places?continent=EU&country=IT` | The 60 places with the most stations, of the continent and of the country when given; in a country the stations without a place take a row only after every place with a name; `place` gives that place alone, empty for the stations of the country without one: `continent`, `countrycode`, `place` (null for the stations of the country without a place), `lat`, `long` (the mean of its stations in the cell of 1 degree that holds most of them, among all the stations of the country for the country alone; null without coordinates), `stations` |
| `GET /api/radio/stations?continent=EU&country=IT&place=Roma&fresh=true` | 60 stations of the catalog, the most voted first, with the fields of a favorite; `place` empty means the stations of the country without one; `fresh=true` keeps those the user never started |
| `GET /api/radio/search?q=Roma` | `{"places", "stations"}`: 12 places whose name or country (in English) holds `q`, and 12 stations whose name does, in any case |
| `GET /api/radio/surprise` | `{"station", "continent"}`: a random station of the catalog that worked at its last check and that the user never started; 404 `not_found` once every one has been heard |

## Fixtures

Two real pages of 40 stations, recorded once by hand, are in
`crates/melodico-providers/tests/fixtures/radio/`. Tests use those files
and fake servers only.
