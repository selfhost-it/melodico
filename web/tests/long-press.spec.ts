import type { Locator } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';

// On touch a long press opens the menu of a right click. Bits UI opens it on a touch held
// for 700 ms, without a contextmenu event: the lists pick their row or album on the pointerdown. An
// album without a cover answers 404 to the head of its menu, and the browser reports it.
test.use({ expectedErrors: [/status of 404/] });

/** Holds a touch on the middle of `target`: the pointerdown of a finger, as a phone sends it. */
async function longPress(target: Locator) {
  const box = (await target.boundingBox())!;
  const at = { clientX: box.x + box.width / 2, clientY: box.y + box.height / 2 };
  await target.dispatchEvent('pointerdown', { pointerType: 'touch', isPrimary: true, ...at });
}

test('a long press on a row of Tracks opens its menu', async ({ page, browserName }) => {
  await newUser(page, `long-press-tracks-${browserName}`);
  await page.goto('/tracks');
  const row = page.locator('.tracks [data-index="0"]');
  await expect(row).toBeVisible();
  await longPress(row.getByRole('cell').nth(2));
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem', { name: 'Play next' })).toBeVisible();
  await expect(menu.getByRole('menuitem', { name: 'Add to queue' })).toBeVisible();
  await checkA11y(page);
});

test('a long press on an album opens its menu', async ({ page, browserName }) => {
  await newUser(page, `long-press-albums-${browserName}`);
  await page.goto('/albums');
  // On the cover, which is a link too: the press opens the menu and stays on the page.
  const album = page.locator('[data-album] a[aria-hidden="true"]').first();
  await expect(album).toBeVisible();
  await longPress(album);
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem', { name: 'Add to queue' })).toBeVisible();
  await expect(page).toHaveURL(/\/albums$/);
  await checkA11y(page);
});
