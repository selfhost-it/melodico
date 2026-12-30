import type { Page } from '@playwright/test';
import { listener, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';

const panel = (page: Page) => page.getByRole('region', { name: 'Player', exact: true });
const open = (page: Page) => page.getByRole('button', { name: 'Open the player: Lungo' }).click();
const tab = (page: Page) => panel(page).getByRole('tab', { name: 'Lyrics' });
const endpoint = /\/api\/tracks\/\d+\/lyrics(\?.*)?$/;

const empty = {
  source: null,
  status: 'missing',
  lines: [],
  mode: 'off',
  synced: false,
  can_fetch: false
};
const timed = {
  ...empty,
  status: 'found',
  source: 'album',
  lines: Array.from({ length: 30 }, (_, i) => ({ start: i * 2000, value: 'Line ' + i })),
  synced: true
};

test('a local file reaches the player without an online import', async ({ page, browserName }) => {
  const ids = await listener(page, 'lyrics-file', browserName, 'listener');
  await saveQueue(page, ids);
  const calls: string[] = [];
  page.on('request', (req) => {
    if (endpoint.test(req.url())) calls.push(req.method());
  });
  await page.goto('/albums');
  await open(page);
  await tab(page).click();
  const full = panel(page);
  await expect(full.getByText('From the file next to the track')).toBeVisible();
  await expect(full.getByText(/Online lyrics search is off/)).toHaveCount(0);
  const second = full.getByRole('button', { name: 'Second marker' });
  await second.click();
  await expect(second).toHaveAttribute('aria-current', 'true');
  expect(calls).toEqual(['GET']);
});

for (const [status, message] of [
  ['instrumental', 'Instrumental track'],
  ['missing', 'LRCLIB has no lyrics for this track']
]) {
  test(
    'a cached ' + status + ' result takes precedence over disabled lookups',
    async ({ page, browserName }) => {
      const ids = await listener(page, 'lyrics-cached', browserName);
      await saveQueue(page, ids);
      await page.route(endpoint, (route) =>
        route.fulfill({ json: { ...empty, source: 'lrclib', status } })
      );
      await page.goto('/albums');
      await open(page);
      await tab(page).click();
      await expect(panel(page).getByText(message)).toBeVisible();
      await expect(panel(page).getByText(/Online lyrics search is off/)).toHaveCount(0);
      await checkA11y(page);
    }
  );
}

test('a real play triggers automatic import once even with the music panel closed', async ({
  page,
  browserName
}) => {
  const ids = await listener(page, 'lyrics-auto', browserName, 'listener');
  await saveQueue(page, ids);
  await page.route('**/api/server/info', async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    json.features.lyrics_auto = true;
    await route.fulfill({ response, json });
  });
  const calls: string[] = [];
  const release = Promise.withResolvers<void>();
  await page.route(endpoint, async (route) => {
    const req = route.request();
    const url = new URL(req.url());
    calls.push(req.method() + ' ' + url.pathname + url.search);
    await release.promise;
    await route.fulfill({ json: { ...timed, source: 'lrclib', mode: 'automatic' } });
  });
  const top = page.getByRole('banner');
  const play = top.getByRole('button', { name: 'Play', exact: true });
  const pause = top.getByRole('button', { name: 'Pause', exact: true });
  const expected = 'POST /api/tracks/' + ids[0] + '/lyrics?trigger=play';
  try {
    await page.goto('/albums');
    await expect(play).toBeVisible();
    expect(calls).toEqual([]);
    await play.click();
    await expect.poll(() => calls).toEqual([expected]);
    await pause.click();
    await play.click();
    await expect(pause).toBeVisible();
    await pause.click();
  } finally {
    release.resolve();
  }
  await open(page);
  await tab(page).click();
  await expect(panel(page).getByText('Line 0', { exact: true })).toBeVisible();
  expect(calls.filter((call) => call.startsWith('POST'))).toEqual([expected]);
  await checkA11y(page);
});

test('keyboard focus follows playback only inside timed lines', async ({ page, browserName }) => {
  const ids = await listener(page, 'lyrics-focus', browserName);
  await saveQueue(page, ids);
  await page.route(endpoint, (route) => route.fulfill({ json: timed }));
  await page.goto('/albums');
  await open(page);
  await tab(page).click();
  const full = panel(page);
  await full.getByRole('button', { name: 'Play', exact: true }).click();
  const active = full.locator('button[aria-current="true"]');
  await active.focus();
  const first = await active.innerText();
  await expect(active).not.toHaveText(first);
  await expect(active).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(active).not.toBeFocused();
  const next = await active.innerText();
  await expect(active).not.toHaveText(next);
  await expect(active).not.toBeFocused();
});

