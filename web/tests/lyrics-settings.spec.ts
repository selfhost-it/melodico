import type { Page } from '@playwright/test';
import { checkA11y, expect, signIn, test } from './fixtures';

// Keep the shared server offline. Other browser tests can be playing music at the same time.
test.beforeEach(async ({ page }) => {
  await signIn(page);
});

async function captureChanges(page: Page) {
  const saved: unknown[] = [];
  await page.route('**/api/admin/settings', async (route) => {
    if (route.request().method() !== 'PUT') return route.fallback();
    const change = route.request().postDataJSON();
    saved.push(change);
    const current = await (await page.request.get('/api/admin/settings')).json();
    if (change.lyrics) current.lyrics = change.lyrics;
    Object.assign(current.storage.music, change.storage?.music);
    await route.fulfill({ json: current });
  });
  return saved;
}

test('AI and services shows the saved lyrics destination and links to configuration', async ({
  page
}) => {
  const saved = await captureChanges(page);
  await page.goto('/settings/services');
  const panel = page.getByRole('region', { name: 'Song lyrics' });
  await expect(panel.getByText(/title, artist, album and track duration/)).toBeVisible();
  await expect(panel.getByRole('combobox')).toHaveCount(1);
  await expect(panel.getByText('Database', { exact: true })).toBeVisible();
  await checkA11y(page);
  await panel.getByRole('link', { name: 'Change in Configuration' }).press('Enter');
  await expect(page).toHaveURL('/settings/configuration#storage');
  await expect(page.locator('#storage')).toBeFocused();
  expect(saved).toEqual([]);
});

test('changing lookup alone leaves the destination out of the request', async ({ page }) => {
  const saved = await captureChanges(page);
  await page.goto('/settings/services');
  const panel = page.getByRole('region', { name: 'Song lyrics' });
  await panel.getByRole('combobox', { name: 'LRCLIB Off' }).click();
  await page.getByRole('option', { name: 'On request' }).click();
  await panel.getByRole('button', { name: 'Save settings' }).click();
  await expect(page.getByText('Settings saved.')).toBeVisible();
  expect(saved).toEqual([{ lyrics: { mode: 'on_demand' } }]);
});

test.describe('Italian lyrics settings on a phone', () => {
  test.use({
    locale: 'it-IT',
    viewport: { width: 390, height: 844 },
    expectedErrors: [/status of 422/]
  });

  test('a legacy lyrics folder stays read-only and a failed save restores the lookup mode', async ({
    page
  }) => {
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
    await expect(panel.getByText(/\/srv\/lyrics/)).toHaveCount(0);
    await expect(panel.getByText(/lyrics_dir/)).toHaveCount(0);
    await checkA11y(page);
    await panel.getByRole('button', { name: 'Salva impostazioni' }).click();
    await expect(page.getByText('Alcuni valori non sono validi.')).toBeVisible();
    await expect(panel.getByRole('combobox', { name: 'LRCLIB Disattivato' })).toBeVisible();
    await expect(panel.getByText('Database', { exact: true })).toBeVisible();
    await panel.getByRole('link', { name: 'Cambia in Configurazione' }).click();
    const music = page.getByRole('region', { name: 'Musica', exact: true });
    await expect(music.getByText(/lyrics_dir/)).toContainText('Scansiona ora');
    await music.getByRole('combobox', { name: 'Testi · Musica Database' }).press('Enter');
    await expect(page.getByRole('option')).toHaveText(['Database', 'Cartella della musica']);
    await page.keyboard.press('Escape');
    await checkA11y(page);
  });
});
