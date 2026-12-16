import type { Page } from '@playwright/test';
import { checkA11y, expect, homeHeading, signIn, test } from './fixtures';

// The search palette: ⌘K from anywhere, the combobox pattern of ARIA 1.2, the keyboard.
// An album of the synthetic library without a cover answers 404, and the browser reports it.
test.use({ locale: 'it-IT', expectedErrors: [/status of 404/] });

test.beforeEach(async ({ page }) => {
  await signIn(page);
});

const box = (page: Page) => page.getByRole('combobox', { name: 'Cerca nella libreria' });
/** Opens the home page once the app has started, so that it hears the keys. */
async function home(page: Page) {
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
}

const results = (page: Page) => page.getByRole('listbox', { name: 'Risultati della ricerca' });

test('⌘K or Ctrl+K opens the palette from any page, and Escape closes it', async ({ page }) => {
  await page.goto('/albums');
  await expect(page.getByRole('heading', { level: 1, name: 'Album' })).toBeVisible();
  await page.keyboard.press('ControlOrMeta+k');
  await expect(box(page)).toBeFocused();
  await expect(box(page)).toHaveAttribute('aria-expanded', 'false');
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(box(page)).toHaveCount(0);
  await page.getByRole('button', { name: 'Cerca album, artisti, brani' }).click();
  await expect(box(page)).toBeFocused();
});

test('the results come by kind, and the keyboard picks one', async ({ page }) => {
  await home(page);
  await page.keyboard.press('ControlOrMeta+k');
  await box(page).fill('neon');
  const albums = results(page).getByRole('group', { name: 'Album' }).getByRole('option');
  await expect(albums.first()).toContainText('Neon Tide');
  await expect(
    results(page)
      .getByRole('group', { name: 'Brani' })
      .getByRole('option', { name: /Neon Tide/ })
  ).toBeVisible();
  const options = results(page).getByRole('option');
  await expect(options.first()).toHaveAttribute('aria-selected', 'true');
  await expect(box(page)).toHaveAttribute('aria-expanded', 'true');
  await expect(box(page)).toHaveAttribute('aria-controls', 'palette-list');
  await expect(box(page)).toHaveAttribute(
    'aria-activedescendant',
    (await options.first().getAttribute('id'))!
  );
  await checkA11y(page);
  await page.keyboard.press('ArrowDown');
  await expect(options.nth(1)).toHaveAttribute('aria-selected', 'true');
  await expect(box(page)).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await expect(options.last()).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/albums\/\d+$/);
  await expect(box(page)).toHaveCount(0);
});

test('an artist shows its picture in a square, or the gradient without one', async ({ page }) => {
  const artists = [
    { id: 900, name: 'Picture Artist', album_count: 1, image: '7' },
    { id: 901, name: 'Plain Artist', album_count: 1, image: null }
  ];
  await page.route(/\/api\/search\?/, (route) =>
    route.fulfill({ json: { albums: [], artists, tracks: [], playlists: [] } })
  );
  // A 1×1 PNG stands for the picture of the Deezer archive.
  const png = Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
    'base64'
  );
  await page.route('**/api/images/artist/900?*', (route) =>
    route.fulfill({ contentType: 'image/png', body: png })
  );
  await home(page);
  await page.keyboard.press('ControlOrMeta+k');
  await box(page).fill('artist');
  const options = results(page).getByRole('group', { name: 'Artisti' }).getByRole('option');
  await expect(options.first().locator('img')).toHaveAttribute(
    'src',
    '/api/images/artist/900?size=64&v=7'
  );
  await expect(options.nth(1).locator('img')).toHaveCount(0);
  await expect(options.first().locator('.cover .cover')).not.toHaveCSS('border-radius', '50%');
  await checkA11y(page);
});

test('Enter never opens a result of an earlier search', async ({ page }) => {
  await home(page);
  await page.keyboard.press('ControlOrMeta+k');
  await box(page).fill('marea');
  await expect(results(page).getByRole('option', { name: /Marea/ }).first()).toBeVisible();
  // The next search answers only when the test says so: until then the results of "marea" stay on screen.
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  await page.route(/\/api\/search\?/, async (route) => {
    await held;
    await route.continue();
  });
  await box(page).fill('neon');
  await expect(results(page).getByRole('option', { name: /Marea/ }).first()).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(box(page)).toBeVisible();
  await expect(page).toHaveURL(/\/$/);
  answer();
  const albums = results(page).getByRole('group', { name: 'Album' }).getByRole('option');
  await expect(albums.first()).toContainText('Neon Tide');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/albums\/\d+$/);
  await page.keyboard.press('ControlOrMeta+k');
  const recent = results(page).getByRole('group', { name: 'Ricerche recenti' });
  await expect(recent.getByRole('option')).toHaveText(['neon']);
});

