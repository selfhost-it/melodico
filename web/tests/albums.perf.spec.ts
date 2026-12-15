import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { expect, test } from './fixtures';
import { longTasks } from './scroll';

// The long tasks of a scroll through the Albums page with 8,000 albums. Project
// "perf" of playwright.config.ts runs this file alone, on Chromium (long tasks are a Chromium API),
// after the three browsers.
test.use({ locale: 'it-IT' });

type Album = { id: number; title: string; cover_hash?: string | null };

const grid = (page: Page) => page.getByRole('list', { name: 'Album' });

/** The 512 px cover that the server makes of the first album of the test library with a cover. */
async function realCover(page: Page) {
  const { items } = (await (await page.request.get('/api/albums?limit=500')).json()) as {
    items: Album[];
  };
  const album = items.find((a) => a.cover_hash)!;
  const answer = await page.request.get(
    `/api/images/album/${album.id}?size=512&v=${album.cover_hash}`
  );
  expect(answer.ok()).toBe(true);
  return { body: await answer.body(), contentType: answer.headers()['content-type'] };
}

test('scrolling 8,000 albums with covers does not block the main thread', async ({ page }) => {
  // Each album has a cover of its own address, so the browser loads and decodes each one: the
  // 512 px image that the server makes of a real cover of the test library.
  let cover: ReturnType<typeof realCover> | undefined;
  let covers = 0;
  await page.route('**/api/images/album/**', async (route) => {
    cover ??= realCover(page);
    covers++;
    await route.fulfill(await cover);
  });
  // 8,000 albums of the server, in pages of 500 as it sends them.
  await page.route('**/api/albums?*', async (route) => {
    const cursor = Number(new URL(route.request().url()).searchParams.get('cursor') ?? 0);
    const items = Array.from({ length: 500 }, (_, i) => {
      const n = cursor + i;
      return {
        id: n + 1,
        title: `${String.fromCharCode(65 + Math.floor(n / 308))}lbum ${n}`,
        artist: `Artista ${n % 400}`,
        year: 1960 + (n % 60),
        track_count: 10,
        duration_ms: 2_400_000,
        plays: 0,
        favorite: false,
        cover_hash: `c${n}`
      };
    });
    const next = cursor + 500 < 8000 ? String(cursor + 500) : null;
    await route.fulfill({ json: { items, next, total: 8000 } });
  });
  await newUser(page, 'albums-perf');
  await page.goto('/albums?sort=title');
  await expect(grid(page).getByRole('listitem').first()).toHaveAttribute('aria-setsize', '8000');
  const attempts: number[][] = [];
  for (let i = 0; i < 3 && attempts.at(-1)?.length !== 0; i++) {
    if (i > 0) await page.reload();
    await expect(grid(page).getByRole('listitem').first()).toHaveAttribute('aria-setsize', '8000');
    attempts.push(await longTasks(page));
  }
  // As in virtual.perf.spec.ts: one of three attempts without a task over 50 ms, against the load of
  // other jobs on the same host.
  expect(attempts.at(-1), `long tasks of each attempt: ${JSON.stringify(attempts)}`).toEqual([]);
  expect(covers).toBeGreaterThan(20);
});
