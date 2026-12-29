# Installable app

The web app installs as an app (a PWA) from the browser, only over HTTPS. It never works
offline: the music stays on the server.

## Secure context

The app counts as secure when the server has an `https://` `public_url` (`secure_context` of
`GET /api/server/info`) and the browser sees a secure
context. Only then the shell links the manifest and registers the service worker
(`web/src/lib/pwa/pwa.ts`). Over plain HTTP the page has no manifest, a worker registered before is
removed with its cache, and the banner "Connessione non protetta" says why the app cannot be installed.

## Manifest and icons

`web/static/manifest.webmanifest`: name "melodico", `start_url` `/`, `display: standalone`, background
and theme `#0B0B0F`. The icons in `web/static/` come from `assets/icon/melodico-icona-lime.svg`, a
dark "m" on a lime tile, so it reads on light and dark surfaces:

| File | Use |
| --- | --- |
| `favicon.svg` | Tab icon, and the scalable icon of the manifest |
| `icon-192.png`, `icon-512.png` | Icons of the manifest, rounded tile |
| `icon-maskable-512.png` | Maskable icon: full square, the mark within the safe circle (radius 40%) |
| `apple-touch-icon.png` | iOS and iPadOS home screen, 180×180 |

`tools/icons` draws them again after the icon changes (it takes `resvg` from the pinned nixpkgs).

## Service worker

`web/src/service-worker.ts` caches only the shell; `web/src/lib/pwa/strategy.ts` decides each request:

- the files of the build (`/_app/immutable/`, hashed) and of `web/static/` (`immutable` and `assets` of
  `$app/manifest`): from the cache `shell-<version>`,
  filled when the worker installs;
- a page of the app (`index.html`): from the network first, from the cache only when the network fails;
- everything else, `/api`, `/rest` and `/healthz` above all: the browser fetches it as if there were no
  worker. The worker never caches API responses, streams or library artwork. Static icons and other
  files shipped with the shell are available from its cache.

SvelteKit registers no worker by itself (`serviceWorker.register: false` in `web/vite.config.ts`).

## Updates

A new deploy shows the toast "Nuova versione disponibile · Aggiorna": SvelteKit polls
`/_app/version.json` every 5 minutes, and a new service worker asks at once. The new worker takes over as
soon as it installs and drops the caches of older versions. "Aggiorna" reloads the page; without it the
next navigation loads the new version.
