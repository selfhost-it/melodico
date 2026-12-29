# Search

melodico finds albums, artists, tracks and playlists whose name holds what the user types, whatever the
case and the accents: "beyonce" finds "Beyoncé". The web app's ⌘K palette and the Subsonic
`search3` use it. The code is in `crates/melodico-core/src/search.rs`.

## Index

Migration `0012_search` creates the index. Migration `0014_playlists` adds the playlist triggers.

| Table | Contents |
| --- | --- |
| `search_items` | One row per album, artist, track and playlist: `kind`, `ref_id` (the id of the item), `text` (the name shown), `norm` (the name folded) |
| `search_fts` | FTS5 without content (`contentless_delete`), rowid the id of the row of `search_items`: `kind`, `ref_id` not indexed, `text` (`norm`, or `text` until it is folded); tokenizer `trigram remove_diacritics 1` |

- Triggers on `albums`, `artists`, `tracks` and `playlists` add, rename and delete the rows of `search_items`, and
  triggers on `search_items` keep `search_fts`: every writer keeps the index, scan, import or edit,
  and a renamed item is found by substring at once, through its `text`.
- `norm` is the name in lower case, with compatibility forms and diacritics folded and runs of white space
  as one space (`search::fold`). SQL cannot fold accents, so a renamed item has `norm` NULL until
  `search::sync` folds it; the triggers then index `norm` in place of `text`. The scan calls it after
  each batch, in the batch's transaction; opening the database calls it too, for the rows a migration
  added. A writer of names outside the scan calls it after its writes.
- The tokenizer option `remove_diacritics` needs SQLite 3.45 or later. sqlx builds SQLite into the
  binary (`libsqlite3-sys`, feature `bundled`); a test checks the version.

## Matching

A query is folded like the names, then:

- with 3 characters or more, it matches a name that holds it anywhere: one phrase in `search_fts`, so
  its trigrams in a row. Name and query are folded alike: "e=mc2" and "E=MC²" both find "E=MC²", and
  a name with a tab or a double space is found with one space. Quotes in the query are part of the
  text, never FTS5 syntax;
- with 1 or 2 characters, which make no trigram, it matches a name that starts with it: a range of
  `norm` (`norm >= q AND norm < q || U+10FFFF`), the indexed form of `LIKE 'q%'`, on the index
  `search_items_by_norm` (`kind`, `norm`). `%` and `_` are characters like any other.

Each match is exact (the whole name), a prefix (the start of the name) or a substring.

## API

`GET /api/search?q=beyonce&types=album,artist,track,playlist&limit=10`, for a signed-in user:

| Parameter | Meaning |
| --- | --- |
| `q` | The text to find; empty, nothing is found |
| `types` | Kinds separated by commas; every kind if missing. Another name: 422 `invalid_request` |
| `limit` | Items per kind, 1 to 50, 10 if missing; out of range: 422 `invalid_request` |

The answer has one list per kind, empty for a kind not asked for:

```json
{
  "albums": [{ "id": 1, "title": "Lemonade", "artist_id": 3, "artist": "Beyoncé", "year": 2016, "cover_hash": "9f2c" }],
  "artists": [{ "id": 3, "name": "Beyoncé", "album_count": 1, "image": "123" }],
  "tracks": [{ "id": 7, "title": "Hold Up", "artist": "Beyoncé", "album_id": 1, "album": "Lemonade", "duration_ms": 221000, "cover_hash": "9f2c" }],
  "playlists": []
}
```

- Order: exact matches, then prefixes, then substrings. On a tie, what the user played most comes first
  (`play_stats`: a track's plays, the plays of an album's tracks, of an artist's tracks), then the name.
- Only what the user can see: nothing without the music library; present tracks only (not
  `missing_since`); albums with present tracks; artists with an album, a track or a guest appearance
  among them.
- Playlists: the user's own and the shared ones ([playlists.md](playlists.md)), each
  `{ "id", "name", "cover_hash" }`; on a tie, by name.
- `cover_hash` is the `v` of the cover URL (of the album, for a track); null without a cover, and
  then the palette asks for no image.
- `image` of an artist is the `v` of its picture URL (`/api/images/artist/{id}`), as in the list of
  the artists; null without a picture, and then the palette shows its gradient.

The apps search through `search2` and `search3` of the Subsonic API with the same index and the same
match order, then by name, without the plays, so that an offset pages stably
([subsonic.md](subsonic.md#search)).

## Performance

`search_timing` scans a library into `data_dir` on its first run and gives a user plays on every
tenth track. Every run then times 500 searches of 1 to 8 characters taken from the names of the library
(`search::find`, limit 10), on each kind and on every kind:

```sh
cargo run --release -p melodico-scanner --example search_timing -- ~/perf100k ~/search-data
```


`search::find` searches the kinds at the same time, each on a read connection of its own. The hits stay
in SQLite: the query of each kind reads them as a subquery, because a query of a few characters can
match tens of thousands of tracks, and only the first `limit` of them get their artist and album.

## Palette

Open the search palette (`web/src/lib/search/`) with ⌘K, Ctrl+K or the search pill in the top bar.
On Audiobooks and Authors, including their detail pages, the shortcut focuses the local search field.

- It asks `/api/search` with `limit=5` 150 ms after the last key, and lists the results by kind: albums,
  artists, tracks, playlists, each with its cover (an artist, or an album without a cover, has a
  placeholder). A track opens its album.
- It follows the combobox pattern of ARIA 1.2: the field is a `combobox` that controls a `listbox` of
  `group`s of `option`s, and `aria-activedescendant` names the active option while the focus stays in
  the field. ↑/↓ move, Enter opens, Shift+Enter plays (once the player sets `playback.play`;
  until then it opens), Escape closes.
- With nothing typed it lists the last 5 searches that opened a result. They stay in the browser's local
  storage, one list per user, and never reach the server.
