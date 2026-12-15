import type { Page } from '@playwright/test';
import { devURL } from './dev';
import { expect, test } from './fixtures';
import { longTasks } from './scroll';

// The long tasks of a scroll through the virtual grid with 10,000 synthetic albums and the table
// with 100,000 rows. Project "perf" of playwright.config.ts runs this file alone, on Chromium (long tasks
// are a Chromium API), after the three browsers: with another test running beside it, a busy
// CI machine stretched tasks past 50 ms in almost every run.
test.use({ baseURL: devURL });

async function open(page: Page): Promise<void> {
  await page.goto('/dev/virtual');
  await expect(page.getByRole('heading', { level: 1, name: 'Virtual lists' })).toBeVisible();
}

test.beforeEach(({ page }) => open(page));

test('scrolling the grid and the table does not block the main thread', async ({ page }) => {
  // The durations of the long tasks of one scroll through both lists.
  const scroll = () => longTasks(page);
  // The budget is no long task over 50 ms. On a busy CI machine the load of other
  // jobs alone can stretch a task past 50 ms, so the scroll gets three
  // attempts and one without long tasks passes. Each attempt scrolls a freshly loaded page, as a
  // user does, so work done only on the first scroll counts in all three: scrolling that blocks
  // the main thread has long tasks in all three.
  const attempts: number[][] = [];
  for (let i = 0; i < 3 && attempts.at(-1)?.length !== 0; i++) {
    if (i > 0) await open(page);
    attempts.push(await scroll());
  }
  expect(attempts.at(-1), `long tasks of each attempt: ${JSON.stringify(attempts)}`).toEqual([]);
});
