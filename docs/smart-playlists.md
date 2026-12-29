# Smart playlists

A smart playlist chooses its own tracks: rules on the library, an order and a limit.
It is evaluated each time it opens, with the data of its owner (ratings, plays, favorites), also when
another user opens it shared. The code lives in
`melodico_core::playlists::smart`.

## The rules

The rules are a versioned JSON document, kept in `playlists.rules`:

```json
{
  "v": 1,
  "match": "all",
  "rules": [
    {"field": "rating", "op": "gte", "value": 4},
    {"field": "genre", "op": "is", "value": [12, 34]}
  ],
  "order": "rating",
  "limit": 50
}
```

| Key | Value |
| --- | --- |
| `v` | The version of the schema: `1` |
| `match` | `all` ("tutte le regole"): a track meets every rule; `any` ("almeno una"): at least one |
| `rules` | At most 50 rules, each `{"field", "op", "value"}`; none: the whole library |
| `order` | The order of the tracks, below |
| `limit` | "Solo i primi": at most this many tracks, 1 to 1000; `null` or absent for every track |

Unknown keys are refused.

### Fields and operators

| `field` | Label | `op` | `value` |
| --- | --- | --- | --- |
| `rating` | Voto | `gte` almeno, `lte` al massimo, `eq` esattamente | 1 to 5 stars; a track without a rating counts as 0 |
| `genre` | Genere | `is` è uno di, `not` non è nessuno di | 1 to 50 genre ids (`/api/genres`), including secondary genres |
| `artist` | Artista | `is` è uno di, `not` non è nessuno di | 1 to 50 artist ids (`/api/smart/artists`), including guests and artists on compilations |
| `year` | Anno | `gte` dal, `lte` fino al, `eq` è | 1950 to the current year; the year of the track, else of its album. A track without a year meets no year rule |
| `plays` | Ascolti | `gte` almeno, `lte` al massimo | 0 to 500 |
| `plays` | Ascolti | `never` mai ascoltato | none (`null` or absent) |
| `last_played` | Ultimo ascolto | `within` negli ultimi, `not_within` non negli ultimi | Days: `7`, `30`, `90` (3 months), `180` (6 months), `365` (1 year). A track never played is "not within" |
| `added` | Aggiunto | `within` negli ultimi, `before` prima degli ultimi | The same days |
| `favorite` | Preferito | `is` | `true` (sì) or `false` (no) |
| `quality` | Qualità | `is` è, `not` non è | `hires` (Alta risoluzione: lossless with more than 16 bits or more than 48 kHz), `lossless` (lossless, not high resolution), `lossy` ("Compresso (MP3, AAC, Opus…)": every lossy format) |
| `duration` | Durata | `gt` più di, `lt` meno di | 1 to 30 minutes |

Genre and artist rules accept a single positive integer or an array of ids. Only the first occurrence
of each id counts, in selection order. A single distinct id is always saved as an integer. With `is`, any selected value matches. With `not`, any selected value
excludes the track from that rule. A track counts once per rule even when several credits match.
The example above requires at least four stars and either genre 12 or genre 34.
Use two separate artist rules and `all` for a duet.

The scan keeps a genre or an artist that a rule names, also without tracks: the playlist then has none of
its tracks, and finds them again if they come back. An id that names no genre or artist matches no track.

### Orders

| `order` | Label | Tracks |
| --- | --- | --- |
| `rating` | voto più alto | The highest rating first, then the most plays |
| `plays` | numero di ascolti | The most plays first |
| `longest` | durata, dai più lunghi | The longest first |
| `shortest` | durata, dai più corti | The shortest first |
| `added` | aggiunti di recente | The last added first |
| `last_played` | ascoltati di recente | The last played first; tracks never played last |
| `year` | anno, dai più recenti | The newest first |
| `title` | titolo, dalla A alla Z | By title |
| `artist_album` | artista e album | By main artist of the album, year, album, disc and number |
| `random` | a caso | Shuffled, the same order all day long |

Ties go by track id.

### Validation

A definition is checked when it is saved and previewed. Each problem names its rule (`rule`, from
0) or the definition as a whole (`rule` null), with a message for people:

```json
[{"rule": null, "message": "the version of the rules is 1"},
 {"rule": 1, "message": "a year goes from 1950 to this year"}]
```

## Evaluation

A smart playlist is evaluated when it opens (`melodico_core::playlists::smart::evaluate`):

