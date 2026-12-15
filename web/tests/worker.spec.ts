import type { Page } from '@playwright/test';
import { checkA11y, expect, homeHeading, signIn, test } from './fixtures';

// The service worker and the toast of a new deploy.
test.use({ locale: 'it-IT' });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

/**
 * Answers /api/server/info as a server with an https public_url, until `plain`. In the page, not with a
 * route: WebKit does not route the requests of a page that the service worker controls.
 */
async function secure(page: Page) {
  await page.addInitScript(() => {
    const fetch = window.fetch;
    window.fetch = (input, init) => {
      const url = new URL(input instanceof Request ? input.url : String(input), location.href);
      if (url.pathname !== '/api/server/info' || sessionStorage.getItem('plain')) {
        return fetch(input, init);
      }
      const info = { secure_context: true, oidc: null, transcoding: true, public_url: null };
      return Promise.resolve(Response.json(info));
    };
  });
}

/** From the next load on, /api/server/info answers as the server does: plain HTTP. */
async function plain(page: Page) {
  await page.evaluate(() => sessionStorage.setItem('plain', '1'));
}

/**
 * Waits for the fonts of the page: Firefox reports a font load that a navigation cuts short through
 * the worker as an error.
 */
async function fontsLoaded(page: Page) {
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
}

/**
 * Resolves the function that waits for the icons Firefox loads again after each navigation of the page,
 * same-document ones too (the start of SvelteKit), some 100 to 900 ms later. A reload or a navigation that
 * cuts them while the worker answers them makes Firefox log "A ServiceWorker intercepted the request and
 * encountered an unexpected error". The other browsers load no icon from the page.
 */
function iconsTracker(page: Page): () => Promise<void> {
  if (page.context().browser()?.browserType().name() !== 'firefox') return async () => {};
  const icon = (url: string) => /\/(favicon\.svg|apple-touch-icon\.png)$/.test(url);
  // Icon requests in flight; `due`: the page navigated after the last one began.
  let inFlight = 0;
  let due = false;
  page.on('framenavigated', (frame) => {
    if (frame === page.mainFrame()) due = true;
  });
  page.on('request', (request) => {
    if (!icon(request.url())) return;
    inFlight += 1;
    due = false;
  });
  const done = (request: { url(): string }) => {
    if (icon(request.url())) inFlight -= 1;
  };
  page.on('requestfinished', done);
  page.on('requestfailed', done);
  return () => expect.poll(() => !due && inFlight === 0).toBe(true);
}

/**
 * Opens the home page and waits until the service worker controls it. The first load comes without COOP
 * in WebKit, as in every test (fixtures.ts). The reload and the pages after it keep COOP (`keepCoop`): a
 * page that a route answers is not one the worker controls. From a page without COOP to one with it WebKit
 * moves to a new process, so this reload stays exposed to WebKit bug 325840, once per test; the
 * navigations after it, COOP to COOP on one origin, need no new process.
 */
async function controlled(page: Page, keepCoop: () => Promise<void>) {
  const iconsLoaded = iconsTracker(page);
  await page.goto('/');
  await page.evaluate(() => navigator.serviceWorker.ready.then(() => undefined));
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
  await fontsLoaded(page);
  await iconsLoaded();
  await keepCoop();
  await page.reload();
  await expect.poll(() => page.evaluate(() => !!navigator.serviceWorker.controller)).toBe(true);
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
  await fontsLoaded(page);
  await iconsLoaded();
}

/** The paths of every request in the caches of the page's origin. */
function cached(page: Page): Promise<string[]> {
  return page.evaluate(async () => {
    const paths: string[] = [];
    for (const name of await caches.keys()) {
      for (const request of await (await caches.open(name)).keys()) {
        paths.push(new URL(request.url).pathname);
      }
    }
    return paths;
  });
}

test('the worker caches the shell, and no answer of the API nor audio', async ({
  page,
  keepCoop
}) => {
  await secure(page);
  await controlled(page, keepCoop);
  // Under the worker: another page, a search, a track played as audio.
  await page.goto('/albums');
  await expect(page.getByRole('heading', { level: 1, name: 'Album' })).toBeVisible();
  const status = await page.evaluate(async () => {
    const found = await (await fetch('/api/search?q=neon')).json();
    const audio = await fetch(`/api/tracks/${found.tracks[0].id}/stream`);
    await audio.arrayBuffer();
    return audio.status;
  });
  expect(status).toBe(200);
  const paths = await cached(page);
  expect(paths.some((p) => p.startsWith('/_app/immutable/'))).toBe(true);
  expect(paths.filter((p) => /^\/(api|rest)(\/|$)/.test(p))).toEqual([]);
});

test('plain HTTP removes the worker and its cache', async ({ page, keepCoop }) => {
  await secure(page);
  await controlled(page, keepCoop);
  await plain(page);
  await page.reload();
  await expect
    .poll(() =>
      page.evaluate(async () => (await navigator.serviceWorker.getRegistrations()).length)
    )
    .toBe(0);
  await expect.poll(() => page.evaluate(() => caches.keys())).toEqual([]);
});

test('a new deploy shows the toast, and "Aggiorna" loads it', async ({ page }) => {
  await page.clock.install();
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
  // The next build has another version (kit.version): SvelteKit polls it every 5 minutes.
  await page.route('**/_app/version.json', (route) => route.fulfill({ json: { version: 'next' } }));
  await page.clock.runFor(5 * 60_000 + 1_000);
  await expect(page.getByText('Nuova versione disponibile')).toBeVisible();
  await checkA11y(page);
  await page.evaluate(() => Object.assign(window, { before: true }));
  await page.getByRole('button', { name: 'Aggiorna' }).click();
  await expect.poll(() => page.evaluate(() => 'before' in window)).toBe(false);
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
});