test('tabs, timing, manual reading and seeking while paused', async ({ page, browserName }) => {
  const ids = await listener(page, 'lyrics-sync', browserName);
  await saveQueue(page, ids);
  const lines = timed.lines.map((line, i) =>
    i === 1 ? { ...line, value: '', start: 2071 } : { ...line, start: line.start + 70 }
  );
  const calls: string[] = [];
  await page.route(endpoint, async (route) => {
    calls.push(route.request().method());
    await route.fulfill({ json: { ...timed, lines } });
  });
  await page.goto('/albums');
  await open(page);
  const full = panel(page);
  const queue = full.getByRole('tab', { name: 'Up next' });
  const progress = full.getByRole('slider', { name: 'Progress' });
  const current = full.locator('button[aria-current="true"]');
  const back = full.getByRole('button', { name: 'Back to current line' });
  await expect(queue).toHaveAttribute('aria-selected', 'true');
  expect(calls).toEqual([]);
  await queue.press('ArrowRight');
  await expect(tab(page)).toHaveAttribute('aria-selected', 'true');
  const first = full.getByRole('button', { name: 'Line 0', exact: true });
  await expect(first).toBeVisible();
  await expect(current).toHaveCount(0);
  await tab(page).press('Tab');
  await expect(first).toBeFocused();
  await first.press('ArrowDown');
  const rest = full.getByRole('button', { name: 'Instrumental break' });
  await expect(rest).toBeFocused();
  await expect(back).toBeVisible();
  await rest.press('Space');
  await expect(rest).toHaveAttribute('aria-current', 'true');
  await expect(back).toHaveCount(0);
  await expect(full.getByRole('button', { name: 'Play', exact: true })).toBeVisible();
  await rest.press('End');
  const end = full.getByRole('button', { name: 'Line 29' });
  await expect(end).toBeFocused();
  await expect(rest).toHaveAttribute('aria-current', 'true');
  await end.press('Enter');
  await expect(current).toHaveText('Line 29');
  await end.press('Home');
  await expect(first).toBeFocused();
  await back.click();
  await expect(back).toHaveCount(0);
  await expect(end).toBeFocused();
  await end.press('ArrowUp');
  await expect(back).toBeVisible();
  await progress.press('Home');
  await expect(current).toHaveCount(0);
  await expect(back).toHaveCount(0);
  await tab(page).press('ArrowLeft');
  await expect(queue).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('t');
  await expect(tab(page)).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('t');
  await expect(full).toHaveCount(0);
  await open(page);
  await expect(tab(page)).toHaveAttribute('aria-selected', 'true');
  expect(calls).toEqual(['GET']);
  await checkA11y(page);
});

test('an unreadable local file retries offline', async ({ page, browserName }) => {
  const ids = await listener(page, 'lyrics-retry', browserName);
  await saveQueue(page, ids);
  const calls: string[] = [];
  await page.route(endpoint, async (route) => {
    calls.push(route.request().method());
    const json = calls.length === 1 ? { ...empty, status: 'unavailable' } : timed;
    await route.fulfill({ json });
  });
  await page.goto('/albums');
  await open(page);
  await tab(page).click();
  await expect(panel(page).getByText('Could not load lyrics')).toBeVisible();
  await expect(panel(page).getByText(/Online lyrics search is off/)).toHaveCount(0);
  await panel(page).getByRole('button', { name: 'Try again' }).click();
  await expect(panel(page).getByText('Line 0', { exact: true })).toBeVisible();
  expect(calls).toEqual(['GET', 'GET']);
});

test('manual import only on request, retry and negative cache', async ({ page, browserName }) => {
  const ids = await listener(page, 'lyrics-demand', browserName);
  await saveQueue(page, ids);
  const missing = { ...empty, mode: 'on_demand', can_fetch: true };
  const calls: string[] = [];
  await page.route(endpoint, async (route) => {
    calls.push(route.request().method());
    const json =
      calls.length === 1
        ? missing
        : calls.length === 2
          ? { ...missing, status: 'unavailable' }
          : { ...empty, mode: 'on_demand', source: 'lrclib' };
    await route.fulfill({ json });
  });
  await page.goto('/albums');
  await expect(page.getByRole('button', { name: 'Open the player: Lungo' })).toBeVisible();
  await page.keyboard.press('t');
  const search = panel(page).getByRole('button', { name: 'Search LRCLIB' });
  await expect(search).toBeVisible();
  expect(calls).toEqual(['GET']);
  await search.click();
  await expect(panel(page).getByText('LRCLIB is not responding')).toBeVisible();
  await expect(panel(page).getByText(/Online lyrics search is off/)).toHaveCount(0);
  await panel(page).getByRole('button', { name: 'Try again' }).click();
  await expect(panel(page).getByText('LRCLIB has no lyrics for this track')).toBeVisible();
  await expect(panel(page).getByText(/Online lyrics search is off/)).toHaveCount(0);
  await expect(search).toHaveCount(0);
  expect(calls).toEqual(['GET', 'POST', 'POST']);
  await checkA11y(page);
});

test.describe('compact panel', () => {
  test.use({ locale: 'it-IT', viewport: { width: 390, height: 844 }, reducedMotion: 'reduce' });

  test('plain lyrics stay readable and remember the scroll position for this track', async ({
    page,
    browserName
  }) => {
    const ids = await listener(page, 'lyrics-plain', browserName);
    await saveQueue(page, ids);
    await page.route(endpoint, async (route) => {
      const lines = Array.from({ length: 50 }, (_, i) => ({
        start: null,
        value: i === 2 ? '' : 'Riga ' + i
      }));
      await route.fulfill({ json: { ...empty, status: 'found', lines, source: 'embedded' } });
    });
    await page.goto('/albums');
    const opener = page.getByRole('button', { name: 'Apri il player: Lungo' });
    await expect(opener).toBeVisible();
    await page.keyboard.press('t');
    const full = panel(page);
    const plain = full.getByRole('group', { name: 'Testo senza tempi' });
    await expect(plain).toBeVisible();
    await expect(plain.getByRole('button')).toHaveCount(0);
    await expect(plain.getByText('Dai tag del brano')).toHaveCount(1);
    await expect(full.getByRole('slider', { name: 'Volume' })).toHaveCount(0);
    await plain.evaluate(
      (el) =>
        new Promise<void>((resolve) => {
          el.addEventListener('scroll', () => resolve(), { once: true });
          el.scrollTop = 240;
        })
    );
    const position = () => plain.evaluate((el) => el.scrollTop);
    await expect.poll(position).toBe(240);
    await page.keyboard.press('Escape');
    await expect(full).toHaveCount(0);
    await opener.click();
    await expect.poll(position).toBe(240);
    await page.setViewportSize({ width: 320, height: 480 });
    await expect.poll(() => full.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
    await checkA11y(page);
  });
});
