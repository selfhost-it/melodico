import type { Page } from '@playwright/test';
import { newUser, saveQueue } from './accounts';
import { checkA11y, expect, withinToastLife } from './fixtures';
import { trackId } from './library';
import { test } from './music-player';
import { countingProxy, type CountingProxy } from './proxy';

// The player without the network, with a busy server and with a missing file. The app is behind a proxy
// of its own (proxy.ts), which the test cuts off.
test.use({
  locale: 'it-IT',
  // The requests that fail on purpose, in the words of each browser.
  expectedErrors: [
    /^Failed to load resource: |establish a connection to the server at \S+\/api\/events/
  ]
});

// Most tests spend up to 40 seconds without the network: a busy machine needs more than the usual limit.
test.beforeEach(() => test.slow());

const origin = { 'sec-fetch-site': 'same-origin' };
const panel = (page: Page) => page.getByRole('region', { name: 'Player' });
const button = (page: Page, name: string) => panel(page).getByRole('button', { name, exact: true });
const position = async (page: Page) =>
  Number(
    await panel(page).getByRole('slider', { name: 'Avanzamento' }).getAttribute('aria-valuenow')
  );
/** The track in the player and what it says of it. */
const shows = async (page: Page, title: string, state: string, timeout?: number) => {
  await expect(panel(page).locator('.title')).toHaveText(title, { timeout });
  await expect(panel(page).locator('.status')).toHaveText(state, { timeout });
};
/**
 * Until a track ends, or the part of it that arrived. In WebKit, which does not say that a stream is cut, the
 * player waits 10 seconds more.
 */
const LONG = 30_000;
const unplayable = (page: Page) => page.getByText('Brano non riproducibile');

/** A new user with the queue `titles`; resolves the ids. */
async function queue(page: Page, titles: string[], gapless = true): Promise<number[]> {
  await newUser(page, 'network');
  const prefs = await page.request.put('/api/me/prefs', { data: { gapless }, headers: origin });
  expect(prefs.status()).toBe(200);
  const ids = await Promise.all(titles.map((title) => trackId(page, title)));
  await saveQueue(page, ids);
  return ids;
}

/** Opens the player of the app at `url`: the queue is there, paused. */
async function open(page: Page, url: string, title: string) {
  await page.goto(url + '/albums');
  await page.getByRole('button', { name: 'Apri il player: ' + title }).click();
  await shows(page, title, 'In pausa');
}

/** Turns the network of `page` off or on: the browser says so to the page too. */
async function network(page: Page, proxy: CountingProxy, on: boolean) {
  proxy.network(on);
  await page.context().setOffline(!on);
}

/** Runs `act` with a proxy, which ends after the page: an app left open would log more errors. */
async function behind(page: Page, proxy: CountingProxy, act: () => Promise<void>) {
  try {
    await act();
  } finally {
    await page.close();
    await proxy.close();
  }
}

/** Some seconds of Lungo, which lasts 60. */
const PART = 150_000;

test('a track waits for the network for more than 30 s and plays on from the same point', async ({
  page,
  baseURL
}) => {
  await queue(page, ['Lungo', 'Blu']);
  const proxy = await countingProxy(baseURL!, PART);
  await behind(page, proxy, async () => {
    await open(page, proxy.url, 'Lungo');
    await button(page, 'Riproduci').click();
    await shows(page, 'Lungo', 'In riproduzione');
    await expect.poll(() => position(page)).toBeGreaterThan(1);
    await network(page, proxy, false);
    const back = Date.now() + 35_000;
    await shows(page, 'Lungo', 'Caricamento', LONG);
    const at = await position(page);
    await expect(button(page, 'Pausa')).toBeVisible();
    await checkA11y(page);
    await page.waitForTimeout(Math.max(0, back - Date.now()));
    await shows(page, 'Lungo', 'Caricamento');
    expect(await position(page)).toBe(at);

    await network(page, proxy, true);
    await shows(page, 'Lungo', 'In riproduzione');
    expect(await position(page)).toBeGreaterThan(at - 1);
    expect(await position(page)).toBeLessThan(at + 5);
    await expect.poll(() => position(page)).toBeGreaterThan(at + 1);
    await expect(unplayable(page)).toHaveCount(0, withinToastLife);
    await checkA11y(page);
  });
});

