import { checkA11y, expect, signIn, test } from './fixtures';
import { issue, list } from './issues';
import { newUser } from './accounts';

const url = '/settings/library#sync-problems';
const issues = '#sync-problems';
const comparison = '**/api/admin/library/albums/2/comparison';

test('reading leaves alerts active, ignoring one keeps the dot until the other is resolved', async ({
  page
}) => {
  await newUser(page, 'alerts', 'admin');
  const items = [
    { ...issue(1, 'future', 'Clouds'), detail: '3' },
    {
      ...issue(2, 'edition', 'Northbound'),
      before: { tracks: 11, discs: 1, duration_ms: 2880000 },
      after: { tracks: 14, discs: 1, duration_ms: 3780000 }
    }
  ];
  const writes = await list(page, items);
  const checks: string[] = [];
  page.on('request', (request) => {
    if (request.method() === 'POST' && /\/library\/(access|transfer)/.test(request.url()))
      checks.push(request.url());
  });
  await page.goto('/settings/preferences');
  const account = page.getByRole('button', {
    name: /Administrator.*Problems to check|Problems to check.*Administrator/
  });
  await expect(account).toBeVisible();
  await account.press('Enter');
  const menu = page.getByRole('menu');
  await expect(menu.getByText('2 problems to check')).toBeVisible();
  await expect(menu.getByText(/Server online/)).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Collapse the menu' }).click();
  await expect(account.locator('.avatar .dot')).toBeVisible();
  await account.click();
  await checkA11y(page);
  await menu.getByRole('menuitem', { name: /Server settings/ }).click();
  await expect(page).toHaveURL(url);
  const section = page.locator(issues);
  await expect(section).toBeFocused();
  await expect(section.getByRole('listitem')).toHaveCount(2);
  await expect(section.getByText(/format 3/)).toBeVisible();
  await expect(section.getByText('Recreate the file')).toHaveCount(0);
  await expect(
    page.getByRole('tab', { name: /Library management.*2 problems to check/ })
  ).toBeVisible();
  expect(checks).toEqual([]);
  expect(writes).toEqual([]);
  await section.getByRole('button', { name: /Ignore.*Clouds/ }).click();
  await expect(section.getByRole('listitem')).toHaveCount(1);
  await expect(section.getByRole('listitem')).toBeFocused();
  await expect(account).toBeVisible();
  await section.getByRole('button', { name: /Check the edition/ }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('48 min')).toBeVisible();
  await expect(dialog.getByText('63 min')).toBeVisible();
  await checkA11y(page);
  await dialog.getByRole('button', { name: 'Cancel' }).press('Enter');
  await expect(section.getByRole('button', { name: /Check the edition/ })).toBeFocused();
  await section.getByRole('button', { name: /Check the edition/ }).press('Enter');
  await dialog.getByRole('button', { name: 'Reuse the saved data' }).click();
  await expect(section.getByText('No problems to check.')).toBeVisible();
  await expect(section.getByRole('tab', { name: /To check/ })).toBeFocused();
  await expect(account).toHaveCount(0);
  await section.getByRole('tab', { name: /Ignored/ }).click();
  await expect(section.getByText(/Alert ignored/)).toBeVisible();
  await expect(section.getByRole('button', { name: /Check again.*Clouds/ })).toBeVisible();
  await section.getByRole('tab', { name: /Resolved/ }).click();
  await expect(section.getByText('Northbound')).toBeVisible();
  await expect(section.getByRole('listitem').getByRole('button')).toHaveCount(0);
  expect(writes).toEqual([
    { id: 1, action: 'ignore' },
    { id: 2, action: 'edition' }
  ]);
  await checkA11y(page);
});

test.describe('catalog-only comparison', () => {
  test.use({ expectedErrors: [/status of 409/] });
  test('a second edit invalidates only its own choice and a canceled comparison changes nothing', async ({
    page
  }) => {
    await signIn(page);
    const item = { ...issue(2, 'conflict', 'Neon'), detail: '/album/year' };
    await list(page, [item]);
    const choices: unknown[] = [];
    const disagree = { pointer: '/album/year', database: 1977, file: 1978 };
    await page.route(comparison, async (route) => {
      if (route.request().method() === 'GET')
        return route.fulfill({
          json: {
            revision: String(choices.length),
            destination: 'data',
            issue: null,
            failure: null,
            differences: [disagree, { pointer: '/album/label', database: 'Demo', file: null }]
          }
        });
      choices.push(route.request().postDataJSON());
      if (choices.length === 1) {
        disagree.file = 1979;
        await route.fulfill({
          status: 409,
          json: { error: { code: 'comparison_changed', message: 'changed' } }
        });
      } else {
        item.resolved_at = 250;
        await route.fulfill({ status: 204 });
      }
    });
    await page.goto(url);
    const section = page.locator(issues);
    const choose = section.getByRole('button', { name: /Compare and choose/ });
    await choose.click();
    const dialog = page.getByRole('dialog');
    const apply = dialog.getByRole('button', { name: 'Apply to the catalog' });
    await expect(apply).toBeDisabled();
    await expect(dialog.getByRole('radiogroup')).toHaveCount(2);
    await expect(dialog.getByRole('radio', { checked: true })).toHaveCount(0);
    await expect(dialog.getByText(/does not change the file/)).toBeVisible();
    await dialog.getByRole('button', { name: 'Use all from the database' }).click();
    await expect(apply).toBeEnabled();
    await page.keyboard.press('Escape');
    await expect(choose).toBeFocused();
    expect(choices).toEqual([]);
    await choose.click();
    await dialog.getByRole('button', { name: 'Use all from the file' }).click();
    await dialog.getByRole('radio', { name: /Label.*Database/ }).check();
    await checkA11y(page);
    await apply.click();
    await expect(dialog.getByRole('alert')).toContainText('changed again');
    await expect(dialog.getByRole('radio', { checked: true })).toHaveCount(1);
    await expect(apply).toBeDisabled();
    await dialog.getByRole('radio', { name: /Year.*1979/ }).check();
    await apply.click();
    await expect(section.getByText('No problems to check.')).toBeVisible();
    expect(choices).toEqual(
      ['0', '1'].map((revision) => ({
        revision,
        action: 'fields',
        fields: { '/album/year': 'file', '/album/label': 'database' }
      }))
    );
  });
});

