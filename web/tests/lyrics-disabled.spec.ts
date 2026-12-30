import type { Page } from '@playwright/test';
import { listener, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { emit, trackEvents } from './track-events';

const panel = (page: Page) => page.getByRole('region', { name: 'Player', exact: true });
const tab = (page: Page) => panel(page).getByRole('tab', { name: 'Lyrics' });
const endpoint = /\/api\/tracks\/\d+\/lyrics(\?.*)?$/;

test('listeners see how to get missing lyrics without an admin link', async ({
  page,
  browserName
}) => {
  const [, blu] = await listener(page, 'lyrics-off', browserName, 'listener');
  await saveQueue(page, [blu]);
  const calls: string[] = [];
  page.on('request', (req) => {
    if (endpoint.test(req.url())) calls.push(req.method());
  });
  await page.goto('/albums');
  await page.getByRole('button', { name: 'Open the player: Blu' }).click();
  await tab(page).click();
  const full = panel(page);
  await expect(full.getByText('Online lyrics search is off')).toBeVisible();
  await expect(full.getByText(/Ask an administrator to enable LRCLIB/)).toBeVisible();
  await expect(full.getByRole('link', { name: 'Lyrics settings' })).toHaveCount(0);
  await expect(full.getByRole('button', { name: 'Search LRCLIB' })).toHaveCount(0);
  await checkA11y(page);
  expect(calls).toEqual(['GET']);
});

test.describe('compact panel', () => {
  test.use({ locale: 'it-IT', viewport: { width: 390, height: 844 }, reducedMotion: 'reduce' });

  test('admins can reach the LRCLIB control while the settings load', async ({
    page,
    browserName
  }) => {
    const [, blu] = await listener(page, 'lyrics-admin', browserName, 'admin');
    await saveQueue(page, [blu]);
    const settings = Promise.withResolvers<void>();
    const connections = Promise.withResolvers<void>();
    await page.route('**/api/admin/settings', async (route) => {
      await settings.promise;
      await route.continue();
    });
    await page.route('**/api/admin/connections', async (route) => {
      await connections.promise;
      await route.continue();
    });
    await page.goto('/albums');
    const open = page.getByRole('button', { name: 'Apri il player: Blu' });
    await open.click();
    const full = panel(page);
    await full.getByRole('tab', { name: 'Testo' }).click();
    await expect(full.getByText('Ricerca online disattivata')).toBeVisible();
    await expect(full.getByText(/Imposta LRCLIB.*Durante l’ascolto.*Su richiesta/)).toBeVisible();
    const link = full.getByRole('link', { name: 'Impostazioni dei testi' });
    await expect(link).toBeVisible();
    await page.setViewportSize({ width: 320, height: 480 });
    await expect(link).toBeInViewport({ ratio: 1 });
    await checkA11y(page);
    const section = page.getByRole('region', { name: 'Testi delle canzoni' });
    const mode = section.getByRole('combobox', { name: 'LRCLIB Disattivato' });
    try {
      await link.press('Enter');
      await expect(page).toHaveURL(/\/settings\/services#lyrics$/);
      await expect(full).toBeHidden();
      await page.addStyleTag({ content: '* { overflow-anchor: none !important; }' });
      settings.resolve();
      await expect(mode).toBeInViewport();
      await page.keyboard.press('Tab');
      await expect(mode).toBeFocused();
    } finally {
      settings.resolve();
      connections.resolve();
    }
    await expect(page.getByRole('heading', { name: 'Authentik' })).toBeVisible();
    await expect(mode).toBeInViewport();
    await expect(mode).toBeFocused();
    await checkA11y(page);

    // The same link also works while already on the settings page.
    await page.evaluate(() => window.scrollTo(0, 0));
    await open.click();
    await link.click();
    await expect(full).toBeHidden();
    await expect(mode).toBeInViewport();
  });
});

test.describe('settings change after a failed lookup', () => {
  test.use({ expectedErrors: [/status of 503/] });

  test('an earlier error does not hide the current mode', async ({ page, browserName }) => {
    const [, blu] = await listener(page, 'lyrics-changed', browserName, 'admin');
    await saveQueue(page, [blu]);
    await trackEvents(page);
    let enabled = true;
    await page.route(endpoint, async (route) => {
      if (route.request().method() === 'POST') return route.fulfill({ status: 503 });
      if (!enabled) return route.continue();
      const response = await route.fetch();
      const data = await response.json();
      await route.fulfill({ response, json: { ...data, mode: 'on_demand', can_fetch: true } });
    });
    await page.goto('/albums');
    await page.getByRole('button', { name: 'Open the player: Blu' }).click();
    await tab(page).click();
    const full = panel(page);
    await full.getByRole('button', { name: 'Search LRCLIB' }).click();
    await expect(full.getByText('LRCLIB is not responding')).toBeVisible();
    enabled = false;
    await emit(page, { name: 'settings.changed', data: { sections: ['lyrics'] } });
    await expect(full.getByText('Online lyrics search is off')).toBeVisible();
    await expect(full.getByRole('link', { name: 'Lyrics settings' })).toBeVisible();
    await checkA11y(page);
  });
});
