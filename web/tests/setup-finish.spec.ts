import type { Page } from '@playwright/test';
import { checkA11y, expect, test } from './fixtures';
import { create, creates, english, fillAdmin, toAdmin, waiting } from './setup-steps';

// The look of the last step of the setup, as in the design: the check in its circle over the title,
// the recap in rows, the first scan on one line with its count.
test.use({ locale: 'it-IT' });

const folders = {
  music_dir: {
    path: '/srv/media/una-cartella-con-un-nome-molto-lungo/musica/collezione',
    state: 'readable'
  },
  audiobooks_dir: { path: '/srv/media/audiolibri', state: 'readable' }
} as const;

/** A server waiting for its admin, then with a scan running. */
async function scanning(page: Page) {
  await waiting(page, folders);
  await creates(page);
  await page.route('**/api/library/scan', (route) =>
    route.fulfill({
      json: {
        running: {
          id: 9,
          partial: false,
          state: 'running',
          percent: 40,
          counters: { files: 1200, files_done: 480, albums_added: 5 }
        }
      }
    })
  );
}

/** Step 4 with a scan running. */
async function finish(page: Page) {
  await scanning(page);
  await toAdmin(page);
  await fillAdmin(page);
  await create(page);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Tutto pronto');
  await page.evaluate(() => document.fonts.ready);
}

const circle = (page: Page) => page.locator('.finish > .done');
const middle = (box: { x: number; width: number }) => box.x + box.width / 2;

test('the check, the title and the scan on a desktop', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 1080 });
  await finish(page);
  const title = page.getByRole('heading', { level: 1 });
  await expect(title).toBeFocused();
  await expect(title).toHaveCSS('outline-style', 'none');
  await expect(title).toHaveCSS('font-size', '64px');

  const round = (await circle(page).boundingBox())!;
  const heading = (await title.boundingBox())!;
  expect([round.width, round.height]).toEqual([64, 64]);
  expect(round.y + round.height).toBeLessThan(heading.y);
  expect(Math.abs(middle(round) - middle(heading))).toBeLessThan(1);
  await expect(circle(page)).toHaveCSS('background-color', 'rgb(198, 244, 50)');
  await expect(circle(page)).toHaveAttribute('aria-hidden', 'true');

  // The title of the scan and its count: the same line, at the two ends.
  const scan = (await page.getByText('Scansione della libreria in corso').boundingBox())!;
  const count = (await page.getByText('480 di 1.200 file').boundingBox())!;
  expect(Math.abs(scan.y - count.y)).toBeLessThan(2);
  expect(count.x).toBeGreaterThan(scan.x + scan.width);
  await checkA11y(page);
});

test('in English', async ({ page }) => {
  await scanning(page);
  await page.goto('/setup');
  await english(page);
  await page.getByLabel('Setup code').fill('ABCD-EFGH');
  await page.getByRole('button', { name: 'Start' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByLabel('Username').fill('giulia');
  await page.getByLabel('Password', { exact: true }).fill('notte-di-vinile');
  await page.getByLabel('Repeat the password').fill('notte-di-vinile');
  await page.getByRole('button', { name: 'Create the account' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('All set');
  await expect(page.getByText('Scanning the library')).toBeVisible();
  await expect(page.getByText('480 of 1,200 files')).toBeVisible();
  await checkA11y(page);
});

test('fits a phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await finish(page);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  const title = (await page.getByRole('heading', { level: 1 }).boundingBox())!;
  expect(title.x).toBeGreaterThanOrEqual(0);
  expect(title.x + title.width).toBeLessThanOrEqual(390);
  expect(Math.abs(middle((await circle(page).boundingBox())!) - 195)).toBeLessThan(1);
  await checkA11y(page);
});