test.describe('phone in Italian', () => {
  test.use({ viewport: { width: 390, height: 844 }, locale: 'it-IT' });
  test('the drawer opens a removed file decision, with no default and three actions', async ({
    page
  }) => {
    await signIn(page);
    const item = issue(2, 'missing', 'Album');
    await list(page, [
      item,
      {
        ...issue(3, 'invalid', 'Errori'),
        detail: 'expected integer at /tracks/3/year/value, found string'
      }
    ]);
    const decisions: unknown[] = [];
    await page.route(comparison, async (route) => {
      if (route.request().method() === 'GET')
        return route.fulfill({
          json: { revision: 'a', destination: 'album', issue: 'missing', differences: [] }
        });
      decisions.push(route.request().postDataJSON());
      item.resolved_at = 250;
      await route.fulfill({ status: 204 });
    });
    await page.goto('/');
    const open = page.getByRole('button', { name: 'Apri il menu' });
    await expect(open.locator('.dot')).toHaveCount(0);
    await open.click();
    await page.getByRole('button', { name: /Problemi da verificare/ }).click();
    await page.getByRole('menuitem', { name: /Impostazioni del server.*2 problemi/ }).click();
    await expect(page).toHaveURL(url);
    const section = page.locator(issues);
    await expect(section.getByText(/tracks\[3\].year.value.*un numero.*un testo/)).toBeVisible();
    const choose = section.getByRole('button', { name: /Scegli cosa fare/ });
    await choose.click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByRole('radio')).toHaveCount(3);
    await expect(dialog.getByRole('button', { name: 'Conferma' })).toBeDisabled();
    await dialog.getByRole('radio', { name: 'Ricrea il file' }).check();
    await dialog.getByRole('button', { name: 'Annulla' }).click();
    expect(decisions).toEqual([]);
    await choose.click();
    await dialog.getByRole('radio', { name: 'Mantieni solo nel database' }).check();
    await expect(dialog.getByText(/prossima modifica/)).toBeVisible();
    await checkA11y(page);
    await dialog.getByRole('button', { name: 'Conferma' }).click();
    await expect(section.getByRole('listitem')).toHaveCount(1);
    expect(decisions).toEqual([{ action: 'keep_database', revision: 'a' }]);
    await checkA11y(page);
  });
});

test('listeners never request counts, actions or work details', async ({ page }) => {
  await newUser(page, 'ordinary', 'listener');
  const calls: string[] = [];
  page.on('request', (req) => {
    if (req.url().includes('/api/admin/')) calls.push(req.url());
  });
  await page.goto('/settings/preferences');
  const account = page.getByRole('button', { name: /Listen only/ });
  await expect(account).toBeVisible();
  await expect(account.locator('.dot')).toHaveCount(0);
  await account.click();
  await expect(page.getByRole('menuitem', { name: /Server settings/ })).toHaveCount(0);
  expect(calls).toEqual([]);
});

