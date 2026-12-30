import { checkA11y, expect, signIn, test } from './fixtures';
import { emit, trackEvents } from './track-events';
import type { Report } from '../src/lib/settings/storage/access.svelte';
import type { Settings } from '../src/lib/settings/settings';

const endpoint = '**/api/admin/library/access';
const url = '/settings/configuration';
const initial: Report = {
  preliminary: { root: 'music', access: 'appears_writable', reason: null, checked_at: 100 },
  last_probe: { writable: true, checked_at: 100, folders_checked: 0, failure: null },
  affected_works: 0,
  problems: [],
  partial: false
};
const partial: Report = {
  ...initial,
  partial: true,
  affected_works: 1,
  problems: [{ work_id: 1, folder: 'Album', reason: 'permission_denied', stage: 'create' }]
};

test.beforeEach(async ({ page }) => {
  await signIn(page);
  await trackEvents(page);
});

test('restart replaces the paths and test history without losing edits or running another test', async ({
  page
}) => {
  let restarted = false;
  const posts: string[] = [];
  const old = Promise.withResolvers<void>();
  await page.route('**/api/server/info', async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    if (json.admin) {
      json.admin.boot_id = restarted ? 'second' : 'first';
      json.admin.music_dir.path = restarted ? '/new/music' : '/old/music';
      if (!restarted) json.admin.audiobooks_dir = null;
    }
    await route.fulfill({ response, json });
  });
  await page.route(endpoint, (route) =>
    route.fulfill({
      json: [
        restarted
          ? {
              ...initial,
              last_probe: null,
              preliminary: {
                ...initial.preliminary,
                access: 'read_only',
                reason: 'read_only_mount'
              }
            }
          : initial,
        {
          ...initial,
          last_probe: null,
          preliminary: {
            ...initial.preliminary,
            root: 'audiobooks',
            access: restarted ? 'appears_writable' : 'unconfigured'
          }
        }
      ]
    })
  );
  await page.route(endpoint + '/*', async (route) => {
    posts.push(route.request().postDataJSON().action);
    await old.promise;
    await route.fulfill({ json: initial });
  });
  await page.goto(url);
  const music = page.getByRole('region', { name: 'Music', exact: true });
  const books = page.getByRole('region', { name: 'Audiobooks', exact: true });
  await expect(music.getByText('Writable', { exact: true })).toBeVisible();
  await expect(books).toHaveCount(0);
  await music.getByRole('combobox', { name: /Covers/ }).press('Enter');
  await page.getByRole('option', { name: 'Music folder' }).click();
  await expect(music.getByRole('button', { name: 'Testing… · Music' })).toBeVisible();
  restarted = true;
  await emit(page, { name: 'error' });
  await expect(music.getByText('/new/music')).toBeVisible();
  await expect(books.getByText('Not tested yet')).toBeVisible();
  const reply = page.waitForResponse(endpoint + '/music');
  old.resolve();
  await (await reply).finished();
  await expect(music.getByText('Read-only', { exact: true })).toBeVisible();
  await expect(music.getByText('Never run')).toBeVisible();
  await expect(music.getByRole('combobox', { name: 'Covers · Music Music folder' })).toBeVisible();
  await checkA11y(page);
  expect(posts).toEqual(['select']);
});

test('local and remote destination changes refresh known problems, waiting for a running probe', async ({
  page
}) => {
  const settings: Settings = await (await page.request.get('/api/admin/settings')).json();
  settings.storage.music.metadata = 'album';
  const posts: string[] = [];
  let reads = 0;
  await page.route('**/api/admin/settings', async (route) => {
    if (route.request().method() === 'PUT') {
      expect(route.request().postDataJSON()).toEqual({ storage: { music: { metadata: 'data' } } });
      settings.storage.music.metadata = 'data';
    }
    await route.fulfill({ json: settings });
  });
  await page.route(endpoint, (route) => {
    reads++;
    return route.fulfill({
      json: [settings.storage.music.metadata === 'data' ? initial : partial]
    });
  });
  const pending = Promise.withResolvers<void>();
  await page.route(endpoint + '/*', async (route) => {
    posts.push(route.request().postDataJSON().action);
    await pending.promise;
    await route.fulfill({ json: initial });
  });
  await page.goto(url);
  const music = page.getByRole('region', { name: 'Music', exact: true });
  const errors = music.getByText('Partial write access');
  await expect(errors).toBeVisible();
  const selector = music.getByRole('combobox', { name: /Metadata/ });
  await selector.press('Enter');
  await page.getByRole('option', { name: 'Database' }).click();
  await page.locator('#storage').getByRole('button', { name: 'Save settings' }).click();
  await expect(music.getByText('Writable', { exact: true })).toBeVisible();
  await expect(music.getByRole('link', { name: /Show details/ })).toHaveCount(0);
  expect(posts).toEqual([]);
  const before = reads;
  await music.getByRole('button', { name: 'Check again · Music' }).click();
  await expect(music.getByRole('button', { name: 'Testing… · Music' })).toBeVisible();
  settings.storage.music.metadata = 'album';
  await emit(page, { name: 'settings.changed', data: { sections: ['storage'] } });
  await expect(selector).toHaveAccessibleName('Metadata · Music Music folder');
  await expect(music.getByRole('button', { name: 'Testing… · Music' })).toBeVisible();
  expect(reads).toBe(before);
  pending.resolve();
  await expect(errors).toBeVisible();
  expect(reads).toBe(before + 1);
  expect(posts).toEqual(['recheck']);
});
