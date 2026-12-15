# Changelog

Every release of melodico: what changed for the people who install and use it. Versions follow
[SemVer](https://semver.org).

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
