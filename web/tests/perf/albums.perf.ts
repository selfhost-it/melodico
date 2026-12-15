import { expect, test, type Page } from '@playwright/test';
import { longTasks } from '../scroll';

// Playwright runs this file in Node; the web app's types have no Node.
declare const process: { env: Record<string, string | undefined> };

// The Albums page on perf100k: 8,000 albums.

const heapMiB = (page: Page) =>
  page.evaluate(() => {
    const memory = (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory;
    return memory ? Math.round(memory.usedJSHeapSize / 1048576) : null;
  });

test('the Albums page with 8,000 albums', async ({ page }) => {
  const answer = await page.request.post('/api/auth/login', {
    data: { username: process.env.PERF_USER, password: process.env.PERF_PASSWORD },
    headers: { 'sec-fetch-site': 'same-origin' }
  });
  expect(answer.status()).toBe(200);
  const grid = page.getByRole('list', { name: 'Album' }).getByRole('listitem').first();
  for (const sort of ['added', 'title', 'plays']) {
    const start = Date.now();
    await page.goto(`/albums?sort=${sort}`);
    await expect(grid).toBeVisible({ timeout: 60_000 });
    const firstCards = Date.now() - start;
    await expect(grid).toHaveAttribute('aria-setsize', '8000', { timeout: 120_000 });
    const allAlbums = Date.now() - start;
    const tasks = await longTasks(page);
    const measures = {
      sort,
      firstCards,
      allAlbums,
      longTasks: tasks,
      heapMiB: await heapMiB(page)
    };
    console.log(JSON.stringify(measures));
  }
});
