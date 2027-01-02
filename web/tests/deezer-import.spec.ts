import type { Page } from '@playwright/test';
import { albumMenu, pickEntry } from './deezer-fake';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';

// Step 4 of "Metadati da Deezer" and "Annulla importazione Deezer",
// by keyboard only, as the admin of the test server (tests/server.sh), against a fake Deezer
// (tests/deezer-fake.ts). "Due rive" has no cover: its images answer 404, and the browser reports it.
test.use({ locale: 'it-IT', expectedErrors: [/status of 404/] });

/** The page of "Due rive", which the server shows as imported from the Deezer album 1. */
async function importedAlbum(page: Page): Promise<number> {
  await signIn(page);
  const id = await albumId(page, 'Due rive');
  await page.route(`**/api/albums/${id}`, async (route) => {
    const response = await route.fetch();
    const json = (await response.json()) as Record<string, unknown>;
    await route.fulfill({ response, json: { ...json, deezer_id: 1 } });
  });
  await page.goto(`/albums/${id}`);
  return id;
}

test('"Annulla importazione Deezer" asks first, then the album shows its files again', async ({
  page
}) => {
  const id = await importedAlbum(page);
  const restored: string[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith(`/api/albums/${id}/deezer/restore`)) restored.push(request.method());
  });
  const more = await albumMenu(page);
  await pickEntry(page, 'Annulla importazione Deezer');
  const dialog = page.getByRole('dialog', { name: "Annullare l'importazione da Deezer?" });
  await expect(dialog).toContainText('I file musicali non cambiano.');
  await checkA11y(page);
  // "Annulla" leaves the album as it is, and the focus goes back to the menu button.
  await dialog.getByRole('button', { name: 'Annulla', exact: true }).focus();
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  await expect(more).toBeFocused();
  expect(restored).toEqual([]);

  await albumMenu(page);
  await pickEntry(page, 'Annulla importazione Deezer');
  const confirm = dialog.getByRole('button', { name: 'Annulla importazione', exact: true });
  await expect(confirm).toBeEnabled();
  await confirm.focus();
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  await expect(page.getByText('Importazione da Deezer annullata')).toBeVisible();
  expect(restored).toEqual(['POST']);
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('the actions take at most two rows and the menu opens inside the screen', async ({
    page
  }) => {
    await importedAlbum(page);
    const actions = page.locator('.hero .actions');
    await expect(actions.getByRole('button', { name: 'Riproduci', exact: true })).toBeVisible();
    const rows = await actions.evaluate(
      (row) =>
        new Set(
          [...row.children].map((el) => {
            const box = el.getBoundingClientRect();
            return Math.round(box.top + box.height / 2);
          })
        ).size
    );
    expect(rows).toBeLessThanOrEqual(2);
    await albumMenu(page);
    const menu = page.getByRole('menu');
    await expect(menu.getByRole('menuitem', { name: 'Annulla importazione Deezer' })).toBeVisible();
    const box = (await menu.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(390);
    await checkA11y(page);
  });
});
