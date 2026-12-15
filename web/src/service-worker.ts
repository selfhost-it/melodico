/// <reference no-default-lib="true"/>
/// <reference lib="esnext" />
/// <reference lib="webworker" />
import { version } from '$app/env';
import { assets, immutable } from '$app/manifest';
import { self as sw } from '$app/service-worker';
import { strategy } from './lib/pwa/strategy';

// The service worker of the installed app (docs/pwa.md): it caches only the shell, the files of
// this build, and loads index.html from the network first. No API, no audio, no offline library.
const CACHE = `shell-${version}`;
/** The files of the build and of web/static, as paths from the root. */
const SHELL = [...immutable, ...assets].map(({ path }) => new URL(path, sw.location.href).pathname);
const shell = new Set(SHELL);
/** The key of index.html in the cache: every page of the app is that file. */
const INDEX = '/';

sw.addEventListener('install', (event) => {
  // A new deploy takes over at once: index.html comes from the network, so its files match.
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(SHELL))
      .then(() => sw.skipWaiting())
  );
});

sw.addEventListener('activate', (event) => {
  event.waitUntil(
    (async () => {
      for (const key of await caches.keys()) if (key !== CACHE) await caches.delete(key);
      await sw.clients.claim();
    })()
  );
});

sw.addEventListener('fetch', (event) => {
  const how = strategy(event.request, sw.location.origin, shell);
  if (how === 'shell') event.respondWith(fromShell(event.request));
  else if (how === 'page') event.respondWith(page(event.request));
});

// caches.match, not caches.open: over plain HTTP the page deletes the cache while this worker still answers
// its requests, and caches.open would make the cache again.
async function fromShell(request: Request): Promise<Response> {
  return (await caches.match(request, { cacheName: CACHE })) ?? fetch(request);
}

async function page(request: Request): Promise<Response> {
  try {
    const answer = await fetch(request);
    if (answer.ok && answer.headers.get('content-type')?.startsWith('text/html')) {
      await (await caches.open(CACHE)).put(INDEX, answer.clone());
    }
    return answer;
  } catch (error) {
    const cached = await caches.match(INDEX, { cacheName: CACHE });
    if (cached) return cached;
    throw error;
  }
}