for (const [name, gapless] of [
  ['normal', false],
  ['gapless', true]
] as const) {
  test(`the next track waits for the network at a ${name} transition`, async ({
    page,
    baseURL
  }) => {
    const [, next] = await queue(page, ['Prima', 'Seconda', 'Lungo'], gapless);
    // Prima arrives whole, of Seconda only the start.
    const url = `/tracks/${next}/stream?`;
    const proxy = await countingProxy(baseURL!, 10_000, url);
    await behind(page, proxy, async () => {
      await open(page, proxy.url, 'Prima');
      await button(page, 'Riproduci').click();
      await expect.poll(() => proxy.log.some((hit) => hit.url.includes(url))).toBe(true);
      await network(page, proxy, false);
      await shows(page, 'Seconda', 'Caricamento', LONG);
      await checkA11y(page);
      await page.waitForTimeout(5000);
      await shows(page, 'Seconda', 'Caricamento');
      expect(await position(page)).toBe(0);

      await network(page, proxy, true);
      await shows(page, 'Seconda', 'In riproduzione', LONG);
      await expect.poll(() => position(page)).toBeGreaterThan(0.5);
      await expect(unplayable(page)).toHaveCount(0, withinToastLife);
      await checkA11y(page);
    });
  });
}

test('a paused track stays paused without the network, and once it is back', async ({
  page,
  baseURL
}) => {
  await queue(page, ['Lungo', 'Blu']);
  const proxy = await countingProxy(baseURL!, PART);
  await behind(page, proxy, async () => {
    await open(page, proxy.url, 'Lungo');
    await button(page, 'Riproduci').click();
    await expect.poll(() => position(page)).toBeGreaterThan(1);
    await button(page, 'Pausa').click();
    await shows(page, 'Lungo', 'In pausa');
    const at = await position(page);
    await network(page, proxy, false);
    await page.waitForTimeout(35_000);
    await shows(page, 'Lungo', 'In pausa');
    await checkA11y(page);
    await network(page, proxy, true);
    await page.waitForTimeout(3000);
    await shows(page, 'Lungo', 'In pausa');
    expect(await position(page)).toBe(at);
    await expect(unplayable(page)).toHaveCount(0, withinToastLife);

    await button(page, 'Riproduci').click();
    await shows(page, 'Lungo', 'In riproduzione');
    expect(await position(page)).toBeGreaterThanOrEqual(at);
    expect(await position(page)).toBeLessThan(at + 5);
  });
});

test('a track waits for a free transcode slot', async ({ page }) => {
  const [first] = await queue(page, ['Prima', 'Lungo']);
  let busy = true;
  let asked = 0;
  await page.route(`**/api/tracks/${first}/stream?*`, async (route) => {
    if (!busy || route.request().method() === 'HEAD') return route.continue();
    asked++;
    await route.fulfill({
      status: 503,
      headers: { 'Retry-After': '1' },
      json: { error: { code: 'transcode_busy', message: 'busy' } }
    });
  });
  await open(page, '', 'Prima');
  await button(page, 'Riproduci').click();
  await expect.poll(() => asked).toBeGreaterThan(3);
  await shows(page, 'Prima', 'Caricamento');
  await checkA11y(page);
  busy = false;
  await shows(page, 'Prima', 'In riproduzione');
  await expect(unplayable(page)).toHaveCount(0, withinToastLife);
});

test('a missing file gives way to the next track, with a message', async ({ page }) => {
  const [first] = await queue(page, ['Prima', 'Lungo']);
  await page.route(`**/api/tracks/${first}/stream?*`, (route) =>
    route.fulfill({ status: 404, json: { error: { code: 'not_found', message: 'missing' } } })
  );
  await open(page, '', 'Prima');
  await button(page, 'Riproduci').click();
  await expect(unplayable(page)).toBeVisible();
  await shows(page, 'Lungo', 'In riproduzione');
  await checkA11y(page);
});

test('a track that plays again before its sound comes offers Pause', async ({ page }) => {
  await queue(page, ['Lungo']);
  const gate = Promise.withResolvers<void>();
  await page.route('**/api/tracks/*/stream?*', async (route) => {
    await gate.promise;
    await route.continue();
  });
  await open(page, '', 'Lungo');
  await button(page, 'Riproduci').click();
  await button(page, 'Pausa').click();
  await shows(page, 'Lungo', 'In pausa');
  await button(page, 'Riproduci').click();
  await shows(page, 'Lungo', 'Caricamento');
  await checkA11y(page);
  await button(page, 'Pausa').click();
  await shows(page, 'Lungo', 'In pausa');
  gate.resolve();
  await page.waitForTimeout(1000);
  await shows(page, 'Lungo', 'In pausa');
  await button(page, 'Riproduci').click();
  await shows(page, 'Lungo', 'In riproduzione');
});
