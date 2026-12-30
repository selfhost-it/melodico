# Open Library

melodico is not affiliated with Open Library. Only admins with Audiobooks access
can search, compare, import or refresh metadata. Nothing runs in the background. An admin
can turn off Open Library under **Settings → AI and services → Metadata providers**. It is on by
default. The switch saves immediately. Monitoring shows **Off** and the server stops sending requests
to Open Library until an admin turns it back on.

## In the web app

Choose **Search metadata** in a book's menu in Audiobooks or on the book page. The same action
appears below an empty synopsis. Opening the dialog sends the title and first author to Open Library
through the server. You can change the words or enter an ISBN, including its hyphens, and press Enter.
Use the arrow keys to select a work and Enter to compare it. **More results** appends the next page.

The comparison shows the authors, year and synopsis from your files alongside Open Library's values.
Choose an edition to prefer its cover. An ISBN search selects the edition for you. On the first import the cover
switch starts on only if the book has no cover and Open Library has one. Later comparisons identify
the current cover and reuse the saved choice. Turn the switch off to restore the file cover, if any.
When no cover is offered, the switch is disabled and the current cover and preference stay in place.
If an image fails to download or decode, the app keeps the current cover and tells you that the
metadata was updated without the new image. Choose **Fill in empty fields only**
to keep existing file values. Check the result for each field before importing. You can go back to
the results or close the dialog with Escape without importing.

After an import, open **Search metadata** again to see the work and import date. **Refresh from
Open Library** downloads fresh data and repeats the import with the saved edition, mode and cover
choice. If the service is unavailable, you can retry in the same step.

## Client

