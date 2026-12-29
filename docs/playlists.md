# Playlists

Contributors with the music library can create manual playlists and arrange their tracks.
Anyone with the music library can see shared playlists. Contributors can save their own
copies. Admins with music access can also change the cover of a shared playlist. Smart playlists
([smart-playlists.md](smart-playlists.md)) and covers build on the same tables. The apps read and change them through the Subsonic API
([subsonic.md](subsonic.md#playlists)). The queries live in
`melodico_core::playlists`, the routes in `crates/melodico-server/src/routes/playlists.rs`.

## Tables

Migrations `0014_playlists`, `0039_playlist_covers`, `0047_playlist_plays` and `0057_playlist_unavailable` cover these tables.

| Table | Contents |
| --- | --- |
| `playlists` | `owner_id` (`ON DELETE CASCADE` on `users`), `name`, `description`, `kind` (`manual` or `smart`), `shared`, `cover_kind` (`collage`, `upload` or `ai`), `cover_ref`, `cover_hash`, `cover_id`, `rules` (JSON), `sort`, `limit_n`, `created_at`, `updated_at` |
| `playlist_covers` | Saved uploads and AI images by playlist, with author, file, hash, creation time, original name or generation details |
| `playlist_tracks` | `playlist_id` (`ON DELETE CASCADE`), `position` (0 to n - 1), `track_id`, `added_at`, `last_title`, `last_artist`. A track may appear more than once |
| `playlist_plays` | One row per listener and playlist. Both foreign keys cascade on deletion. `played_at` records the last start in Unix seconds. Clear history removes all rows for the signed-in user. |

- `playlist_tracks.track_id` has no foreign key: a track that leaves the library, missing from the
  music folder or deleted by the scan, stays in its playlists as unavailable. Once the file of a
  missing track is back, the track is available again at each of its positions. The file of a deleted
  one comes back as a new track, so its entries stay unavailable ([scan.md](scan.md#missing-tracks)).
- `updated_at` changes with the name, the description, the sharing and the tracks: it sorts the list
  ("Modificate di recente").
- Each change of the tracks runs in one write transaction, and the database has one writer: changes
  at the same time apply one after the other, the last one wins, and the positions never have a gap
  or a double.

## Unavailable tracks

The playlist list includes `unavailable_count` for the owner's manual playlists. It counts
positions, including duplicates, in the same query as the other totals. A link on the card
opens the unavailable positions in pages of 50. Select a position to focus the corresponding
row in the playlist. The interface numbers positions from 1. The API counts from 0.

Each manual row has an `entry_id` that survives reordering. When `track` is null, the
`unavailable` object shows the title and artist and distinguishes a temporary absence
(`removed: false`) from a deleted recording (`removed: true`). The database saves those
names just before deletion. A copy retains them and assigns its own entry IDs. For older
deletions the fields are null and the app shows that the name is unavailable.

Readers of shared playlists can still see the individual rows. Only the owner can request
the separate report. The server checks ownership and reads each page in the same transaction.

## Who does what

| Action | Who |
| --- | --- |
| See the list and the page, record a play | A user with the music library: their own playlists and the shared ones |
| Create, "Salva una copia" | A contributor (admin or user) with the music library; a listener gets 403 `listener_readonly` |
| Rename, describe, delete, change the tracks | The owner with a contributor role. Another user gets 403 `not_owner` on a shared playlist, 404 `not_found` on one that is not shared |
| Manage covers and list saved images | The owner with a contributor role or an admin with access to a shared playlist. Other readers see only the chosen cover |
| Share, or stop sharing (`shared`) | The owner with a contributor role and the permission `share_playlists` ([permissions.md](permissions.md)); without it, 403 `forbidden_permission` |

## API

| Request | Body | Answer |
| --- | --- | --- |
| `GET /api/playlists` | | The playlists of the user and the shared ones, the last changed first |
| `POST /api/playlists` | `{"name", "description"?, "smart"?}` | 201 with the page of the new playlist: manual and empty, or smart with the rules `smart` ([smart-playlists.md](smart-playlists.md)) |
| `GET /api/playlists/{id}?offset=…&limit=…&random=…` | | The page: the playlist and its tracks in order. A smart playlist is computed now: its tracks from `offset` (default 0), at most `limit` (1 to 500, default 100), and its rules in `smart`. With `random=true`, `limit` tracks drawn from the whole smart playlist instead, in its order |
| `GET /api/playlists/{id}/unavailable?offset=…&limit=…` | | Unavailable rows of an owned manual playlist in current order. Skip `offset` unavailable rows (default 0), return up to `limit` (1 to 500, default 100). A shared playlist owned by someone else returns 403, a hidden or unknown one returns 404, and a smart playlist returns 422. |
| `PATCH /api/playlists/{id}` | `{"name"?, "description"?, "shared"?, "smart"?}` | 204; `smart`, the rules, only on a smart playlist (else 422 `invalid_request`) |
| `DELETE /api/playlists/{id}` | | 204 |
| `POST /api/playlists/{id}/played` | | 204 on recording the current user's last play. 401 without a session, 404 `not_found` for a missing or invisible playlist. |
| `POST /api/playlists/{id}/copy` | | 201 with the page of the copy |
| `POST /api/playlists/{id}/tracks` | `{"tracks": [ids], "position"?}` | 204: the tracks, in that order, at `position` (0 to the length) or at the end |
| `DELETE /api/playlists/{id}/tracks/{position}` | | 204: the tracks after it move up |
| `POST /api/playlists/{id}/move` | `{"from", "to"}` | 204: "Sposta in cima" is `to` 0, "Sposta su" `from - 1`, "Sposta giù" `from + 1` |
| `GET /api/playlists/{id}/covers` | | Active kind and ID, up to four album IDs and hashes, images newest first and daily image usage of the caller |
| `POST /api/playlists/{id}/covers/upload?name=…` | JPEG, PNG or WebP | 201 with the saved image |
| `PUT /api/playlists/{id}/cover` | `{"mode":"collage"}` or `{"mode":"image","image_id":9}` | 204 on selection, 404 for an image outside this playlist |
| `DELETE /api/playlists/{id}/covers/{image}` | | 204 on deletion, 409 `in_use` for the active cover |
| `GET /api/images/playlist/{id}/covers/{image}?size=…&v=…` | | Saved cover as WebP |
| `POST /api/playlists/{id}/cover/prompt?lang=it` | | `{"prompt", "refined"}`: the prompt of a generated cover ([ai.md](ai.md#generated-playlist-covers)) |
| `POST /api/playlists/{id}/covers/generate` | `{"description"}` | 201 with the saved image, without applying it |
| `GET /api/images/playlist/{id}?size=…&v=…` | | The cover, as for an album ([images.md](images.md)); 404 while it has none |
| `POST /api/smart/preview` | The rules | The preview of a smart playlist ([smart-playlists.md](smart-playlists.md)) |

- A playlist in the list: `id`, `name`, `description`, `kind`, `owner_id`, `owner` (display
  name), `mine`, `shared`, `cover_kind`, `cover_hash`, `track_count` (available or not),
  `duration_ms` (of the available tracks), `created_at`, `updated_at` and `played_at`. Each listener
  sees only their own last start, or null until they play the playlist. Recording a play leaves
  `updated_at` and the list order unchanged and sends no event.
- The page adds `tracks`: `position`, `track_id`, `added_at` and `track`, the track as the Tracks
  list has it ([library-api.md](library-api.md)), with the data of the user who reads; `track` is
  null when the track is not available, and the player skips it.
- A name has 1 to 200 characters, white space around it removed; a description at most 2000. A
  position out of range, an empty list of tracks, a change that takes a manual playlist past 10,000
  tracks (each page of it is read whole) or an unknown field: 422 `invalid_request`. A track
  that is not in the library (unknown or missing): 404 `not_found`, and nothing is added. A smart
  playlist has no tracks to change: 422.
- The copy takes the name, description, kind, rules and tracks; it is not shared and has the
  collage cover, made for it in the background.

## Covers

Each playlist has a cover: `cover_kind` says which, `cover_hash` changes with it, so the
web app asks for `/api/images/playlist/{id}?size=256&v=<cover_hash>` and a new cover has a new URL. The files
are JPEG images of 1024×1024 in `data_dir/playlists/covers/<sha256>.jpg` (`cover_ref`); two
playlists with the same image share the file.

- **Collage** (`collage`, the default): the covers of the first four different albums of the
  available tracks, in the order of the playlist, in a 2×2 grid; with fewer than four albums, the
  cover of the first alone. Each cover is cut to its central square. Albums without a cover, or
  whose cover file cannot be read, are skipped; without any, `cover_hash` is null and the web app
  shows a placeholder. The worker keeps the first source until it knows the layout. It can
  then use it at full resolution without reading it twice. It reads other sources one at a
  time and uses a background decode slot for each tile. When fewer than four candidates
  remain including the first readable cover, that cover alone is sufficient.
  See `melodico_media::images::playlist` and
  `crates/melodico-server/src/playlists/collages.rs`.
- A track change, a copy, choosing "Collage" or deleting a playlist queues its ID for the
  background worker. It keeps each pending ID once. The batch is due after one quiet second
  or ten seconds from its first change, whichever comes first. If the worker is still busy,
  it takes the batch as soon as it finishes the current round. Changes during rendering or
  cleanup go into the next batch, even for the playlist being processed. A changed cover
  sends `playlist.changed` to its viewers.
- The worker checks all collages at startup to recover pending changes and fill missing covers.
  It also checks them after each scan, which can mark tracks missing or change an album cover.
  After a successful read of the sources, the worker keeps a hash of the inputs. If the hash
  matches and the file still exists, it reuses the collage without decoding the covers again.
  When a source cannot be read, the worker publishes the result from the remaining covers
  and retries on the next check even if the hashes are unchanged. An unchanged collage sends
  no event.
- A smart playlist makes its collage from the albums of the first 500 tracks its rules
  give now, with the data of its owner: when it is created, when its rules are saved, and at each
  local midnight, when every collage is asked for again, since its tracks change with the date.
- **Upload an image** (`upload`, "Carica un’immagine"). Send a JPEG, PNG or WebP of at most 10 MiB as the body
  of the upload request. After checking access, melodico checks both sides are at least 600 pixels and decodes it
  (at most 50 million pixels), turns it as its EXIF orientation says, cuts its central square and
  encodes a new JPEG of 1024×1024: no metadata of the file (EXIF, GPS, comments) gets through.
  An invalid image gets 422 `invalid_image`, a larger body 413. The optional name is the last
  path segment, trimmed and limited to 200 characters. The upload leaves the active cover unchanged.
- **Selection** applies an image from the history or returns to the collage. The server rebuilds
  the collage in the background. Selecting, uploading or deleting images never changes track order.
- **Generated with AI** (`ai`, "Generata con l’AI"). The `cover_image` model generates an image
  from a description the user can edit before generating. See [ai.md](ai.md#generated-playlist-covers)
  for the prompt, limits and errors.
- **History** keeps every upload and generated image until deleted with its playlist or individually.
  An active image sets `cover_id`, `cover_kind`, `cover_hash` and `cover_ref` together. The collage has
  no `cover_id`. Upgrades retain the active and previous saved images.
- After each round of collages, files absent from both playlists and their histories and older than 10 minutes are removed, so
  an upload in progress keeps its file.

## Search and events

- Triggers on `playlists` keep their names in the search index (`search_items`, `kind`
  `playlist`); each write that sets a name folds it in its transaction (`search::sync`).
  `GET /api/search` finds the playlists of the user and the shared ones ([search.md](search.md)).
- Each change sends `playlist.changed` with `{"id"}`: to the open views of the owner, and to every
  user when the playlist is shared, or was until this change. The views read the playlist again;
  a 404 means it was deleted or is no longer shared.

## Web app

The rules editor of the smart
playlists is in [smart-playlists.md](smart-playlists.md#web-app).

- **The list** (`/playlists`): the playlists of the user and the shared ones, in the order of the
  API (the last changed first, "Ordina: Modificate di recente"). Each card shows the cover, the
  "SMART" badge, "Riproduci", the number of tracks and when the playlist changed ("aggiornata
  ieri"; a smart one "Si aggiorna da sola"), and the owner of a shared one ("di Marco · condivisa
  con te"). Before them, "Crea una playlist" makes an empty playlist and "Crea una playlist smart"
  opens the rules editor; a listener sees neither. The chips "Tutte", "Le mie" (the manual playlists
  of the user), "Smart" and "Condivise con me", each with its count, filter the list ("Condivise con
  me" hides the two cards). "Grandezza copertine" sets the size of the covers: it is the preference
  `cover_size` of the album grid. "Ordina" is a label only, as the list has one order; there is
  no grid/list toggle.
- **The sidebar** shows the most recently played playlist first. Ties and playlists never played
  keep the API order, with unplayed playlists last. The web player records a start from a card,
  search, Play, Shuffle or a track on the playlist page. Subsonic apps do not record playlist starts.
  Only the rows scroll. Each one
  has a square cover or placeholder and a name that shortens to leave room for the SMART badge.
  Collapsing the sidebar leaves just the squares. "Your playlists" ("Le tue playlist") opens the
  list. For users who can create playlists, "+" ("Nuova
  playlist") opens a menu with the two cards of the list, "Crea una playlist" (an empty playlist)
  and "Crea una playlist smart" (the rules editor). A new playlist is named "Nuova playlist", or
  "Nuova playlist 2" and so on when the user has one with that name.
- **The page** (`/playlists/{id}`): the current cover, "Playlist" or
  "Playlist condivisa con te", the name, the description, "Creata da te" or "di Marco", the tracks
  and the length. "Riproduci" plays the available tracks in order, "Casuale" shuffled from one at random,
  as on the album page ([Queue](streaming.md#queue)). Of a smart playlist with more than 500 tracks
  "Riproduci" plays the first 500, from a card, the Home and the search too, and "Casuale" 500 drawn from
  all of them. The owner of a manual playlist has "Aggiungi brani" (a search dialog: tick the tracks, then
  add them at the end), the owner of a smart playlist "Modifica regole" (the rules editor), and either,
  with `share_playlists`, the "Condividi" toggle. The owner has "Azioni": "Rinomina" (name and
  description) and "Elimina", which asks first. A user who sees a playlist shared by another has
  "Salva una copia", which opens the copy; a listener has not.
  Switching the owner to listen-only removes editing controls from the open page.
  They can still play the playlist.
- **Change cover** opens from the artwork or the actions menu. The dialog starts with the active
  option. Preview the automatic collage, upload a photo or pick an earlier upload or AI image from
  **Your covers**. New images go to the front of the history. **Use this cover** applies the
  preview. Cancelling leaves saved images available, and you can delete any inactive one.
  **Generated with AI** shows the cost and remaining daily allowance. Write a description,
  use **Suggest** or reuse a description from history. **Generate** saves the image for
  preview. You can upload another image or close the dialog while generation runs.
  While a suggestion or generation runs, both buttons stay disabled for that playlist and user
  in the same tab, even after navigating away and returning. The new image joins the
  history without replacing a selection made after reopening. Selecting a saved image makes
  no provider call.
- **The tracks** of the page: number, cover, title and artists, album, "Aggiunto il", length; the
  track playing shows in the accent. A click on a row, but for its links and its menu, plays the
  playlist from there; on the track of the player it pauses or resumes. The owner of a
  manual playlist moves a track from its menu ("Sposta in cima", "Sposta su", "Sposta giù"), by
  dragging its row, or with Alt+ArrowUp and Alt+ArrowDown, the focus following the track; "Togli
  dalla playlist" takes it out, with "Annulla" in the toast (not for an unavailable track, which the
  server no longer adds). A track gone from the library shows
  greyed out as "Brano non disponibile" and is skipped in the queue. A track the user disabled keeps
  its title, greyed out, and is skipped too. Playing a repeated track
  starts at the selected occurrence and records one playlist start; while it is the track of the player, each of
  its rows pauses or resumes it. A playlist deleted, or no longer shared, is not found.
- **A smart playlist** shows the "SMART" badge, its rules as chips
  ("Voto" "almeno 4 stelle", list "Regole della playlist") and "Si aggiorna da sola" after its
  length. Its tracks are those its rules give now with the data of the owner, also for a user who
  sees it shared, and the first 500 show; the column "Voto" (the rating of who reads) takes the place
  of "Aggiunto il", the note gives the order ("Ordinati per voto più alto", "solo i primi 50" with a
  limit), and the rows have no menu. "Salva una copia" makes a smart playlist of the viewer with the
  same rules, computed on the viewer's data.
- **"Aggiungi a playlist"** in the menu of a track or an album (not for a listener), with the hint
  "Scegli una playlist" for a track and "Aggiunge tutti i brani" for an album, opens "Nuova playlist", which makes a playlist with the track or the album,
  and the playlists of the user. A track ticks the manual playlists that hold it: a tick adds it
  ("Aggiunto a X: titolo"), another takes it out ("Tolto da X: titolo"). An album is added at the
  end. If loading the tracks fails, the menu reports that the change could not be saved.
  The playlist stays unchanged and the same action can be tried again.
  The smart playlists stay disabled, "Smart: si aggiorna da sola".
  When access changes, the app cancels the pending playlist refresh and membership checks
  before requesting the user's current permissions.
- **The selected tracks** of a list (`lib/playlists/AddSelection.svelte`, in the selection bar of the
  Tracks page, which ends the selection once the tracks are in a playlist):
  "Aggiungi a playlist" offers "Nuova playlist con questi brani", a dialog with the name ("Il
  meglio di Pittori" when the tracks share their only artist, "Jazz · selezione" their only genre,
  else "Selezione del 9 dicembre"), then "Oppure aggiungi a" and the manual playlists of the user.
