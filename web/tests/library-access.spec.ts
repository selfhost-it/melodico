import { checkA11y, expect, signIn, test } from './fixtures';
import type { Report } from '../src/lib/settings/storage/access.svelte';
import { newUser } from './accounts';

const url = '/settings/configuration';
const access = '**/api/admin/library/access';

test('loading settings only reads permissions and checking one root leaves the other alone', async ({
  page
}) => {
  await signIn(page);
  const calls: string[] = [];
  page.on('request', (req) => {
    if (req.url().includes('/api/admin/library/access'))
      calls.push(req.method() + ' ' + new URL(req.url()).pathname);
  });
  const initial = page.waitForResponse(access);
  await page.goto('/settings');
  const reports: Report[] = await (await initial).json();
  await page.getByRole('tab', { name: 'Configuration' }).click();
  const storage = page.getByRole('region', { name: 'Data storage' });
  const music = storage.getByRole('region', { name: 'Music' });
  const books = storage.getByRole('region', { name: 'Audiobooks' });
  await expect(music.getByText('Preliminary check')).toBeVisible();
  const bookTime = reports.find((item) => item.preliminary.root === 'audiobooks')?.last_probe
    ?.checked_at;
  expect(calls).toEqual(['GET /api/admin/library/access']);
  const response = page.waitForResponse(access + '/music');
  await music.getByRole('button', { name: 'Check again · Music' }).press('Enter');
  const check = await response;
  expect(check.request().postDataJSON()).toEqual({ action: 'recheck' });
  const probe = (await check.json()).last_probe;
  await expect(music.locator('time')).toHaveAttribute(
    'datetime',
    new Date(probe.checked_at * 1000).toISOString()
  );
  if (bookTime)
    await expect(books.locator('time')).toHaveAttribute(
      'datetime',
      new Date(bookTime * 1000).toISOString()
    );
  else await expect(books.locator('time')).toHaveCount(0);
  expect(calls).toEqual(['GET /api/admin/library/access', 'POST /api/admin/library/access/music']);
  await checkA11y(page);
});

test('listeners cannot read settings or issue a write test', async ({ page }) => {
  await newUser(page, 'access', 'listener');
  const calls: string[] = [];
  page.on('request', (req) => {
    if (req.url().includes('/api/admin/')) calls.push(req.url());
  });
  await page.goto(url);
  await expect(page).toHaveURL('/settings/preferences');
  await expect(page.getByRole('tab', { name: 'Configuration' })).toHaveCount(0);
  expect(calls).toEqual([]);
  expect((await page.request.get('/api/admin/library/access')).status()).toBe(403);
  expect(
    (
      await page.request.post('/api/admin/library/access/music', {
        data: { action: 'recheck' },
        headers: { 'sec-fetch-site': 'same-origin' }
      })
    ).status()
  ).toBe(403);
  await checkA11y(page);
});

test('the access guide follows the selected root, rechecks it and restores focus', async ({
  page
}) => {
  await signIn(page);
  await page.setViewportSize({ width: 390, height: 844 });
  const readOnly: Report = {
    preliminary: { root: 'music', access: 'read_only', reason: 'read_only_mount', checked_at: 1 },
    last_probe: null,
    partial: false,
    affected_works: 0,
    problems: []
  };
  await page.route(access, (route) =>
    route.fulfill({
      json: [
        readOnly,
        {
          ...readOnly,
          preliminary: { ...readOnly.preliminary, root: 'audiobooks' }
        }
      ]
    })
  );
  const pending = Promise.withResolvers<void>();
  await page.route(access + '/music', async (route) => {
    expect(route.request().postDataJSON()).toEqual({ action: 'recheck' });
    await pending.promise;
    await route.fulfill({
      json: {
        ...readOnly,
        preliminary: { root: 'music', access: 'appears_writable', reason: null, checked_at: 2 },
        last_probe: { writable: true, checked_at: 3, failure: null, folders_checked: 0 }
      }
    });
  });
  await page.goto(url);
  const music = page.getByRole('region', { name: 'Music', exact: true });
  await music.getByRole('button', { name: 'How to grant access · Music' }).press('Enter');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toHaveAccessibleName('Writing to the music folder');
  const code = dialog.getByRole('textbox').first();
  await expect(code).toHaveValue(/read_only: false/);
  await dialog.getByRole('tab', { name: 'Linux (systemd)' }).click();
  await expect(code).toHaveValue('[Service]\nReadWritePaths=-/srv/music');
  await expect(dialog.getByText(/missing at startup/)).toBeVisible();
  await dialog.getByRole('tab', { name: 'Audiobooks' }).click();
  await expect(code).toHaveValue('[Service]\nReadWritePaths=-/srv/audiobooks');
  await dialog.getByRole('tab', { name: 'NixOS' }).click();
  await expect(code).toHaveValue(/writableLibraries = \[ "audiobooks" \]/);
  await dialog.getByRole('tab', { name: 'Music' }).click();
  await checkA11y(page);
  await dialog.getByRole('button', { name: 'Check again · Music' }).press('Enter');
  await expect(dialog.getByRole('button', { name: 'Testing… · Music' })).toBeFocused();
  pending.resolve();
  await expect(dialog.getByText('Writable', { exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(music.getByRole('button', { name: 'Check again · Music' })).toBeFocused();
  await checkA11y(page);
});