The server uses the [public API](https://openlibrary.org/developers/api) at `https://openlibrary.org/`
and the [Covers API](https://openlibrary.org/dev/docs/api/covers) at `https://covers.openlibrary.org/`.
No API key is needed. See [configuration](configuration.md#open-library) for mirrors and contact details.

- The default User-Agent is `melodico/<version> (+https://github.com/selfhost-it/melodico)`. With a
  contact it is `melodico/<version> (<contact>)`. This sends the contact to the service on every request.
- All users share a sliding window of one request per second, or three with a contact. Images count too.
  Up to 64 search responses are reused for ten minutes per path and query in memory.
- A connection has five seconds and a request has fifteen. The client retries connection failures and
  HTTP 429, 502, 503 and 504 after one second and then two. It never retries a timeout. For 429 a longer
  Retry-After in seconds wins up to ten seconds. Above that the request fails immediately as busy.
- A 404 means no record. Invalid JSON, unexpected statuses, network errors and exhausted retries are
  reported as provider failures. Logs omit the query.

## Tests

Tests use local fake servers. On 19 December 2026 the manual recorder (`record-fixtures openlibrary`)
saved public JSON responses under `crates/melodico-providers/tests/fixtures/openlibrary/`.
Author search returned bare keys like `OL34184A`. ISBN 9780140328721 returned HTTP 302 to the edition.
The merged author OL7825801A returned HTTP 200 with type `/type/redirect` and location
`/authors/OL34184A`. No 429 occurred. Tests cover both forms of throttling, with and without Retry-After.
The covers host was unreachable during recording. Tests simulate the documented 404 for
`?default=false` and HTTP redirects, including the case of images hosted separately.

## Catalog

A work is independent of its editions. The model in `melodico_core::books::model` uses bare provider ids.
[Search](https://openlibrary.org/dev/docs/api/search), [books](https://openlibrary.org/dev/docs/api/books)
and [authors](https://openlibrary.org/dev/docs/api/authors) are exposed by the provider as follows.

| Method | GET path and parameters | Result |
| --- | --- | --- |
| `search_works` | `/search.json` with words (`q`), `title` or `author`, selected fields, limit 10 and page | Work summaries, total from numFound |
| `search_authors` | `/search/authors.json` with q, limit 10 and offset | Author summaries |
| `isbn` | `/isbn/{isbn}.json` | Edition |
| `work` | `/works/{id}.json` | Work, including subjects, description and author ids |
| `editions` | `/works/{id}/editions.json` with limit 50 and offset | Editions, total from size |
| `edition` | `/books/{id}.json` | Edition, including ISBNs, publishers, MARC language codes, date, pages, format, identifiers and first work reference |
| `author` | `/authors/{id}.json` | Author, including alternate names, dates, bio, photos, links and remote_ids |
| `author_works` | `/authors/{id}/works.json` with limit 50 and offset | Bibliography and total |
| `ratings` | `/works/{id}/ratings.json` | Summary average and count, absent without votes |
| `subject` | `/subjects/{slug}.json` with limit 10 and offset | Work summaries by subject, in lowercase with underscores for spaces |

An ISBN-10 or ISBN-13 with a valid check digit can include spaces, hyphens and an optional `isbn:` prefix.
Work and edition ids are case insensitive. Links on openlibrary.org under `/works/`, `/books/` or
`/isbn/` also give direct lookups. Other text, including an invalid ISBN, is searched as words.

References may be strings or key objects. Text can be plain or wrapped in a value object. Blank and
missing optional fields are empty. The converter keeps up to 50 subjects, unique positive image ids,
and the first four-digit year from 1000 to 2100 in first_publish_date. Search pages skip duplicate ids
and records without a title or name. A single record needs an id and title or name. HTTP redirects
and up to three `/type/redirect` records produce aliases of the canonical id. A `/type/delete` is absent.

### Field mapping

The model keeps names such as `title`, `subtitle`, `publishers`, `birth_date` and `death_date`.
The following fields change name or shape during conversion.

| Record | Open Library | Internal field and conversion |
| --- | --- | --- |
| Work, edition, author | `key` | `id` is the uppercase identifier without `/works/`, `/books/` or `/authors/`. Previous ids go in `aliases`. |
| Work | `authors[].author` or `authors[]` | `author_ids` contains distinct author ids in credit order. |
| Work | `first_publish_date` | `first_publish_year` holds the first valid year in the date. |
| Work and author | `description` and `bio` | The corresponding field holds the plain string or the object's `value`, with CRLF converted to LF. |
| Work and author | `links`, `wikipedia` | `links` combines distinct HTTP and HTTPS URLs. The host supplies any missing title. |
| Work and edition | `covers` | `cover_ids` keeps unique positive ids in source order. |
| Edition | `works[0]` | `work_id` is the first referenced work's id. |
| Edition | `languages[].key` | `languages` keeps MARC codes, so `/languages/ita` becomes `ita`. |
| Edition | `isbn_10`, `isbn_13` | The ISBN lists omit spaces and hyphens and use uppercase X for a final check digit. |
| Edition | `number_of_pages`, `identifiers` | `pages` is a number. `external_ids` maps each source to a list of identifiers. |
| Author | `photos`, `remote_ids` | `photo_ids` keeps unique positive ids. `external_ids` maps each source to a single identifier. |
| Work search | `author_key`, `author_name`, `language`, `cover_i` | `authors` pairs ids and names by position. `languages` holds the language list and `cover_id` the positive cover id. |
| Ratings | `summary.average`, `summary.count` | `Rating` holds `average` and `count` when an average and at least one vote are present. |

## Archive

The server keeps these files under `data_dir/openlibrary/`. Search results stay in memory only.

| File | Contents |
| --- | --- |
| `works/{id}.json`, `editions/{id}.json`, `authors/{id}.json` | Raw record or redirect to a canonical id |
| `works/{id}.ratings.json` | Ratings |
| `works/{id}.editions-{offset}.json` | Page of editions, also saved as individual records |
| `authors/{id}.works-{offset}.json` | Page of the bibliography |
| `isbn/{isbn}.json` | Pointer to the edition |
| `covers/{id}.jpg` | Large cover by numeric id |
| `photos/{id}.jpg` | Large photo by numeric id or, if absent, author id |

Writes use an atomic rename. The file modification time gives `fetched_at` in Unix seconds.
Saved reads follow up to three local redirects and download missing or damaged records again.
Fresh reads replace the local JSON. There is no automatic expiration. Include the directory in
[backups](backup.md) to keep imported artwork available offline.

Images are requested with `default=false`, using ids to avoid the tighter ISBN cover limit of
100 requests every five minutes. Downloads are limited to 10 MiB. A 404 or a response without JPEG
markers writes no new file. Author photos must also decode before they replace an archived file.

## Import

The comparison uses file tags, even after an earlier import. It compares authors in order by
normalized name, years as numbers and descriptions without surrounding whitespace. It offers up to
five authors, the work's first publication year and synopsis. Choosing an edition affects the
edition link and preferred cover. Title, genre and other tags stay as scanned.

| File and provider | `replace` (default) | `fill` |
| --- | --- | --- |
| Equal or both empty | same | same |
| Only provider has data | added | added |
| Only file has data | kept | kept |
| Both have different data | replaced | kept |

Only added and replaced fields become overrides. Each import replaces the text overrides.
An offered cover with `use_cover: false` clears the cover override. A successfully imported cover
replaces it. Otherwise the existing image and its colors remain. Audio files and embedded tags stay untouched.

After an import or refresh, **Undo** removes fields that still belong to Open Library.
It preserves manual corrections. A managed cover can be removed only when its saved
hash still matches and the folder remains the selected cover destination. The server
keeps personal pictures intact. The same operation is available offline to administrators
with Audiobooks access through `DELETE /api/audiobooks/{id}/openlibrary/import`.
Send a JSON body containing the `revision` returned by the import. Each successful import
or refresh issues a new revision, even for the same selection. A superseded or already
undone revision returns HTTP 409 and leaves the book and its artwork unchanged.
Revisions remain private to the server and its client.

The [audiobook document](collection/README.md#audiobook-fields) carries work and edition
identifiers, bibliography, authors, narrators, chapter timings and an optional cover
reference. Book details expose the catalogued identifiers, publishers, languages, ISBNs
and genres under `publication`, even when the new server has never used Open Library.
The provider cache, account and original import preferences stay on the original server.

## Book API

Every route here requires an admin with Audiobooks access. The three POSTs
take JSON under `/api/audiobooks/{id}/openlibrary/`. The server validates the local book first.
The comparison and import use the same normalized fields and cover choice.

| POST | Body | Result |
| --- | --- | --- |
| `search` | Optional `q`, `title`, `author` and `page` | `query`, `page`, `total`, `results` (BookWorkSummary array) |
| `preview` | `work_id`, optional `edition_id`, `mode`, `editions_offset` | `work`, nullable `rating`, `editions` (total, offset, items), `mode`, `fields`, nullable `cover_id` |
| `import` | `work_id`, `use_cover` (boolean), optional `edition_id`, `mode`, `refresh` | Canonical `work_id`, work `title`, `authors` (names), `cover` (new image applied), `cover_failed` (requested image unavailable), `linked` (number of newly linked authors), `revision` (opaque import identifier) |

- Search strings are trimmed and limited to 200 characters each. A nonempty q takes precedence.
  Otherwise title and author are separate fields. With an empty body object the defaults are the
  book title and its first author, joined with a space in the displayed query. Pages start at 1
  and stop at 50, with ten results per page. Direct lookups return one or zero results. An ISBN
  or edition lookup preselects the edition through `edition_id`.
- Use uppercase ids (OL, digits, then W for a work or M for an edition). Edition pages start at
  offset 0 and advance by 50 up to 10000. An edition must reference the selected work.
  Each comparison row has `field`, `file`, `provider`, `result` and `outcome`. Values are nullable
  strings. Author names are joined with comma and space. Preview changes no library rows.
- The first cover of the selected edition takes precedence over the first work cover.
  `GET /api/openlibrary/covers/{id}?size=256` serves an immutable WebP for a positive cover id.
  The import also retrieves author photos. Unavailable images do not prevent importing text.
  On both import and refresh, `cover_failed` is true only if a requested cover was offered but
  could not be downloaded or decoded. When no cover is offered, both `cover` and `cover_failed`
  are false even if the saved preference requests a cover.
  `refresh: true` downloads the metadata again. The book import still reuses archived covers
  and author photos. Success publishes `library.changed` with
  `{"audiobooks":[id]}`. Read the local [book detail](library-api.md) for the current import.
- Typical uncached previews take 8–12 seconds at the default request rate. The API has a
  30-second deadline (504). A disabled provider returns 409 `openlibrary_disabled`, a provider
  failure 502 `openlibrary_unreachable`, invalid request data 422 `invalid_request` and a missing
  local book, selected record or image 404 `not_found`. Storage and client setup failures return 500.

## Authors

The following operations use the local author ID. Searching and linking require the Admin role,
Audiobooks access and an enabled Open Library service.

- `POST /api/audiobooks/authors/{id}/openlibrary/search` accepts `q` (up to 200 characters,
  defaulting to the display name) and `page` (1–50, default 1). The response contains
  `query`, `page`, `total` and up to ten `results` in provider order.
- `PUT /api/audiobooks/authors/{id}/openlibrary` takes `author_id` (for example `OL34184A`)
  and optional `refresh`. It replaces the link, saves the author, the first 50 works and their
  total, and returns the saved metadata plus `photo_failed`. A refresh requests fresh records
  and a fresh photo. The flag describes this request only and is absent from the metadata GET.
  Success publishes `library.changed` with `{"audiobook_authors":[id]}`.
- `GET /api/audiobooks/authors/{id}/metadata` needs only Audiobooks access. The saved
  record includes the provider ID, name, alternate names, biography, dates, links, external
  IDs, photo hash, works and fetch time. A book import alone does not fetch the bibliography.

Book imports link unlinked credits on the resulting book in the same transaction. The first
match among the imported authors wins. Comparisons use normalized names and alternate names,
ignoring case and differences in whitespace. A link leaves the local biography and uploaded
portrait intact. A downloaded photo can replace an earlier Open Library portrait.
When linking or refreshing, a 404 for the photo confirms that Open Library has none.
The app clears the previous Open Library portrait and returns `photo_failed: false`.
If the transfer or decoding fails, the new link and text still take effect, the previous portrait
stays visible and the response includes `photo_failed: true`. The app reports that it could
not update the photo. Link the author again to retry.

### In the web app

With Open Library enabled, admins with Audiobooks access can choose **Find author** on a card without
a photo, or **Search metadata** in the author menu or the empty biography. The search starts
with the tag name. Edit the query to narrow the results or try just the surname. Compare
names, dates, alternate names, work counts and top works. The search response contains no
portraits, so the app requests a photo only for the selected author.

Choose a result with the arrow keys and press Enter or **Use this author**. The portrait
and biography update on the page. A local biography takes precedence over imported text.
