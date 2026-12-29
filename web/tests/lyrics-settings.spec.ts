import { checkA11y, expect, signIn, test } from './fixtures';

// Keep the shared server offline. Other browser tests can be playing music at the same time.
test.beforeEach(async ({ page }) => {
  await signIn(page);
});

test('lyrics stay local until the admin saves both choices', async ({ page }) => {
  const saved: unknown[] = [];
  await page.route('**/api/admin/settings', async (route) => {
    if (route.request().method() !== 'PUT') return route.fallback();
    const change = route.request().postDataJSON();
    saved.push(change);
    const current = await (await page.request.get('/api/admin/settings')).json();
    await route.fulfill({ json: { ...current, ...change } });
  });
  await page.goto('/settings/services');
  const panel = page.getByRole('region', { name: 'Song lyrics' });
  await expect(panel.getByText(/title, artist, album and track duration/)).toBeVisible();
  await expect(panel.getByText(/lyrics_dir/)).toBeVisible();
  await panel.getByRole('combobox', { name: 'LRCLIB Off' }).press('Enter');
  await page.getByRole('option', { name: 'On request' }).click();
  await panel.getByRole('combobox', { name: 'Save to Data folder' }).click();
  await expect(page.getByRole('option')).toHaveText(['Data folder', 'Album folder']);
  await page.getByRole('option', { name: 'Album folder' }).click();
  await expect(panel.getByText(/Existing files are never replaced/)).toBeVisible();
  expect(saved).toEqual([]);
  await panel.getByRole('button', { name: 'Save settings' }).click();
  await expect(page.getByText('Settings saved.')).toBeVisible();
  expect(saved).toEqual([{ lyrics: { mode: 'on_demand', storage: 'album' } }]);
  await checkA11y(page);
});

test.describe('Italian lyrics settings on a phone', () => {
  test.use({
    locale: 'it-IT',
    viewport: { width: 390, height: 844 },
    expectedErrors: [/status of 422/]
  });

  test('a rejected external destination restores both settings', async ({ page }) => {
    await page.route('**/api/server/info', async (route) => {
      const response = await route.fetch();
      const json = await response.json();
      json.admin.lyrics_dir = '/srv/lyrics';
      await route.fulfill({ response, json });
    });
    await page.route('**/api/admin/settings', (route) => {
      if (route.request().method() !== 'PUT') return route.fallback();
      return route.fulfill({
        status: 422,
        json: { error: { code: 'invalid_request', message: 'invalid' } }
      });
    });
    await page.goto('/settings/services');
    const panel = page.getByRole('region', { name: 'Testi delle canzoni' });
    await panel.getByRole('combobox', { name: 'LRCLIB Disattivato' }).click();
    await page.getByRole('option', { name: 'Durante l’ascolto' }).click();
    await panel.getByRole('combobox', { name: 'Salva in Cartella dati' }).click();
    await page.getByRole('option', { name: 'Cartella esterna' }).click();
    await expect(panel.getByText(/\/srv\/lyrics/)).toBeVisible();
    await expect(panel.getByText(/lyrics_dir/)).toHaveCount(0);
    await checkA11y(page);
    await panel.getByRole('button', { name: 'Salva impostazioni' }).click();
    await expect(page.getByText('Alcuni valori non sono validi.')).toBeVisible();
    await expect(panel.getByRole('combobox', { name: 'LRCLIB Disattivato' })).toBeVisible();
    await expect(panel.getByRole('combobox', { name: 'Salva in Cartella dati' })).toBeVisible();
  });
});
