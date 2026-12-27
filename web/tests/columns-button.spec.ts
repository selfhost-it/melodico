import type { Locator, Page } from '@playwright/test';
import { compare, fakeDeezer, fakeMatch, fakePreview, found } from './deezer-fake';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';

// "Scegli le colonne" in the header of the track tables, against the test server (tests/server.sh). "Due rive"
// has no cover: its images answer 404, and the browser reports it.
test.use({
  locale: 'it-IT',
  viewport: { width: 1440, height: 1000 },
  expectedErrors: [/status of 404/]
});

/** The button is a circle of 44 px; it and its cell, which draws no box, stay between the sides of `table`. */
async function expectCircleInside(page: Page, table: Locator) {
  const button = page.getByRole('button', { name: 'Scegli le colonne' });
  await expect(button).toHaveCSS('border-radius', '50%');
  const { width, height } = (await button.boundingBox())!;
  expect({ width, height }).toEqual({ width: 44, height: 44 });
  const cell = button.locator('..');
  await expect(cell).toHaveCSS('border-top-width', '0px');
  const around = (await table.boundingBox())!;
  for (const part of [button, cell]) {
    const box = (await part.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(around.x);
    expect(box.x + box.width).toBeLessThanOrEqual(around.x + around.width);
  }
}

// The style of the Deezer panel is on every page: its menus of tracks must not change the table behind it.
test('the column button of an album is a circle inside the table, after the Deezer panel too', async ({
  page
}) => {
  await fakeDeezer(page, found);
  await fakePreview(page);
  await fakeMatch(page);
  await signIn(page);
  await page.goto(`/albums/${await albumId(page, 'Due rive')}`);
  const table = page.getByRole('region', { name: 'Brani' }).locator('.table');
  await expectCircleInside(page, table);
  await checkA11y(page);

  const panel = await compare(page);
  await panel.getByRole('button', { name: 'Continua: abbina i brani' }).click();
  await expect(panel.getByRole('combobox').first()).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(panel).toBeHidden();
  await expectCircleInside(page, table);
});

test('the column button of the Tracks page is a circle inside the table', async ({ page }) => {
  await signIn(page);
  await page.goto('/tracks');
  await expectCircleInside(page, page.getByRole('table', { name: 'Brani' }));
  await checkA11y(page);
});
