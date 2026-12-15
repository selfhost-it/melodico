import type { Page } from '@playwright/test';
import { checkA11y, expect, signIn, test } from './fixtures';
import { albumId } from './library';

// Step 4 of "Metadati da Deezer" and "Ripristina dai file",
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

test('"Ripristina dai file" asks first, then the album shows its files again', async ({ page }) => {
  const id = await importedAlbum(page);
  const restored: string[] = [];
  page.on('request', (request) => {
    if (request.url().endsWith(`/api/albums/${id}/deezer/restore`)) restored.push(request.method());
  });
  const open = page.getByRole('button', { name: 'Ripristina dai file' });
  await open.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Ripristinare i dati dei file?' });
  await expect(dialog).toContainText('I file musicali non cambiano.');
  await checkA11y(page);
  // "Annulla" leaves the album as it is.
  await dialog.getByRole('button', { name: 'Annulla' }).focus();
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  expect(restored).toEqual([]);

  await open.focus();
  await page.keyboard.press('Enter');
  await dialog.getByRole('button', { name: 'Ripristina', exact: true }).focus();
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  await expect(page.getByText('Dati dei file ripristinati')).toBeVisible();
  expect(restored).toEqual(['POST']);
});