test('Shift+Enter plays the result: the queue holds its tracks', async ({ page, browserName }) => {
  // The queue is not saved for real, so the admin of the other tests keeps an empty one; the audio is
  // muted where CI machines have no audio device (player.spec.ts).
  const saved: { track_ids: number[] }[] = [];
  await page.route('**/api/me/queue', async (route) => {
    if (route.request().method() === 'GET') return route.continue();
    saved.push(route.request().postDataJSON() as { track_ids: number[] });
    await route.fulfill({ status: 204 });
  });
  // The app player tells the server what it plays, here without changing it either.
  const reported: { state: string }[] = [];
  await page.route('**/api/me/now-playing', async (route) => {
    reported.push(route.request().postDataJSON() as { state: string });
    await route.fulfill({ status: 204 });
  });
  await page.addInitScript((muted) => {
    const Original = window.Audio;
    window.Audio = function (src?: string) {
      const audio = new Original(src);
      audio.muted = muted;
      return audio;
    } as unknown as typeof Audio;
  }, browserName === 'firefox');
  await home(page);
  await page.keyboard.press('ControlOrMeta+k');
  await box(page).fill('neon');
  const albums = results(page).getByRole('group', { name: 'Album' }).getByRole('option');
  await expect(albums.first()).toContainText('Neon Tide');
  await page.keyboard.press('Shift+Enter');
  await expect(box(page)).toHaveCount(0);
  await expect(page).toHaveURL(/\/$/);
  await expect.poll(() => saved.length, { timeout: 10_000 }).toBeGreaterThan(0);
  expect(saved.at(-1)!.track_ids.length).toBeGreaterThan(0);
  await expect.poll(() => reported.map((r) => r.state), { timeout: 10_000 }).toContain('playing');
  await checkA11y(page);
});

test('nothing found says so', async ({ page }) => {
  await home(page);
  await page.keyboard.press('ControlOrMeta+k');
  await box(page).fill('zzzqqq');
  await expect(page.getByText('Nessun risultato')).toBeVisible();
  await expect(results(page)).toHaveCount(0);
});

test('recent searches stay in this browser', async ({ page }) => {
  await home(page);
  await page.keyboard.press('ControlOrMeta+k');
  await box(page).fill('marea');
  await expect(results(page).getByRole('option', { name: /Marea/ }).first()).toBeVisible();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/albums\/\d+$/);
  await page.keyboard.press('ControlOrMeta+k');
  const recent = results(page).getByRole('group', { name: 'Ricerche recenti' });
  await expect(recent.getByRole('option')).toHaveText(['marea']);
  await checkA11y(page);
  await page.keyboard.press('Enter');
  await expect(box(page)).toHaveValue('marea');
  const stored = await page.evaluate(() => Object.keys(localStorage));
  expect(stored.filter((k) => k.startsWith('melodico.search.recent.'))).toHaveLength(1);
});

// A time measurement: the tag @perf runs it alone, with one worker.
test('a result shows within 300 ms of the key', { tag: '@perf' }, async ({ page }) => {
  await home(page);
  await page.keyboard.press('ControlOrMeta+k');
  await expect(box(page)).toBeFocused();
  const times: number[] = [];
  for (const [query, title] of [
    ['neon', 'Neon Tide'],
    ['marea', 'Marea'],
    ['due ri', 'Due rive']
  ]) {
    await box(page).fill('');
    await expect(results(page)).toHaveCount(0);
    // From the input event to the option on screen, measured in the page.
    const ms = await page.evaluate(
      ([query, title]) =>
        new Promise<number>((done) => {
          const input = document.querySelector<HTMLInputElement>('[role="combobox"]')!;
          const start = performance.now();
          const observer = new MutationObserver(() => {
            const options = [...document.querySelectorAll('[role="option"]')];
            if (options.some((o) => o.textContent?.includes(title))) {
              observer.disconnect();
              done(performance.now() - start);
            }
          });
          observer.observe(document.body, { childList: true, subtree: true, characterData: true });
          input.value = query;
          input.dispatchEvent(new Event('input', { bubbles: true }));
        }),
      [query, title]
    );
    times.push(ms);
  }
  // The best of three counts, against the load of a busy CI machine (as in virtual.perf.spec.ts).
  expect(Math.min(...times), times.join(', ')).toBeLessThan(300);
});
