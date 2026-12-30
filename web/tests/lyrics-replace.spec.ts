import { listener, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';

const original = {
  status: 'found',
  mode: 'on_demand',
  can_fetch: false,
  can_search: true,
  timing_warning_ms: 1001,
  synced: true,
  source: 'album',
  lines: [{ value: 'Original marker', start: 100 }]
};

test('a timing warning lets an admin review, cancel and confirm a fresh result', async ({
  page,
  browserName
}) => {
  const ids = await listener(page, 'lyrics-review', browserName, 'admin');
  await saveQueue(page, ids);
  const base = '**/api/tracks/' + ids[0] + '/lyrics';
  const lines = [{ value: 'New marker', start: 200 }];
  let previews = 0;
  const confirmations: unknown[] = [];
  await page.route(base, (route) => route.fulfill({ json: original }));
  await page.route(base + '/preview', (route) =>
    route.fulfill({
      json: { token: String(++previews), lines, storage: 'album', replaces_file: true }
    })
  );
  await page.route(base + '/confirm', (route) => {
    confirmations.push(route.request().postDataJSON());
    return route.fulfill({
      json: { ...original, lines, source: 'lrclib', timing_warning_ms: null }
    });
  });
  await page.goto('/albums');
  await page.getByRole('button', { name: 'Open the player: Lungo' }).click();
  const panel = page.getByRole('region', { name: 'Player', exact: true });
  await panel.getByRole('tab', { name: 'Lyrics' }).click();
  const search = panel.getByRole('button', { name: 'Search LRCLIB again' });
  await expect(panel.getByText(/Lyrics may be out of sync/)).toBeVisible();
  expect(previews).toBe(0);
  await search.click();
  const dialog = page.getByRole('dialog', { name: 'Replace lyrics?' });
  await expect(dialog.getByText('New marker')).toBeVisible();
  await expect(dialog.getByText(/without a backup/)).toBeVisible();
  await checkA11y(page);
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(search).toBeFocused();
  await expect(panel.getByText('Original marker')).toBeVisible();
  expect(confirmations).toHaveLength(0);
  await search.click();
  await dialog.getByRole('button', { name: 'Replace lyrics' }).click();
  await expect(panel.getByText('New marker')).toBeVisible();
  await expect(panel.getByText(/Lyrics may be out of sync/)).toHaveCount(0);
  expect(confirmations).toEqual([{ token: '2', replace_without_backup: true }]);
  await checkA11y(page);
});

test('listeners can read the original but cannot request a replacement', async ({
  page,
  browserName
}) => {
  const ids = await listener(page, 'lyrics-limited', browserName, 'listener');
  await saveQueue(page, ids);
  await page.route('**/api/tracks/' + ids[0] + '/lyrics', (route) =>
    route.fulfill({ json: original })
  );
  await page.goto('/albums');
  await page.getByRole('button', { name: 'Open the player: Lungo' }).click();
  const panel = page.getByRole('region', { name: 'Player', exact: true });
  await panel.getByRole('tab', { name: 'Lyrics' }).click();
  await expect(panel.getByText('Original marker')).toBeVisible();
  await expect(panel.getByRole('button', { name: 'Search LRCLIB again' })).toHaveCount(0);
  await expect(panel.getByText(/Lyrics may be out of sync/)).toHaveCount(0);
});

test.describe('a mobile review', () => {
  test.use({ viewport: { width: 390, height: 844 }, expectedErrors: [/status of 409/] });

  test('a change during lookup keeps the earlier text and asks for a new review', async ({
    page,
    browserName
  }) => {
    const ids = await listener(page, 'lyrics-changed', browserName, 'admin');
    await saveQueue(page, ids);
    const base = '**/api/tracks/' + ids[0] + '/lyrics';
    await page.route(base, (route) => route.fulfill({ json: original }));
    await page.route(base + '/preview', (route) =>
      route.fulfill({
        status: 409,
        json: { error: { code: 'lyrics_changed', message: 'Changed' } }
      })
    );
    await page.goto('/albums');
    await page.getByRole('button', { name: 'Open the player: Lungo' }).click();
    const panel = page.getByRole('region', { name: 'Player', exact: true });
    await panel.getByRole('tab', { name: 'Lyrics' }).click();
    await panel.getByRole('button', { name: 'Search LRCLIB again' }).click();
    await expect(panel.getByText(/Search again to review/)).toBeVisible();
    await expect(panel.getByText('Original marker')).toBeVisible();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await checkA11y(page);
  });
});
