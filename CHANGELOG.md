# Changelog

Every release of melodico: what changed for the people who install and use it. Versions follow
[SemVer](https://semver.org).

## [0.1.0-rc.24] - 2027-01-02

### Reviewing changed music files

- After upgrading, scan your music library to revisit uncertain matches.
  Repeated checks now keep conflicting recordings apart and preserve local
  corrections while you decide which files match.
- In **Settings → Library management → Sync problems**, choose **Review tracks**
  to compare saved data with the current files. Listen to a track, confirm
  matching groups with exceptions or leave individual choices for later.
  The audio files stay untouched.
- When a sync problem blocks a Deezer import or restore, the dialog takes
  you to the affected album in Settings. For imports, check the refreshed
  comparison before saving. To undo an import, return to the album and
  choose the undo command again.
- REST clients importing Deezer metadata must now send the `revision`
  returned by preview and track matching. If either revision changes,
  refresh the comparison and confirm the new matches before importing.

## [0.1.0-rc.23] - 2027-01-01

### Artist profiles and photos

- Albums by the same main artist can now share one profile and one photo in
  `.melodico/artists/<uuid>/` under the music folder. Include this hidden
  folder when backing up or moving your collection.
- In **Data storage**, **Artist profiles** and **Artist photos** both start
  in **Database**, including after an upgrade. To move existing data, back up
  your library, run a full scan and resolve any conflicting copies. Choose
  **Music folder** for either setting and **Export existing data too**.
  Existing album files stay in place.
- If you upgrade with artist changes still waiting to be written to album
  folders, the changes stay in the catalog. The old queue is cleared.
  Use **Export existing data too** to write them to the shared folder.
- To restore the links on a new server, save album metadata in the music
  folder too. If an older `melodico.json` lacks `artist.id`, save that
  album’s metadata again before copying it.
- Identical artist details from different sources no longer count as a
  conflict. When older album profiles disagree and the dates cannot resolve
  the difference, **Sync problems** shows one alert for that artist.

### File permissions

- Other accounts with access to the folder can now copy new album and
  audiobook `melodico.json` files, shared `artist.json` files and shared
  `artist.jpg` photos. These files normally use mode `0644`. Existing
  private files keep their restrictions. Folder permissions, access control
  lists and network share rules still apply.

## [0.1.0-rc.22] - 2026-12-31

### Playback

- Select the cover or record in the expanded music player to open the current
  album. The track keeps playing and the queue stays in place.
- Gapless playback avoids a second download when the next track
  exceeds the ten-minute decoding limit. The regular player still prepares the
  next track.
- Stopping the radio or choosing other audio cancels a pending station change,
  even when the list of favorites arrives late.

### Diagnostics

- Open Playback diagnostics in the account menu to check playback starts,
  interruptions and recovery for music, audiobooks and live radio. Monitoring
  starts only on request. Stop it yourself or let it end after 30 minutes.
  Review the report in the browser, then download or discard it. Nothing is
  sent automatically. Closing the tab or signing out clears unsaved results.

## [0.1.0-rc.21] - 2026-12-30

### Monitoring

- Set `MELODICO_METRICS__ENABLED=true` and restart to serve Prometheus metrics on a
  separate private listener. It remains off by default. See the [setup and example queries](https://github.com/selfhost-it/melodico/blob/v0.1.0-rc.21/docs/metrics.md).
- Compare response times, cancellations and errors across REST and Subsonic,
  including logical errors returned with HTTP 200.
- Track music, audiobook and radio traffic separately. Inspect time to first audio
  bytes, partial requests, interrupted responses, download volume and encoder load.
  These server measurements cannot tell when sound reached the listener.
- Diagnose radio source failures, audiobook resume conflicts, cache misses, slow
  database operations, library scans, backups and external service failures.
- Compare version and process start time alongside database size and runtime delays.

### Fixes

- Playback holds a transcoding slot until FFmpeg exits, so rapid seeks respect the
  configured concurrency limit.
- A failed radio catalog archive update preserves the previous catalog. File paths
  stay out of shared archive error messages.

## [0.1.0-rc.20] - 2026-12-30

### Before you upgrade

- Make a [backup](https://github.com/selfhost-it/melodico/blob/v0.1.0-rc.20/docs/backup.md)
  before upgrading. The first full music scan reads each track once to find embedded
  lyrics. Allow about as much time as for a new library.
- Before scanning, move private notes whose filenames match a recording and end in
  `.txt` or `.lrc`. The scanner can save them as lyrics for anyone with music access.
- Only administrators with access to a library can edit its shared metadata.
  Previous account overrides for this permission no longer apply.
- If you saved lyrics in an external folder, new results now go to **Database**.
  Leave the old folder mounted read-only and run **Scan now** to recover its
  files. Upgrades keep your choice of online lookup mode.
- New installations look up missing lyrics on LRCLIB when a song first plays in the
  web app. This sends track metadata, even if the lyrics panel is closed. For local
  playback only, choose **Off** in **AI and services → Song lyrics** before playing.
  Review [lyrics and privacy](https://github.com/selfhost-it/melodico/blob/v0.1.0-rc.20/docs/lyrics.md)
  before enabling online lookup.

### Keep metadata with your collection

- Choose where to save metadata, covers and lyrics in **Server settings → Configuration
  → Data storage**. Database is the default. Choose the folder for individual categories
  and check write access separately for music and audiobooks.
- Start with new edits or export existing data too. Check the estimated space, stop and
  resume the transfer, and retry waiting saves after fixing access. Your original audio
  files stay untouched.
- Copy an album or audiobook to another server and scan it offline. A read-only folder
  works too. The [format guide](https://github.com/selfhost-it/melodico/blob/v0.1.0-rc.20/docs/collection/guide.md)
  explains how to check `melodico.json`, artwork, lyrics, artist profiles and chapters.
  Keep a separate backup for accounts, playlists, ratings, bookmarks and listening history.
- Administrators can review **Library management → Sync problems** and compare conflicting
  fields before deciding which to keep. A dot next to your name marks problems that need
  attention.

### Albums and lyrics

- Filter albums by genre and turn on **Favorites first** under **Sort** to bring your
  favorites to the top, even in a large collection. The choice is saved for your account.
- Administrators can preview a search for missing lyrics under **Library health**, then
  confirm, stop or resume it. Existing lyrics are preserved.

## [0.1.0-rc.19] - 2026-12-28

### Before you upgrade

- Keep a [backup](https://github.com/selfhost-it/melodico/blob/v0.1.0-rc.19/docs/upgrade.md)
  before upgrading. This release adds database tables and columns for lyrics, scan results,
  unavailable playlist entries and album checks.
- Move any private notes that share a recording's base name and end in `.txt` or `.lrc`.
  Anyone with music access can read these files as lyrics even with online lookup off.
- Online lyrics lookup starts off. Review [the lyrics guide](https://github.com/selfhost-it/melodico/blob/v0.1.0-rc.19/docs/lyrics.md)
  before enabling it. Check your rights to retrieve, store and display the lyrics.

### Lyrics

- Open **Lyrics** beside **Up next** or press **T**. Timed lines follow playback and let
  you jump to a verse. Plain text keeps its original paragraphs.
- Read embedded lyrics and matching LRC or text files. Administrators can enable LRCLIB
  on request or on playback and choose the database, album folder or a separate folder.
  Existing files are preserved. OpenSubsonic clients can read saved lyrics too.

### Library and playlists

- In **Settings → Library management → Library health**, review missing and unreadable
  files, possible copies of the same file and gaps in album numbering. Acknowledge intentional
  gaps to hide an album until its missing positions change.
- Check the last full scan even after a partial scan or restart. After checking that your
  storage is available, you can confirm a deliberate large removal for music or audiobooks.
- If the server cannot finish reading a folder, the scan reports the error and protects
  tracks it has yet to find in that folder.
- See how many positions are unavailable in your manual playlists. Open a warning to find the
  exact row. Names stay visible after cleanup for recordings removed after this upgrade.
- Smart playlist previews reach the last result even near the 500-track limit.
- Compare proposed Deezer album metadata with current values before importing. A matching
  track count alone no longer marks the metadata as up to date.

### Other fixes

- Google text model selection now flags a saved model missing from a complete catalog.
  Interrupted cover suggestions return their reserved quota.
- Track sorting arrows stay visible on narrower screens. Linux setup explains where to
  find the initial code. The health check follows the configured listening address.

## [0.1.0-rc.18] - 2026-12-27

### Before you upgrade

- Keep a [backup](https://github.com/selfhost-it/melodico/blob/v0.1.0-rc.18/docs/upgrade.md)
  if you may need to go back. This version updates the database to store waveforms.
  Earlier versions cannot open smart playlists with several values in one rule.

### Installation

- [Install or update melodico on Linux with systemd](https://github.com/selfhost-it/melodico/blob/v0.1.0-rc.18/docs/deployment/linux.md) with one
  command. The installer asks for your folders and server address, verifies the download
  and keeps your settings on upgrade. The Linux tab in Settings shows where to edit the
  environment file and how to restart the service.
- You can leave environment variables empty in an example configuration. melodico uses
  the value from the configuration file or the default, just as if you had left them out.

### Smart playlists

- Pick several genres or artists in one rule. Match any of them or exclude them all,
  then combine the rule with others, such as a minimum rating.
- **Rediscoveries** brings back tracks you played before but have not heard in the last
  90 days. The highest rated come first. You can change the time period.
- Choose **Save as smart playlist** on the Tracks page to turn your active filters into
  editable rules. Preview the matches before saving. New tracks appear automatically
  when they match, even if they were outside the first page of results.

### Playback and browsing

- Open the music player to see the shape of the track. Drag across the waveform to
  preview the time and release to jump there. You can still seek while the waveform loads
  or if the server cannot calculate it.
- Audiobooks resume at the same point when the network returns or a transcoding slot
  becomes available. Pausing cancels the wait.
- Signing out cancels pending requests to add tracks to the queue, so they cannot affect
  the next account.
- If melodico cannot load the tracks of an album you want to add to a playlist, it tells
  you and lets you try again.
- Switching between list and grid views in Albums keeps your scroll position. Covers stay
  evenly spaced when you resize the window.

## [0.1.0-rc.17] - 2026-12-27

### Before you upgrade

- Wait until nobody is listening. Stopping an older server during playback can mark a
  transcoded audiobook as finished.
- If you use nginx older than 1.29.7, add `proxy_http_version 1.1;` to the location that
  forwards requests to melodico. Otherwise an interrupted stream can look complete.
- melodico now keeps missing tracks for 365 days by default. If you previously saved
  **Settings → Library**, even to change another field, your saved value still applies.
  Check it there if you want to switch from 30 days to 365.
- The first full scan after upgrading looks for album covers lost to earlier read errors.

### Listening

- Click a track row to play from there. Click the playing row to pause and click again to
  resume. Links, ratings, favorites and menus still work independently.
- Shuffle draws from the entire filtered list or smart playlist, up to 500 tracks, and
  separates tracks by the same artist where possible. Play returns to the list order.
- Music waits for the network or a free transcoding slot and resumes at the same point.
  You can pause while a track loads. A paused player stays paused when the network returns.
- Play reports a failed request without interrupting the music. A late reply can no longer
  replace a newer choice. Play next and Add to queue also report errors.
- The queue follows the last device where you pressed Play or edited it. Waking another
  computer no longer brings its old queue back.
- Radio shows when a station closes its stream and stops counting listening time.
- Slow downloads get more time. Interrupted transcodes now signal an error, and Subsonic
  apps that request an estimated length receive the end of the track.

### Audiobooks

- Continue on another device and the previous player pauses with a message. Its automatic
  saves can no longer undo a rewind, a reset or a book you finished elsewhere.
- If a pause fails to save because of a temporary connection problem, the player retries
  while the book stays open.
- When files disappear, your position and bookmarks stay saved. If the saved point is in
  a missing file, Resume explains why it cannot play. Returning files restore the book
  with its progress, bookmarks, rating and favorite, even after several scans.
- If a scan adds or removes earlier files while you listen, your place follows the audio
  you are hearing.
- When replaying a finished book, a chapter selected in the player saves immediately.
  Listen again starts on the first press even if the last chapter just ended.

### Library and settings

- File watching resumes automatically when the music or audiobook disk returns. Settings
  shows when the music folder is missing or empty.
- Moving an album preserves its details. A temporary read error no longer removes its cover.
  Open playlists refresh after a scan.
- A smart playlist keeps the genre or artist in its rules when the last matching track
  disappears and finds the tracks again when they return.
- Album and playlist covers stay beside the title in narrower desktop windows. The column
  selector fits inside the tracks table again.
- Revoking an app key now asks for confirmation. Keyboard focus stays in the list after
  you revoke a key or sign out a device. You can show the new password while typing it.
- At startup, the log names unrecognized `MELODICO_*` environment variables without
  printing their values. Updating sort keys waits for other database writes to finish.

## [0.1.0-rc.16] - 2026-12-24

### Changes

- The Linux downloads for x86_64 and ARM64 now run on glibc 2.35 or later, so you can use them on
  Debian 12, Ubuntu 22.04 and 64-bit Raspberry Pi OS Bookworm.
- The README shows the current Home, albums and radio screens and updates the setup instructions.
- The REST API adds `GET /api/tracks/count` for filtered track totals. Audiobook clients can filter
  by `author_id` or `related_to`, request `sort=home` and find similar authors with
  `GET /api/audiobooks/authors/{id}/similar`.

### Performance

- The Tracks page releases old lists as you change filters or sorting and combines repeated library
  updates into fewer refreshes.
- Home loads your audiobooks in one request. Opening a book or author no longer requires downloading
  the whole catalog.
- The first audiobook scan after upgrading saves file details so later scans can skip analyzing
  unchanged files. You can also cancel a scan between files of a long book.
- Rescanning a music folder checks track paths and covers only for the affected folders and albums.
- Home loads summaries only for the playlists it shows. Editing many tracks at once is faster,
  and building playlist collages uses less memory.
- Large searches in Subsonic apps use less server memory and leave room for other listeners' requests.

### Fixes

- The web player releases decoded audio when the queue ends and cancels downloads for tracks
  you remove from the queue. Your queue and position stay available for replay.
- If you reopen the playlist cover dialog while an AI request runs, you can't start a
  duplicate request. The new image goes into your history and keeps your latest selection intact.
- Playlist editing controls disappear as soon as the owner's role changes to listen-only.
- Simultaneous requests for the same cover size and format share one render, and the image cache
  counts the file only once.

## [0.1.0-rc.15] - 2026-12-21

### Features

- The image is also tagged `latest` on Docker Hub and GHCR, and `latest` follows every release,
  release candidates included: `docker pull slfhst/melodico:latest` gets the newest version.

## [0.1.0-rc.14] - 2026-12-21

### Features

- A new look for the whole app: sign-in, Home, the sidebar, the player, settings, audiobooks and
  playlists, on computers, tablets and phones.
- Player: the top bar shows the progress of the track or chapter and opens a panel below it. Radio
  steps through the list you started from. Audiobooks show the cover, the nearby chapters, bookmarks
  and five speeds from 0.8× to 2×; closing a book brings back your paused music queue.
- Home: a mix of the day, a map of your listening minutes, your week and the genres of the month,
  the audiobook and the radio station to resume, recent albums from the last 30 days with a "New"
  label for the last scan, and your playlists and mixes.
- Sign-in and password reset: a new layout with larger fields and a greeting as you enter.
- Sidebar: Music and Audiobooks are groups that remember whether they are open, and your playlists
  show the ones you played last at the top. The account menu opens Profile, Preferences and Sign
  out; administrators also find the server status and the server settings there.
- Settings in tabs: preferences for everyone and, for administrators, the server details, library
  management with folders, scans, backups and exports, services and users.
- Restore the latest server backup from library management. The current database is backed up first,
  so you can go back before the next backup runs. melodico stops and starts again to apply it: Docker
  Compose with `restart: unless-stopped` and the supplied systemd and NixOS services restart it.
- Services: check each connection again, read why it failed and open its setup guide. Deezer and Open
  Library have one switch each. AI providers need your consent to their costs; choose the provider,
  the model and the daily limits for covers.
- Users: search the accounts and edit role, library access, streaming quality and permissions in one
  place. See when an account was linked to Authentik, and unlink an account that has a password.
- Preferences: streaming quality within your account limit, a pause for the listening cards on Home,
  clearing your music history (ratings, playlists and favorites stay), and for audiobooks a default
  speed, skip intervals and automatic completion. Each browser remembers the speed of each book.
- In the web player, even volume with ReplayGain, gapless playback and a crossfade between different
  albums. Even volume per album and gapless playback are on for everyone by default; in Preferences
  choose per track or off, and a crossfade of 3, 6 or 10 seconds, off by default. Tracks without
  gain tags keep their level.
- Audiobooks: a grid or a table by listening status or series, with search and an A–Z index,
  favorites, a progress reset that keeps bookmarks, and downloads of the original file or of a ZIP in
  playback order.
- Book page: the plot, your progress, your rating and favorite, chapter progress with undo for jumps,
  bookmarks saved at once with their notes, details, series and related books.
- Open Library: find a book from its page or its card menu, compare its data with your files and
  import authors, year, synopsis and cover. Your files never change.
- Authors: browse audiobook authors by surname, genre, listening time or recent additions. Each author
  has a page with series in reading order, other books, listening statistics and authors of the same
  genres. Editors can change the name shown, the sort name and the portrait, or link the author to
  Open Library for a biography and a photo.
- Playlist covers: an automatic collage, an uploaded image or one generated with AI, and every earlier
  cover in a history to choose from again. Administrators can change the covers of shared playlists.

### Changes

- Folders moved from the sidebar into library management and are for administrators only: other
  users no longer browse folders or rescan a single folder.
- Home no longer has the album to resume, and the "Sign in as another user" button left Settings:
  sign out from the account menu instead.
- An uploaded playlist cover must be at least 600 pixels on each side.
- After the upgrade, the next full music scan reads every file once to collect the gain tags. Run
  "Scan now" or let the nightly scan do it: it can take as long as the first scan, and Subsonic apps
  may refresh their index once.
- REST API: playlist covers use `/api/playlists/{id}/covers` (list, `upload`, `generate` and
  `DELETE …/covers/{image}`). Upload and generate add an image to the history without applying it;
  `PUT /api/playlists/{id}/cover` chooses a cover with JSON. `DELETE /api/playlists/{id}/cover`,
  `…/cover/ai`, `…/cover/previous` and `has_previous` are gone. `GET /api/me/home` has no
  `resume`, and its `recently_added` holds only albums added in the last 30 days. The listing of
  an audiobook folder returns `entries` instead of `folders` and `files`.

## [0.1.0-rc.13] - 2026-12-17

### Fixes

- On phones, the first account form shows the hint above the action button so that both the
  button label and the Back button stay visible.
- Links to the audiobook library stay on one line beside series and author headings on phones.
- Deleting a user while music is playing no longer triggers an error loading their devices.

## [0.1.0-rc.12] - 2026-12-17

### Features

- Keep audiobooks in a separate library. Scan M4B chapters or folders of audio files and browse
  books by author, series and narrator. An administrator can enable the library for each listener.
- Resume a book from Home or another device. Change playback speed, jump between chapters and
  save bookmarks with notes. Your music queue stays where you left it.
- Compatible Subsonic apps can browse the audiobook library and sync your listening position.

### Fixes

- The player and page headings stay in view when you scroll. The compact album heading keeps the
  album name visible, and the keyboard focus stays below the controls.
- Choose a country or city above the Radio map. On phones the shuffle button leaves markers visible.
- Open Profile or sign out from the account menu. Administrators can manage users and switch accounts
  in Settings.

## [0.1.0-rc.11] - 2026-12-16

### Features

- Radio: the map, the place and the stations of that place are in one card. Under the map a bar has a list for
  the continent, the country and the place, with the number of stations of each; a choice in the bar moves the
  map, and a click on the map changes the bar. The bar takes the place of "Sfoglia come elenco".
- Radio: countries are a step of their own on the map, between the continents and the places.
- Radio: "Sorprendimi" and the pin of the player open the place of the station on the map and in the bar, and the
  search opens the places it finds, also when the place is a small one.

### Fixes

- Less memory: in our test with 1,600 tracks, about 60 MiB at rest instead of 90, and about half the peak when many
  requests come at once. The first scan of a library and the update of the radio catalog need less too. On a
  very large library the search can take about 10 ms longer, and the slowest answers about 40 ms longer when many
  people use it at once.
- A station logo larger than 2048 pixels a side is no longer loaded: the station shows its initials.

## [0.1.0-rc.10] - 2026-12-16

### Features

- Full player for the radio: a click on the station in the top bar opens it, with the logo, the song on air, the
  time listened, favorite, previous and next favorite station, volume, genre and format. The pin shows the place
  of the station on the map.
- Setup wizard: it says where to find the setup code with Docker, NixOS, Portainer or another interface, and
  "Sfoglia" shows the subfolders of the configured folders, to check that they are the right ones.
- "Cerca metadati" is in the menu of the album page and of every album of the Albums page, for those who can
  edit the metadata, when Deezer is on.
- On the album page "Ripristina dai file" is now "Annulla importazione Deezer", in the menu "Altre azioni": the
  album goes back to the metadata and the cover of its files.
- "Cerca immagine", on an artist without a picture, is now "Cerca artista".
- Each track of an album names its artist and guests, with a link to the page of the artist.
- The + of the playlists in the sidebar creates a playlist or a smart playlist.
- The search palette shows the pictures of the artists.

### Fixes

- Less memory at rest: melodico gives freed memory back to the system, with the Docker image, the NixOS module
  and the example systemd unit. A systemd unit copied from an earlier version needs a new line: see
  docs/upgrade.md. The first scan of a library can take a little longer.
- Radio map: places stand in their own country, labels no longer overlap, buttons zoom and move the map, and
  the wheel scrolls the page. On a large screen the map is lower, so the stations below it are closer.
- Albums and Artists: the header gets compact while the list scrolls, and keeps the sort, the view and the
  genre filter at hand.
- Player: in the top bar it has a border in the accent color and the width of the full player. The full player
  cuts a long title after two lines, and changing the volume ends the mute.
- Home: the "Riprendi" tile shows a larger cover and a progress bar; while its album plays it says "In ascolto"
  and its button pauses.
- A Deezer import keeps the guests of the file tags when Deezer names none.
- Covers already in the browser cache no longer flash when the page reloads.
- Favorite radio stations have more room for the name; a longer one shows whole in the tooltip.
- Saving a smart playlist keeps the name as typed, also before it is confirmed.

## [0.1.0-rc.9] - 2026-12-15

### Features

- The source code on GitHub: code, tests and the documentation for installing and using melodico.
- Album covers open their album in the grid, in the list, on Home and on the Artist page; the whole artist
  card opens the artist, and the artist name under an album links to the artist.

### Fixes

- NixOS module: setting only `musicDir` or only `audiobooksDir` works; both are optional.
- Dialogs keep their buttons in view with many results and on a phone: "Cerca immagine" and the steps of
  "Metadati da Deezer".
- Long names without spaces wrap in the delete section of the user panel and in its confirmation.

### Security

- The `ecdsa` dependency moves to 0.17.1, out of the advisory RUSTSEC-2026-0675.

## [0.1.0-rc.8] - 2026-12-14

### Features

- The Docker image is published on Docker Hub as `slfhst/melodico`, as well as on GHCR.

## [0.1.0-rc.7] - 2026-12-14

### Fixes

- Users page: long names no longer break the layout.
- The menu of an album without a cover opens as for any other album.
- Signing out waits until the plays and the queue reach the server.
- Safari and other WebKit browsers: the player recovers from requests the browser cuts off.

## [0.1.0-rc.6] - 2026-12-14

### Fixes

- No sideways scroll on a 320 px phone screen.

## [0.1.0-rc.5] - 2026-12-13

### Fixes

- The context menu stays inside the screen on a phone.

## [0.1.0-rc.4] - 2026-12-13

### Fixes

- Radio: "Aggiorna ora" on the Radio page updates the radio catalog.

## [0.1.0-rc.3] - 2026-12-13

### Fixes

- Layout for phones and tablets.
- Sign-in, sessions and accounts: several fixes.
- Setup wizard and Docker install: several fixes, and clearer guides.
- Player: several fixes.
- Library pages: several fixes and clearer texts.
- Polish of the interface.
- Radio: the system media controls stay paused after a station stops in Safari.

## [0.1.0-rc.2] - 2026-12-12

No change for users: the release build fits the disk of a standard GitHub runner.

## [0.1.0-rc.1] - 2026-12-12

The first release.

### Features

- One binary that serves the web app, a REST API and the Subsonic/OpenSubsonic API.
- Library scan of the music folder: on demand, every night and when files change, with rules for artists,
  albums and genres. An album is a folder, and the music folder is never written.
- Web app in Italian and English, installable as an app: Home with listening statistics, albums, artists,
  tracks, folders, playlists, radio, and instant search with a ⌘K palette.
- Player with queue, shuffle, repeat, preloading, seek, keyboard shortcuts and system media controls; the
  queue follows the user across devices.
- Streaming of the original files, transcoding with ffmpeg within the maximum quality of each user, and
  download of tracks and albums.
- Manual and smart playlists, shared or private, with collage, uploaded or AI-generated covers; daily mixes.
- Ratings, favorites, play counts and what each user is playing now.
- Subsonic apps such as Substreamer, Symfonium and Feishin, with a key per device.
- Users, roles, permissions, libraries and maximum quality per user; sign-in with a password or with
  Authentik (OIDC); a setup wizard at the first start.
- Metadata, covers and artist pictures from Deezer, imported in three steps and restorable.
- Internet radio from radio-browser, with personal stations, favorites and history.
- AI providers for the playlist covers, with costs and daily limits.
- Server settings page and the state of the external connections; secrets from the environment.
- Backups, export of user data and metrics.
- Install with Docker Compose, the NixOS module, or the archive with its systemd unit.

### Security

- Security headers, CSRF protection, secrets encrypted in the database, and a radio proxy that reaches no
  private address.
