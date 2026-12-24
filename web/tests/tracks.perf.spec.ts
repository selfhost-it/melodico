import { newUser } from './accounts';
import { expect, test } from './fixtures';
import { longTasks } from './scroll';
import { PAGE, TOTAL, trackPages } from './track-pages';

// The long tasks of a scroll through the Tracks page with 100,000 tracks. The test server
// has the small edge library, so GET /api/tracks answers with tracks in the shape of perf100k (formats in
// its proportions, 874 artists, 8,000 albums of 12 or 13 tracks, years 1960–2025), 500 a page with a
// cursor as the server gives them: the page loads the next one as the user scrolls.
// Project "perf" of playwright.config.ts runs it on Chromium, after the three browsers and one test at a
// time, as virtual.perf.spec.ts.

test('scrolling 100,000 tracks does not block the main thread', async ({ page }) => {
  // Up to three scrolls through 200 pages.
  test.setTimeout(240_000);
  await newUser(page, 'tracks-scroll');
  const pages = trackPages();
  const requested = new Set<number>();
  await page.route(
    (url) => url.pathname === '/api/tracks' || url.pathname === '/api/tracks/count',
    (route) => {
      const { pathname, searchParams: query } = new URL(route.request().url());
      if (pathname === '/api/tracks/count') {
        return route.fulfill({ json: { total: TOTAL } });
      }
      const cursor = Number(query.get('cursor')) || 0;
      requested.add(cursor);
      return route.fulfill({ body: pages[cursor], contentType: 'application/json' });
    }
  );
  // The albums of the mock have no cover on the server.
  await page.route('**/api/images/**', (route) => route.fulfill({ status: 204 }));
  const open = async () => {
    await page.goto('/tracks');
    const table = page.getByRole('table', { name: 'Tracks' });
    await expect(table).toHaveAttribute('aria-rowcount', String(PAGE + 1));
    await expect(table.getByRole('row').nth(1)).toContainText('Brano');
  };
  // The budget is no long task over 50 ms, with three attempts on a busy CI machine.
  const attempts: number[][] = [];
  for (let i = 0; i < 3 && attempts.at(-1)?.length !== 0; i++) {
    requested.clear();
    await open();
    attempts.push(await longTasks(page, TOTAL));
    expect(requested.size).toBe(TOTAL / PAGE);
  }
  expect(attempts.at(-1), `long tasks of each attempt: ${JSON.stringify(attempts)}`).toEqual([]);
});