test('one library alert presents its pending work, paginates and rechecks only on request', async ({
  page
}) => {
  await signIn(page);
  const items = [
    {
      ...issue(1, 'root', 'Music folder'),
      work_id: null,
      reason: 'read_only_mount' as const,
      pending: 5
    },
    ...Array.from({ length: 20 }, (_, i) => issue(i + 2, 'missing', 'Album ' + (i + 1)))
  ];
  await list(page, items);
  const checks: string[] = [];
  await page.route('**/api/admin/library/access/music', async (route) => {
    checks.push(route.request().postDataJSON().action);
    items[0].resolved_at = 250;
    await route.fulfill({
      json: {
        preliminary: { root: 'music', access: 'appears_writable', reason: null, checked_at: 250 },
        last_probe: { writable: true, checked_at: 250, folders_checked: 0, failure: null },
        partial: false,
        affected_works: 0,
        problems: [],
        saves: { done: 5, pending: 0, conflicts: 0 }
      }
    });
  });
  await page.goto(url);
  const section = page.locator(issues);
  await expect(section.getByRole('listitem')).toHaveCount(20);
  await expect(section.getByText('Folder not writable')).toBeVisible();
  await expect(
    section.getByText('Saves waiting in the database: 5.', { exact: false })
  ).toBeVisible();
  await section.getByRole('button', { name: 'Next page' }).click();
  await expect(section.getByRole('listitem')).toHaveCount(1);
  await expect(section.getByText('Album 20', { exact: true })).toBeVisible();
  await section.getByRole('button', { name: 'Previous page' }).click();
  await expect(section.getByRole('button', { name: /How to grant access/ })).toBeVisible();
  expect(checks).toEqual([]);
  await section.getByRole('button', { name: 'Check again · Music folder' }).click();
  await expect(section.getByRole('tab', { name: /To check.*20/ })).toBeVisible();
  await expect(section.getByText('Folder not writable')).toHaveCount(0);
  expect(checks).toEqual(['recheck']);
});

test.describe('a failed attempt to synchronize an album', () => {
  test.use({ expectedErrors: [/status of 409/] });
  test('retains reviewed choices until the write succeeds', async ({ page }) => {
    await signIn(page);
    const item = issue(2, 'conflict', 'Light');
    await list(page, [item]);
    let attempts = 0;
    await page.route(comparison, async (route) => {
      if (route.request().method() === 'GET')
        return route.fulfill({
          json: {
            revision: String(attempts),
            destination: 'album',
            issue: null,
            failure: attempts ? 'out_of_space' : null,
            differences: [{ pointer: '/album/genres', database: ['Ambient'], file: ['Pop'] }]
          }
        });
      attempts++;
      if (attempts === 1)
        return route.fulfill({
          status: 409,
          json: { error: { code: 'comparison_changed', message: 'changed' } }
        });
      item.resolved_at = 255;
      return route.fulfill({ status: 204 });
    });
    await page.goto(url);
    const section = page.locator(issues);
    await section.getByRole('button', { name: /Compare and choose/ }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('button', { name: 'Use all from the database' }).click();
    const apply = dialog.getByRole('button', { name: 'Apply and sync' });
    await apply.click();
    await expect(dialog.getByRole('alert')).toContainText('no space left');
    await expect(dialog.getByRole('radio', { name: /Ambient/ })).toBeChecked();
    await apply.click();
    await expect(section.getByText('No problems to check.')).toBeVisible();
    expect(attempts).toBe(2);
  });
});

test.describe('audiobook comparisons', () => {
  test.use({ locale: 'it-IT' });
  test('the Italian book comparison uses the audiobook folder and schema', async ({ page }) => {
    await signIn(page);
    const item = issue(2, 'conflict', 'Il faro');
    item.library = 'audiobooks';
    item.creator = 'Ada North';
    item.detail = '/audiobook/year';
    const newer = issue(3, 'future', 'Il viaggio');
    newer.library = 'audiobooks';
    newer.detail = '5';
    await list(page, [item, newer]);
    const choices: unknown[] = [];
    await page.route('**/api/admin/library/audiobooks/2/comparison', async (route) => {
      if (route.request().method() === 'GET')
        return route.fulfill({
          json: {
            revision: 'book',
            destination: 'album',
            issue: null,
            failure: null,
            differences: [{ pointer: '/audiobook/year', database: 1970, file: 2001 }]
          }
        });
      choices.push(route.request().postDataJSON());
      item.resolved_at = 200;
      await route.fulfill({ status: 204 });
    });
    await page.goto(url);
    const section = page.locator(issues);
    await expect(section.getByText('Audiolibro · Ada North')).toBeVisible();
    await expect(
      section.getByText(/formato 5, questo server legge fino al formato 1/)
    ).toBeVisible();
    await section.getByRole('button', { name: /Confronta e scegli/ }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('radio', { name: /Anno.*2001/ }).check();
    await checkA11y(page);
    await dialog.getByRole('button', { name: 'Applica e sincronizza' }).click();
    await expect(section.getByText('Il faro')).toHaveCount(0);
    expect(choices).toEqual([
      { revision: 'book', action: 'fields', fields: { '/audiobook/year': 'file' } }
    ]);
  });
});

test('two file conflicts on the same release have distinct accessible actions', async ({
  page
}) => {
  await signIn(page);
  await list(
    page,
    ['CD1/01.flac', 'CD2/01.flac'].map((detail, i) => ({
      ...issue(i + 1, 'file_conflict', 'Record'),
      category: 'lyrics',
      detail
    }))
  );
  await page.goto(url);
  const section = page.locator(issues);
  for (const name of ['CD1/01.flac', 'CD2/01.flac']) {
    await expect(
      section.getByRole('button', { name: new RegExp('Ignore.*' + name) })
    ).toBeVisible();
  }
  await checkA11y(page);
});