- on the tracks of the library that are not missing and that the owner has not disabled;
- with the ratings, plays, favorites and disabled tracks of the **owner**, also when another user
  opens it shared; the tracks then show the data of the user who reads;
- without rules, on the whole library;
- "negli ultimi N giorni" counts back from now, in seconds.

The SQL is built with `sqlx::QueryBuilder` (`smart/sql.rs`): every piece of SQL text is a fragment
of the code, chosen by the checked rule, and every value is bound. A rule is checked into a typed
condition before it reaches the builder, so no text of a request becomes SQL.

Two queries run at the same time, each on a connection of its own:

- the counts: the tracks that meet the rules and their length; the preview also counts the tracks
  that meet each rule, in one pass over the library, while the page
  counts only the tracks of the rules, so that SQLite can start from an index (a genre or an artist
  is `t.id IN (SELECT … WHERE genre_id = ?)`);
- the ids of the tracks in order: with a limit, the first `limit` (at most 1000), which give the
  total and the length; without, the page asked for.

When a playlist has more tracks than its page shows, "Casuale" asks for a draw (`random=true`): tracks at
random, new ones at each request, from the whole playlist within its limit, without the ones disabled by
the user who reads. They come in the order of the playlist, which the queue shows again when shuffle goes
off. The counts stay those of the whole playlist.

The order "a caso" stays the same all day. Its seed is the low 31 bits of the first big-endian
32-bit word of the SHA-256 digest of `<playlist id>/<date>`, using the server's local date (`TZ`).
Each track sorts by
`x² mod p`, with `x = (track id × 1103515245 + seed) mod p` and `p = 2^31 − 1`. It changes at
midnight.

## API

See [playlists.md](playlists.md) for the rest of the playlists API.

| Request | Body | Answer |
| --- | --- | --- |
| `POST /api/playlists` | `{"name", "description"?, "smart": <rules>}` | 201 with the page of the new smart playlist |
| `PATCH /api/playlists/{id}` | `{"smart": <rules>, …}` | 204: the new rules; 422 `invalid_request` on a manual playlist |
| `GET /api/playlists/{id}?offset=…&limit=…&random=…` | | The page, computed now: `track_count` and `duration_ms` of the whole playlist, its tracks from `offset` (default 0), at most `limit` (1 to 500, default 100), the rules in `smart`, and the names of the genres and artists in them (`rule_genres`, `rule_artists`: `[{"id", "name"}]`), also of those without tracks now. With `random=true`, a draw of `limit` tracks, in the same order, instead of those from `offset` |
| `GET /api/smart/artists` | | Available artists as `[{"id","name"}]`, ordered by sort name |
| `POST /api/smart/preview?playlist=…&offset=…&limit=…` | The rules | `{"total", "matched", "duration_ms", "hits", "tracks", "name"}`: `tracks` from `offset` (default 0), at most `limit` (1 to 500, default 50) |

Rules that are not valid get 422 `invalid_rules`, with the problems in `details`:

```json
{"error": {"code": "invalid_rules", "message": "the rules are not valid: see details",
           "details": [{"rule": 1, "message": "a year goes from 1950 to this year"}]}}
```

The preview evaluates the rules with the data of the user who edits them, as the owner they will
be: `total` and `duration_ms` are those of the playlist, within its limit; `matched` counts the
tracks that meet the rules before the limit; `hits` the tracks that meet each rule alone, in the
order of the rules; `tracks` are those from `offset`, at most `limit`, so the editor shows more
("Mostra altri 40") before the rules are saved. `playlist` names the smart playlist being edited:
the order "a caso" is then the one its page has today; without it, that of a new playlist. `name` is the name the rules suggest ("Nome proposto dalle regole. Puoi cambiarlo."), in Italian and English, limited to
200 characters. It uses the first positive genre rule (or artist rule if there is no such genre)
and the first minimum rating. For two names it uses "Jazz or Rock", for four "Jazz and 3 more",
in selection order.

| Rules | `it` | `en` |
| --- | --- | --- |
| Genre and rating | Elettronica da 4 stelle (1: "da 1 stella") | Elettronica, 4 stars and up |
| Genre | Elettronica · smart | Elettronica · smart |
| Rating | Voto 4 e più | Rated 4 and up |
| Neither | Nuova playlist smart | New smart playlist |

## Web app

