# Images

The image service resizes the images of the library and keeps them in a cache on disk. The
code is in `crates/melodico-media/src/images.rs` and `crates/melodico-server/src/images.rs`. The cover of
each album is chosen by the scan: [scan.md](scan.md), "Covers".

## Endpoint

`GET /api/images/album/{id}?size=<size>&v=<hash>`, for a user with the Music library:

- `size` is the longest side in pixels: `64`, `128`, `256`, `512` or `1024`. Any other value gets 400.
  An image smaller than `size` keeps its size; proportions are kept.
- `v` is the hash of the cover (`albums.cover_hash`). With the current hash the response has
  `Cache-Control: private, max-age=31536000, immutable`: a new cover has a new hash, so a new URL.
  Private, because the images need a session: a shared cache, such as a proxy, must not keep them.
  Without it, or with an old one, the response has `no-cache`.
- The response is a WebP (`image/webp`) with `ETag: "<hash>-<size>"`. A request whose
  `If-None-Match` names it gets 304.
- 404 for an unknown album, an album without a cover, or a cover melodico cannot read: the web app shows
  a placeholder. On a cache miss the server also returns 404 if the file changed since the scan
  (its SHA-256 differs from `cover_hash`). Already cached sizes can still be served under the old
  hash. The next scan of the folder selects the cover again.

`GET /api/images/artist/{id}?size=<size>&v=<image>` serves the picture of an artist the same way:
`deezer/artists/<image_ref>.jpg` in the [Deezer archive](deezer.md#local-archive), whose SHA-256 is the
hash of the `ETag` and of the cache. `v` is the `image` of the artist in the
[library API](library-api.md#artists), its `image_ref`: the archive never changes a saved picture, so
with it the response is immutable and the browser asks again for none. 404 while the artist has none
(`image` null): the web app shows the initials of the name.

`GET /api/deezer/albums/{id}/cover?size=<size>` serves the cover of an album that a Deezer search found
([deezer.md](deezer.md#search)) the same way, for users with `edit_metadata`: `covers/<id>.jpg`
of the Deezer archive, downloaded once and then read from the disk, always immutable. 404 for an album
that no search read (the route never asks Deezer for an album) or that has no cover.
`GET /api/deezer/artists/{id}/picture?size=<size>` does the same for the picture of an artist that a
Deezer search found ("Cerca artista", [deezer.md](deezer.md#artist-pictures)): `artists/<id>.jpg`.
`GET /api/openlibrary/covers/{id}?size=<size>` retrieves an [Open Library](openlibrary.md) result cover
for users with Audiobooks and `edit_metadata`. It serves immutable WebP from the local archive,
downloading the original once. Missing covers return 404.

The same service serves JPEG images to the apps: the covers and the pictures of the artists of
`getCoverArt` ([subsonic.md](subsonic.md#covers)). The covers of playlists are served the same way by `GET /api/images/playlist/{id}?size=<size>&v=<hash>`
for a user who sees the playlist ([playlists.md](playlists.md#covers)). The owner and admins of
shared playlists can also request saved images under `/api/images/playlist/{id}/covers/{image}`.
Thumbnails use the same resizing and hash cache with `size=256`.

### Audiobook author portraits

`GET /api/audiobooks/authors/{id}/image?size=<size>&v=<image>` uses the sizes, WebP output
and ETags above. It requires the Audiobooks library. The current `image` hash makes the
response immutable. Without a portrait the server returns 404 and the app shows initials.

An [upload](library-api.md#audiobook-authors) becomes a centered 1024 × 1024 JPEG without
metadata in `audiobooks/authors/<sha256>.jpg` under the data directory. Identical images
share a file. Replacing or removing an upload deletes the old file after its last use.

The same route serves archived portraits from `openlibrary/photos/` by numeric ID or author
ID. The server verifies the file hash before resizing. Reading a portrait never contacts
Open Library, and removing one leaves the archive intact.

## Resizing

- Lanczos3 with `fast_image_resize`.
- WebP for the web app, lossless: the `image` crate has no lossy WebP encoder. It is in RGB, or in RGBA
  when the source can have transparency. JPEG (quality 85) for the apps.
- A source of more than 50 million pixels is refused before it is decoded: its size is read from its
  header. Decoding also has a 200,000,000-byte allocation limit. The size of a source file is at most 32 MiB.
- At most 4 images are decoded at once in the whole process, so many requests at once do not take
  much memory. A scan takes at most 3 of them, so a request never waits behind a scan alone.
- At most 4 images that the cache lacks are made at once, each from the load of its source to its file in
  the cache; the other requests wait without a source in memory. An image in the cache never waits. The
  hash of an artist picture or of an image of a Deezer search is computed before, in pieces of 64 KiB.

## Dominant color

The scan computes the dominant color of each cover it chooses (`crates/melodico-media/src/color.rs`)
and saves it in `albums.dominant_color` as `#rrggbb`:

- the cover is reduced to a 64×64 thumbnail;
- k-means with 5 clusters runs on its pixels, 8 rounds, from centers taken at quantiles of their
  luminance, so the same cover always gives the same color;
- the center of the largest cluster is the color.

For the "ambient" background behind light text, `ambient` (`crates/melodico-core/src/color.rs`) darkens
the color just enough that the text `#F2F2F5` over it has a contrast of at least 4.5:1 (WCAG AA); a
color dark enough stays as it is. The album API returns it next to the color, as `ambient_color`
(`#rrggbb`, null without a color), in the grid and on the album page; it is computed when read, so a
Deezer color gets it too. A Deezer cover gets its color from the import.

## Cache

- `cache/images/<hash>-<size>.<ext>` in `data_dir`. The hash names the source, so a changed cover
  gets new files; the old ones go with the eviction.
- Concurrent requests for the same hash, size and format share one render. The first request
  writes a hidden file and renames it. The others read the complete file without taking a
  render slot. Each waiting request checks the cache once when its turn arrives. If the
  previous request failed or the file was evicted, the next request can try its own source.
- The rename and byte count change together with respect to eviction, including when a file
  replaces an existing variant. Other variants can load, render and write their hidden files
  in parallel.
- Each read updates the modification time through the same open file. If another request
  evicts the image during the read, the update still applies to the file that was read.
  Past the ceiling (`images.cache_max_mib`, default 2 GiB, see
  [configuration.md](configuration.md#imagescache_max_mib)), the images used least recently
  go until the cache is at 90% of it.
- The cache can be deleted at any time: the images are made again.
- `melodico_cache_bytes{cache="images"}` gives its size ([metrics.md](metrics.md)). The radio logos
  in `cache/images/radio/` are apart and do not count.
