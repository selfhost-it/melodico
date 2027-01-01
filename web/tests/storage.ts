import type { Page } from '@playwright/test';
import type { Settings, SettingsChange } from '../src/lib/settings/settings';
import type { Report } from '../src/lib/settings/storage/access.svelte';
import { expect, signIn } from './fixtures';

const url = '/settings/configuration';

// Isolate the settings of each browser from the other listeners on this server.
export async function setup(page: Page, readOnly = false) {
  await signIn(page);
  const changes: SettingsChange[] = [];
  const probes: string[] = [];
  const settings: Settings = await (await page.request.get('/api/admin/settings')).json();
  settings.storage = {
    music: {
      metadata: 'data',
      covers: 'data',
      lyrics: 'data',
      artist_metadata: 'data',
      artist_photos: 'data'
    },
    audiobooks: { metadata: 'data', covers: 'data' }
  };
  await page.route('**/api/admin/settings', async (route) => {
    if (route.request().method() === 'PUT') {
      const change: SettingsChange = route.request().postDataJSON();
      changes.push(change);
      Object.assign(settings.storage.music, change.storage?.music);
      Object.assign(settings.storage.audiobooks, change.storage?.audiobooks);
    }
    await route.fulfill({ json: settings });
  });
  await page.route('**/api/admin/library/transfer/preview', async (route) => {
    const patch: NonNullable<SettingsChange['storage']> = route.request().postDataJSON();
    const rows = Object.entries(patch).flatMap(([library, categories]) =>
      Object.keys(categories).map((category) => ({
        category: category.startsWith('artist_')
          ? category
          : (library === 'music' ? 'music_' : 'audiobook_') + category,
        counts: {
          available: 3,
          matching: 1,
          conflicts: 0,
          pending: 0,
          denied: 0,
          missing: 0,
          instrumental: 0,
          bytes: 1048576
        }
      }))
    );
    await route.fulfill({ json: rows });
  });
  const access = '**/api/admin/library/access';
  const reports: Report[] = (['music', 'audiobooks'] as const).map((root) => ({
    preliminary: {
      root,
      access: readOnly ? 'read_only' : 'appears_writable',
      reason: readOnly ? 'read_only_mount' : null,
      checked_at: 10
    },
    last_probe: null,
    partial: false,
    affected_works: 0,
    problems: []
  }));
  await page.route(access, (route) => route.fulfill({ json: reports }));
  await page.route(access + '/*', async (route) => {
    const report = reports.find((item) =>
      route
        .request()
        .url()
        .endsWith('/' + item.preliminary.root)
    )!;
    probes.push(report.preliminary.root + ' ' + route.request().postDataJSON().action);
    report.last_probe = {
      writable: !readOnly,
      checked_at: 20 + probes.length,
      folders_checked: 0,
      failure: readOnly ? { stage: 'create', reason: 'read_only_mount' } : null
    };
    await route.fulfill({ json: report });
  });
  await page.goto(url);
  return { changes, probes, reports };
}

export async function choose(page: Page, name: string, value: string) {
  await page.getByRole('combobox', { name, exact: true }).press('Enter');
  await page.getByRole('option', { name: value, exact: true }).click();
  await expect(page.getByRole('option')).toHaveCount(0);
}