The rules editor is in `web/src/lib/smart/`. It opens at
`/playlists/new-smart` ("Crea una playlist smart") and, for the owner of a smart playlist, at
`/playlists/{id}/rules` ("Modifica regole"); any other playlist is not found there.

- **Presets** (a new playlist only): "★★★★ Elettronica" (rating at least 4 and the genre
  Elettronica or Electronic, shown only when the library has it), "Mai ascoltati", "Novità del mese"
  (added in the last 30 days), "Solo alta risoluzione" and "Brani brevi e amati" (shorter than 4
  minutes and favorite). The third preset, “Rediscoveries” (“Riscoperte”), selects tracks played
  at least once but last played more than 90 days ago. Change the period in the second rule.
  The highest ratings come first, and unrated tracks qualify too. Unless you start from Tracks, a new playlist
  starts from the first preset. A preset replaces the rules. Any change to a rule unselects it.
- **The name**: the one the rules suggest ("Nome proposto dalle regole. Puoi cambiarlo."), the
  preset's own name for the other presets, or the one the user sets with "Rinomina" ("Nome scelto
  da te."). The name follows each key, so "Salva" keeps a name written and not confirmed; Enter
  or the round accent check beside the field closes the field. An empty name goes back to the
  suggested one.
- **The rules**: "Includi i brani che rispettano" "tutte le regole" or "almeno una"; each rule has
  its field, its operator, its value (stars, a menu, a stepper with "Diminuisci" and "Aumenta" for
  year, plays and minutes, or "Sì"/"No"), the tracks it meets alone ("38 brani") and "Elimina la
  regola". Genre and artist rules start empty. Open the picker to search and
  check up to 50 entries. The selection stays while you search. Uncheck an entry to remove it,
  even if it has disappeared from the library. Empty selections do not affect the preview and
  prevent saving. The playlist page shows the first three names and the remaining count.
  A new rule takes the focus and the default of its field (4 stars, from 2020, 20 plays,
  6 months, 30 days, favorite, Hi-Res, 5 minutes); "mai ascoltato" has no value. "Ordina per" sets the order and
  "Limita il numero di brani" with "Solo i primi" 25, 50, 100 or 200 the limit.
- **"Selezionati dalle regole"**: the tracks of the playlist out of the library, their length, the
  share of the library and the limit; "Salva playlist smart" saves (the toast "Salvata «nome»: N
  brani. Si aggiornerà da sola.") and opens the page; "Annulla" goes back without saving.
- **"Brani della playlist"**: the preview, 250 ms after the last change, with the data of the user;
  the first 40 tracks with "Show more" up to 500. For longer playlists the preview keeps the full
  track count visible at the end. A click on a row plays
  the tracks shown from there. With no track, "Nessun
  brano rispetta queste regole"; without rules, the note that the playlist would hold the whole
  library.

In the list (`GET /api/playlists`) a smart playlist has the `track_count` and `duration_ms` of its
rules now, as its page has them: each smart playlist in the list is evaluated (the counts only).
If a definition cannot be read or validated, the list reports zero tracks and zero duration for
that playlist. The other playlists are still available.

## Starting from Tracks

The Tracks page keeps the selected status, genre, decade, quality, sort column and direction in its URL.
With a filter active, “Save as smart playlist” opens an editable draft with the same query string.
Cancel returns to those controls. Only confirming the save creates a playlist. Listeners cannot
open this editor. The draft uses all rules, with no limit, regardless of the visible track page.
The preview fetches the first 40 tracks and their total. It does not retrieve the complete track list.

| Tracks selection | Smart playlist |
| --- | --- |
| Favorites | Favorite is true |
| Rated | Rating at least 1 |
| Never played | Plays, never |
| Disabled | Cannot be transferred. Every smart playlist excludes disabled tracks |
| Genre | Same genre id, including secondary genres |
| Past decade | From its first year through its last year, inclusive |
| Current decade | From its first year onward, with no upper bound |
| Hi-Res or Lossy | The matching quality class |
| Lossless | Quality is not compressed, including Hi-Res |

Both year filters use the album year when the track year is missing. Tracks missing both years
do not qualify. The current decade remains open as new years arrive. After the decade ends,
newer tracks will still qualify until you add an upper bound.

Artist and title A–Z, duration either way and descending year, date added, rating, play count
and last play each map to the corresponding smart order. Other sorts start with “artist and
album” and a notice in the editor. Descending sorts can differ for ties. Tracks uses descending
track id, whereas smart playlists use ascending track id, with play count first for equal ratings.
